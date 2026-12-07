//! The scheduler: reliable timed work that survives restarts.
//!
//! Jobs live in the database (`job` table, see [`mael_store::jobs`]). One task sleeps until the
//! next job is due, claims it with a lease (so two schedulers on one database never both run it)
//! and hands it to the handler registered for its kind. Handlers must be idempotent: a crash after
//! the work but before the job is deleted runs it again.
//!
//! Time comes from a [`Clock`], so tests drive [`Scheduler::run_due`] with a [`ManualClock`]
//! instead of waiting.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use mael_store::jobs::{
    cancel_job, claim_job, due_jobs, fail_job, finish_job, next_due, put_job, retry_job, JobRecord,
};
use mael_store::{Store, StoreError};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

/// Source of "now" in unix milliseconds.
pub trait Clock: Send + Sync {
    /// The current time.
    fn now_ms(&self) -> i64;
}

/// The real clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64)
    }
}

/// A clock that only moves when told to (tests).
#[derive(Debug, Clone, Default)]
pub struct ManualClock(Arc<AtomicI64>);

impl ManualClock {
    /// Starts at `ms`.
    pub fn new(ms: i64) -> Self {
        Self(Arc::new(AtomicI64::new(ms)))
    }

    /// Sets the time.
    pub fn set(&self, ms: i64) {
        self.0.store(ms, Ordering::SeqCst);
    }

    /// Moves the time forward.
    pub fn advance(&self, by: Duration) {
        self.0.fetch_add(by.as_millis() as i64, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// What a handler reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobOutcome {
    /// Finished; the job is removed.
    Done,
    /// Try again later: after `after`, or the scheduler's backoff when `None`.
    Retry {
        /// Why (kept on the job and logged; never mail content).
        reason: String,
        /// Fixed delay instead of the exponential backoff.
        after: Option<Duration>,
    },
    /// Give up; the job is kept as `failed`.
    Failed(String),
}

/// Runs the jobs of one kind.
#[async_trait]
pub trait JobHandler: Send + Sync {
    /// Does the work. Must be idempotent.
    async fn run(&self, job: &JobRecord) -> JobOutcome;
}

/// Timing knobs; tests use short ones.
#[derive(Debug, Clone, Copy)]
pub struct SchedulerConfig {
    /// How long a running job keeps its claim before another run may take it over.
    pub lease: Duration,
    /// After this many starts a job that keeps asking to retry is marked failed.
    pub max_attempts: u32,
    /// First retry delay; doubles each attempt.
    pub backoff_base: Duration,
    /// Longest retry delay.
    pub backoff_max: Duration,
    /// The loop wakes at least this often, so a job scheduled by another process is not missed.
    pub max_sleep: Duration,
    /// Jobs started per pass.
    pub batch: u32,
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            lease: Duration::from_secs(300),
            max_attempts: 12,
            backoff_base: Duration::from_secs(30),
            backoff_max: Duration::from_secs(3600),
            max_sleep: Duration::from_secs(20),
            batch: 16,
        }
    }
}

struct Inner {
    store: Store,
    clock: Arc<dyn Clock>,
    config: SchedulerConfig,
    handlers: RwLock<HashMap<String, Arc<dyn JobHandler>>>,
    wake: Notify,
}

/// The scheduler. Cheap to clone; clones share handlers and the wake-up signal.
#[derive(Clone)]
pub struct Scheduler {
    inner: Arc<Inner>,
}

impl Scheduler {
    /// Creates a scheduler on the real clock.
    pub fn new(store: Store) -> Self {
        Self::with_clock(store, Arc::new(SystemClock), SchedulerConfig::default())
    }

    /// Creates a scheduler with a given clock and timing.
    pub fn with_clock(store: Store, clock: Arc<dyn Clock>, config: SchedulerConfig) -> Self {
        Self {
            inner: Arc::new(Inner {
                store,
                clock,
                config,
                handlers: RwLock::new(HashMap::new()),
                wake: Notify::new(),
            }),
        }
    }

    /// The clock jobs are measured against.
    pub fn now_ms(&self) -> i64 {
        self.inner.clock.now_ms()
    }

    /// Registers the handler of a job kind (replacing an earlier one).
    pub fn register(&self, kind: &str, handler: Arc<dyn JobHandler>) {
        self.inner
            .handlers
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(kind.to_owned(), handler);
    }

    /// Schedules (or reschedules) a job.
    pub async fn schedule(
        &self,
        user_id: &str,
        kind: &str,
        key: &str,
        run_at: i64,
        payload: &serde_json::Value,
    ) -> Result<(), StoreError> {
        let mut conn = self.inner.store.pool().acquire().await?;
        put_job(
            &mut conn,
            user_id,
            kind,
            key,
            run_at,
            &payload.to_string(),
            self.now_ms(),
        )
        .await?;
        drop(conn);
        self.wake();
        Ok(())
    }

    /// Schedules a job inside the caller's transaction, so the work and its trigger commit
    /// together. Call [`Scheduler::wake`] after the commit.
    pub async fn schedule_in(
        &self,
        conn: &mut mael_store::sqlx::SqliteConnection,
        user_id: &str,
        kind: &str,
        key: &str,
        run_at: i64,
        payload: &serde_json::Value,
    ) -> Result<(), StoreError> {
        put_job(
            conn,
            user_id,
            kind,
            key,
            run_at,
            &payload.to_string(),
            self.now_ms(),
        )
        .await
    }

    /// Removes a job inside the caller's transaction.
    pub async fn cancel_in(
        &self,
        conn: &mut mael_store::sqlx::SqliteConnection,
        kind: &str,
        key: &str,
    ) -> Result<bool, StoreError> {
        cancel_job(conn, kind, key).await
    }

