//! Scheduler behaviour with a manual clock: nothing here sleeps.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use mael_core::scheduler::{JobHandler, JobOutcome, ManualClock, Scheduler, SchedulerConfig};
use mael_store::jobs::{get_job, pending_count, JobRecord};
use mael_store::Store;
use serde_json::json;

const T0: i64 = 1_800_000_000_000;

struct Counting {
    runs: AtomicU32,
    seen: Mutex<Vec<String>>,
    script: Mutex<Vec<JobOutcome>>,
}

impl Counting {
    fn new(script: Vec<JobOutcome>) -> Arc<Self> {
        Arc::new(Self {
            runs: AtomicU32::new(0),
            seen: Mutex::new(Vec::new()),
            script: Mutex::new(script),
        })
    }
}

#[async_trait]
impl JobHandler for Counting {
    async fn run(&self, job: &JobRecord) -> JobOutcome {
        self.runs.fetch_add(1, Ordering::SeqCst);
        self.seen.lock().unwrap().push(job.key.clone());
        let mut s = self.script.lock().unwrap();
        if s.is_empty() {
            JobOutcome::Done
        } else {
            s.remove(0)
        }
    }
}

struct Env {
    _dir: tempfile::TempDir,
    store: Store,
    clock: ManualClock,
}

impl Env {
    async fn new() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).await.unwrap();
        Env {
            _dir: dir,
            store,
            clock: ManualClock::new(T0),
        }
    }

    fn scheduler(&self) -> Scheduler {
        Scheduler::with_clock(
            self.store.clone(),
            Arc::new(self.clock.clone()),
            SchedulerConfig::default(),
        )
    }
}

#[tokio::test]
async fn a_job_runs_once_when_due_and_not_before() {
    let env = Env::new().await;
    let s = env.scheduler();
    let h = Counting::new(vec![]);
    s.register("t", h.clone());
    s.schedule("u", "t", "a", T0 + 5_000, &json!({}))
        .await
        .unwrap();

    assert_eq!(s.run_due().await.unwrap(), 0);
    env.clock.advance(Duration::from_secs(5));
    assert_eq!(s.run_due().await.unwrap(), 1);
    assert_eq!(s.run_due().await.unwrap(), 0);
    assert_eq!(h.runs.load(Ordering::SeqCst), 1);
    let mut conn = env.store.pool().acquire().await.unwrap();
    assert_eq!(pending_count(&mut conn).await.unwrap(), 0);
}

#[tokio::test]
async fn jobs_due_during_downtime_run_once_after_a_restart() {
    let env = Env::new().await;
    {
        // "Before the restart": jobs are scheduled, then the process goes away.
        let before = env.scheduler();
        before
            .schedule("u", "t", "a", T0 + 1_000, &json!({}))
            .await
            .unwrap();
        before
            .schedule("u", "t", "b", T0 + 2_000, &json!({}))
            .await
            .unwrap();
    }
    env.clock.advance(Duration::from_secs(3600));

    let after = env.scheduler();
    let h = Counting::new(vec![]);
    after.register("t", h.clone());
    assert_eq!(after.run_due().await.unwrap(), 2);
    assert_eq!(after.run_due().await.unwrap(), 0);
    assert_eq!(*h.seen.lock().unwrap(), vec!["a", "b"]);
}

#[tokio::test]
async fn two_schedulers_starting_together_never_run_a_job_twice() {
    let env = Env::new().await;
    let h = Counting::new(vec![]);
    let (a, b) = (env.scheduler(), env.scheduler());
    for s in [&a, &b] {
        s.register("t", h.clone());
    }
    for i in 0..10 {
        a.schedule("u", "t", &format!("k{i}"), T0, &json!({}))
            .await
            .unwrap();
    }
    let (ra, rb) = tokio::join!(a.run_due(), b.run_due());
    assert_eq!(ra.unwrap() + rb.unwrap(), 10);
    assert_eq!(h.runs.load(Ordering::SeqCst), 10);
    let mut seen = h.seen.lock().unwrap().clone();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 10);
}

