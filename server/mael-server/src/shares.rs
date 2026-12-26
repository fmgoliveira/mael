//! Public download links (#120): limits, the per-address rate limiter, and the hourly janitor.
//!
//! These links are the only place the server hands a user's files to someone who is not signed
//! in, so the rules are strict: unknown, expired and revoked tokens look identical, a token is
//! never logged, and the stored blob is only deleted when nothing else refers to it.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use mael_core::scheduler::{JobHandler, JobOutcome, Scheduler};
use mael_store::blobs::BlobStore;
use mael_store::jobs::JobRecord;
use mael_store::Store;

use crate::config::{DEFAULT_SHARE_MAX_FILE, DEFAULT_SHARE_MAX_TOTAL};

/// Job kind of the janitor.
pub const JANITOR_JOB: &str = "share_janitor";
const HOUR_MS: i64 = 3_600_000;

/// Requests per address and minute, found or not.
pub const REQUESTS_PER_MINUTE: u32 = 120;
/// Requests per address and minute that found nothing: guessing tokens gets nowhere fast.
pub const MISSES_PER_MINUTE: u32 = 20;
const WINDOW: Duration = Duration::from_secs(60);
/// Windows kept before the oldest are dropped.
const MAX_TRACKED: usize = 10_000;

#[derive(Debug, Clone, Copy)]
struct Window {
    start: Instant,
    requests: u32,
    misses: u32,
}

/// In-memory per-address limiter for the public download route.
#[derive(Debug, Default)]
pub struct Limiter {
    windows: Mutex<HashMap<IpAddr, Window>>,
}

impl Limiter {
    /// Counts a request; false when this address is over its limits.
    pub fn allow(&self, ip: IpAddr, now: Instant) -> bool {
        let mut map = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() >= MAX_TRACKED {
            map.retain(|_, w| now.duration_since(w.start) < WINDOW);
            if map.len() >= MAX_TRACKED {
                map.clear();
            }
        }
        let w = map.entry(ip).or_insert(Window {
            start: now,
            requests: 0,
            misses: 0,
        });
        if now.duration_since(w.start) >= WINDOW {
            *w = Window {
                start: now,
                requests: 0,
                misses: 0,
            };
        }
        w.requests += 1;
        w.requests <= REQUESTS_PER_MINUTE && w.misses < MISSES_PER_MINUTE
    }

    /// Records a request that matched no live link.
    pub fn miss(&self, ip: IpAddr) {
        let mut map = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(w) = map.get_mut(&ip) {
            w.misses += 1;
        }
    }
}

/// Size limits and the limiter, part of the application state.
#[derive(Debug, Clone)]
pub struct ShareConfig {
    /// Largest single file, bytes.
    pub max_file: u64,
    /// Most the live links may host together, bytes.
    pub max_total: u64,
    /// Rate limiter of the public route.
    pub limiter: Arc<Limiter>,
}

impl ShareConfig {
    /// Limits from the configuration.
    pub fn new(max_file: u64, max_total: u64) -> Self {
        Self {
            max_file,
            max_total,
            limiter: Arc::new(Limiter::default()),
        }
    }
}

impl Default for ShareConfig {
    fn default() -> Self {
        Self::new(DEFAULT_SHARE_MAX_FILE, DEFAULT_SHARE_MAX_TOTAL)
    }
}

/// Deletes dead links and the blobs only they used. Returns how many blobs were removed.
pub async fn sweep(store: &Store, blobs: &BlobStore, now: i64) -> anyhow::Result<usize> {
    let hashes = {
        let mut conn = store.pool().acquire().await?;
        mael_store::shares::sweep(&mut conn, now, 0).await?
    };
    let mut removed = 0;
    for h in hashes {
        // The same content may also be a mail attachment or someone's upload: keep it then.
        if !store.blob_in_use(&h).await? {
            blobs.remove(&h).await?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// Runs [`sweep`] every hour through the scheduler.
pub struct Janitor {
    /// Database.
    pub store: Store,
    /// Blob store.
    pub blobs: BlobStore,
    /// Used to book the next run.
    pub scheduler: Scheduler,
}

fn next_key(at: i64) -> String {
    format!("sweep-{}", at / HOUR_MS)
}

impl Janitor {
    /// Registers the handler and books the next run for every user.
    pub async fn start(self) -> anyhow::Result<()> {
        let users: Vec<String> = mael_store::sqlx::query_scalar("SELECT id FROM user")
            .fetch_all(self.store.pool())
            .await?;
        let scheduler = self.scheduler.clone();
        scheduler.register(JANITOR_JOB, Arc::new(self));
        let now = scheduler.now_ms();
        for u in users {
            scheduler
                .schedule(
                    &u,
                    JANITOR_JOB,
                    &next_key(now + HOUR_MS),
                    (now / HOUR_MS + 1) * HOUR_MS,
                    &serde_json::json!({}),
                )
                .await?;
        }
        Ok(())
    }
}

#[async_trait]
impl JobHandler for Janitor {
    async fn run(&self, job: &JobRecord) -> JobOutcome {
        let now = self.scheduler.now_ms();
        let next = (now / HOUR_MS + 1) * HOUR_MS;
        // Book the next hour first: a failed sweep must not end the chain.
        let booked = self
            .scheduler
            .schedule(
                &job.user_id,
                JANITOR_JOB,
                &next_key(next),
                next,
                &serde_json::json!({}),
            )
            .await;
        if let Err(e) = booked {
            tracing::warn!(error = %e, "could not book the next sweep of shared files");
        }
        match sweep(&self.store, &self.blobs, now).await {
            Ok(n) => {
                if n > 0 {
                    tracing::info!(removed = n, "removed files of expired links");
                }
                JobOutcome::Done
            }
            Err(e) => JobOutcome::Failed(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_counts_per_address_and_resets_each_window() {
        let l = Limiter::default();
        let a: IpAddr = "198.51.100.1".parse().unwrap();
        let b: IpAddr = "198.51.100.2".parse().unwrap();
        let t0 = Instant::now();
        for _ in 0..MISSES_PER_MINUTE {
            assert!(l.allow(a, t0));
            l.miss(a);
        }
        assert!(!l.allow(a, t0), "too many misses");
        assert!(l.allow(b, t0), "another address is unaffected");
        assert!(l.allow(a, t0 + WINDOW), "a new window starts clean");
    }

    #[test]
    fn limiter_caps_total_requests() {
        let l = Limiter::default();
        let a: IpAddr = "198.51.100.1".parse().unwrap();
        let t0 = Instant::now();
        for _ in 0..REQUESTS_PER_MINUTE {
            assert!(l.allow(a, t0));
        }
        assert!(!l.allow(a, t0));
    }
}