    /// Removes a job. Returns whether it existed (a job already running still finishes).
    pub async fn cancel(&self, kind: &str, key: &str) -> Result<bool, StoreError> {
        let mut conn = self.inner.store.pool().acquire().await?;
        cancel_job(&mut conn, kind, key).await
    }

    /// Tells the loop to look at the job list again (after scheduling inside a transaction).
    pub fn wake(&self) {
        self.inner.wake.notify_one();
    }

    /// How long the loop may sleep at `now` given the earliest due time.
    pub fn sleep_for(&self, next: Option<i64>, now: i64) -> Duration {
        let max = self.inner.config.max_sleep;
        match next {
            Some(t) => Duration::from_millis((t - now).max(0) as u64).min(max),
            None => max,
        }
    }

    /// Runs every job that is due now and returns how many handlers ran. Jobs started here run
    /// at the same time (batch size from the config); the call returns when all have finished.
    pub async fn run_due(&self) -> Result<usize, StoreError> {
        let running = self.start_due().await?;
        let started = running.len();
        for r in running {
            // A panicking handler is caught inside `execute`; a join error cannot lose a job
            // because its lease simply expires.
            let _ = r.await;
        }
        Ok(started)
    }

    /// Claims every job that is due now and starts it, without waiting for it to finish.
    async fn start_due(&self) -> Result<Vec<JoinHandle<()>>, StoreError> {
        let now = self.now_ms();
        let due = {
            let mut conn = self.inner.store.pool().acquire().await?;
            due_jobs(&mut conn, now, self.inner.config.batch).await?
        };
        let mut running = Vec::new();
        for candidate in due {
            let claimed = {
                let mut conn = self.inner.store.pool().acquire().await?;
                claim_job(
                    &mut conn,
                    &candidate.id,
                    now,
                    self.inner.config.lease.as_millis() as i64,
                )
                .await?
            };
            // Someone else claimed it first.
            let Some(job) = claimed else { continue };
            let this = self.clone();
            running.push(tokio::spawn(async move { this.execute(job).await }));
        }
        Ok(running)
    }

    async fn execute(&self, job: JobRecord) {
        let handler = self
            .inner
            .handlers
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&job.kind)
            .cloned();
        let outcome = match handler {
            None => JobOutcome::Failed(format!("no handler for jobs of kind {}", job.kind)),
            Some(h) => {
                let j = job.clone();
                let mut task = tokio::spawn(async move { h.run(&j).await });
                // A handler that hangs must not keep its job forever: once the lease is over
                // another pass could claim it, so it is stopped and retried then.
                match tokio::time::timeout(self.inner.config.lease, &mut task).await {
                    Ok(Ok(o)) => o,
                    Ok(Err(_)) => JobOutcome::Retry {
                        reason: "the handler panicked".into(),
                        after: None,
                    },
                    Err(_) => {
                        task.abort();
                        JobOutcome::Retry {
                            reason: "the handler timed out".into(),
                            after: None,
                        }
                    }
                }
            }
        };
        if let Err(e) = self.settle(&job, outcome).await {
            tracing::error!(kind = %job.kind, error = %e, "could not record a job result");
        }
        // A retry may be due sooner than the loop's next look.
        self.wake();
    }

    async fn settle(&self, job: &JobRecord, outcome: JobOutcome) -> Result<(), StoreError> {
        let mut conn = self.inner.store.pool().acquire().await?;
        match outcome {
            JobOutcome::Done => finish_job(&mut conn, &job.id).await,
            JobOutcome::Failed(reason) => {
                tracing::warn!(kind = %job.kind, %reason, "job failed for good");
                fail_job(&mut conn, &job.id, &reason).await
            }
            JobOutcome::Retry { reason, after } => {
                if job.attempts >= self.inner.config.max_attempts {
                    tracing::warn!(kind = %job.kind, %reason, attempts = job.attempts, "job gave up");
                    return fail_job(&mut conn, &job.id, &reason).await;
                }
                let cfg = &self.inner.config;
                let delay = after.unwrap_or_else(|| {
                    let shift = job.attempts.saturating_sub(1).min(20);
                    cfg.backoff_base
                        .saturating_mul(1u32 << shift)
                        .min(cfg.backoff_max)
                });
                tracing::info!(kind = %job.kind, %reason, retry_in_s = delay.as_secs(), "job will be retried");
                retry_job(
                    &mut conn,
                    &job.id,
                    self.now_ms() + delay.as_millis() as i64,
                    &reason,
                )
                .await
            }
        }
    }

    /// Starts the loop: start what is due (this is what catches up after downtime), sleep until
    /// the next job, repeat. The loop never waits for a job to finish, so one slow job (a large
    /// upload, an unreachable server) cannot hold back the others. Abort the handle to stop it.
    pub fn spawn(&self) -> JoinHandle<()> {
        let this = self.clone();
        tokio::spawn(async move {
            loop {
                match this.start_due().await.map(|r| r.len()) {
                    // More may be due at once: go again without sleeping.
                    Ok(n) if n >= this.inner.config.batch as usize => continue,
                    Ok(_) => {}
                    Err(e) => {
                        tracing::warn!(error = %e, "scheduler pass failed");
                        tokio::time::sleep(Duration::from_secs(5)).await;
                    }
                }
                let next = match this.inner.store.pool().acquire().await {
                    Ok(mut c) => next_due(&mut c).await.ok().flatten(),
                    Err(_) => None,
                };
                let wait = this.sleep_for(next, this.now_ms());
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    () = this.inner.wake.notified() => {}
                }
            }
        })
    }
}