#[tokio::test]
async fn rescheduling_the_same_key_replaces_the_job() {
    let env = Env::new().await;
    let s = env.scheduler();
    let h = Counting::new(vec![]);
    s.register("t", h.clone());
    s.schedule("u", "t", "a", T0 + 1_000, &json!({"n": 1}))
        .await
        .unwrap();
    s.schedule("u", "t", "a", T0 + 9_000, &json!({"n": 2}))
        .await
        .unwrap();
    env.clock.advance(Duration::from_secs(2));
    assert_eq!(s.run_due().await.unwrap(), 0);
    env.clock.advance(Duration::from_secs(8));
    assert_eq!(s.run_due().await.unwrap(), 1);
    assert_eq!(h.runs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_cancelled_job_never_runs() {
    let env = Env::new().await;
    let s = env.scheduler();
    let h = Counting::new(vec![]);
    s.register("t", h.clone());
    s.schedule("u", "t", "a", T0, &json!({})).await.unwrap();
    assert!(s.cancel("t", "a").await.unwrap());
    assert!(!s.cancel("t", "a").await.unwrap());
    assert_eq!(s.run_due().await.unwrap(), 0);
}

#[tokio::test]
async fn retries_back_off_exponentially_then_give_up() {
    let env = Env::new().await;
    let cfg = SchedulerConfig {
        max_attempts: 3,
        ..SchedulerConfig::default()
    };
    let s = Scheduler::with_clock(env.store.clone(), Arc::new(env.clock.clone()), cfg);
    let retry = || JobOutcome::Retry {
        reason: "offline".into(),
        after: None,
    };
    let h = Counting::new(vec![retry(), retry(), retry()]);
    s.register("t", h.clone());
    s.schedule("u", "t", "a", T0, &json!({})).await.unwrap();

    assert_eq!(s.run_due().await.unwrap(), 1); // attempt 1, retry in 30 s
    env.clock.advance(Duration::from_secs(29));
    assert_eq!(s.run_due().await.unwrap(), 0);
    env.clock.advance(Duration::from_secs(1));
    assert_eq!(s.run_due().await.unwrap(), 1); // attempt 2, retry in 60 s
    env.clock.advance(Duration::from_secs(59));
    assert_eq!(s.run_due().await.unwrap(), 0);
    env.clock.advance(Duration::from_secs(1));
    assert_eq!(s.run_due().await.unwrap(), 1); // attempt 3: gives up
    env.clock.advance(Duration::from_secs(86_400));
    assert_eq!(s.run_due().await.unwrap(), 0);
    let mut conn = env.store.pool().acquire().await.unwrap();
    let job = get_job(&mut conn, "t", "a").await.unwrap().unwrap();
    assert_eq!(job.last_error.as_deref(), Some("offline"));
    assert_eq!(h.runs.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_crashed_run_is_taken_over_after_its_lease() {
    let env = Env::new().await;
    let s = env.scheduler();
    s.schedule("u", "t", "a", T0, &json!({})).await.unwrap();
    // Claim it the way a process that then died would have.
    let mut conn = env.store.pool().acquire().await.unwrap();
    let due = mael_store::jobs::due_jobs(&mut conn, T0, 10).await.unwrap();
    let claimed = mael_store::jobs::claim_job(&mut conn, &due[0].id, T0, 300_000)
        .await
        .unwrap();
    assert!(claimed.is_some());
    drop(conn);

    let h = Counting::new(vec![]);
    s.register("t", h.clone());
    env.clock.advance(Duration::from_secs(60));
    assert_eq!(s.run_due().await.unwrap(), 0, "still leased");
    env.clock.advance(Duration::from_secs(300));
    assert_eq!(s.run_due().await.unwrap(), 1);
    assert_eq!(h.runs.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn unknown_kinds_fail_instead_of_looping() {
    let env = Env::new().await;
    let s = env.scheduler();
    s.schedule("u", "nobody", "a", T0, &json!({}))
        .await
        .unwrap();
    assert_eq!(s.run_due().await.unwrap(), 1);
    assert_eq!(s.run_due().await.unwrap(), 0);
    let mut conn = env.store.pool().acquire().await.unwrap();
    assert!(get_job(&mut conn, "nobody", "a")
        .await
        .unwrap()
        .unwrap()
        .last_error
        .is_some());
}

#[tokio::test]
async fn the_loop_sleeps_until_the_next_job_but_never_longer_than_the_cap() {
    let env = Env::new().await;
    let s = env.scheduler();
    assert_eq!(s.sleep_for(None, T0), Duration::from_secs(20));
    assert_eq!(s.sleep_for(Some(T0 + 3_000), T0), Duration::from_secs(3));
    assert_eq!(s.sleep_for(Some(T0 + 600_000), T0), Duration::from_secs(20));
    assert_eq!(s.sleep_for(Some(T0 - 5), T0), Duration::ZERO);
}

/// Never finishes (a provider call that hangs).
struct Hanging;

#[async_trait]
impl JobHandler for Hanging {
    async fn run(&self, _job: &JobRecord) -> JobOutcome {
        std::future::pending::<()>().await;
        JobOutcome::Done
    }
}

#[tokio::test]
async fn a_hanging_job_is_stopped_at_the_end_of_its_lease_and_retried() {
    let env = Env::new().await;
    let cfg = SchedulerConfig {
        lease: Duration::from_millis(50),
        ..SchedulerConfig::default()
    };
    let s = Scheduler::with_clock(env.store.clone(), Arc::new(env.clock.clone()), cfg);
    s.register("t", Arc::new(Hanging));
    s.schedule("u", "t", "a", T0, &json!({})).await.unwrap();
    let ran = tokio::time::timeout(Duration::from_secs(5), s.run_due()).await;
    assert_eq!(ran.expect("run_due waited on a hanging job").unwrap(), 1);
    let mut conn = env.store.pool().acquire().await.unwrap();
    let job = get_job(&mut conn, "t", "a").await.unwrap().unwrap();
    assert_eq!(job.last_error.as_deref(), Some("the handler timed out"));
    assert!(job.run_at > T0, "retried later, not at once");
}

#[tokio::test]
async fn a_hanging_job_does_not_hold_back_the_others() {
    let env = Env::new().await;
    let s = env.scheduler();
    s.register("slow", Arc::new(Hanging));
    let h = Counting::new(vec![]);
    s.register("t", h.clone());
    s.schedule("u", "slow", "a", T0, &json!({})).await.unwrap();
    let looping = s.spawn();
    // Let the loop start the hanging job, then queue another one behind it.
    tokio::time::sleep(Duration::from_millis(100)).await;
    s.schedule("u", "t", "b", T0, &json!({})).await.unwrap();
    let ran = tokio::time::timeout(Duration::from_secs(5), async {
        while h.runs.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    looping.abort();
    assert!(ran.is_ok(), "the second job never ran");
}
