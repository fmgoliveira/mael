//! `GET /api/v1/status`: everything the health page shows, in one authenticated call.
//!
//! No mail content, subjects, correspondents' addresses, tokens or secrets are included: only
//! counts, times, the person's own account labels and error text from providers.

use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::routing::get;
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::{
    AccountHealth, AccountId, AccountStatus, Attention, AttentionLevel, AttentionReason,
    ServerHealth, StatusResponse,
};
use mael_store::accounts::list_accounts;
use mael_store::health as hs;
use mael_store::messages::count_missing_bodies;

use super::error::ApiError;
use crate::state::AppState;

const DAY_MS: i64 = 86_400_000;
/// Same window the sync supervisor downloads bodies for.
const BODY_WINDOW_MS: i64 = 365 * DAY_MS;
const BLOB_CACHE: Duration = Duration::from_secs(600);

/// Routes (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new().route("/status", get(status))
}

static STARTED: OnceLock<Instant> = OnceLock::new();

/// Remembers when the server started. Call once while building the state.
pub fn mark_started() {
    let _ = STARTED.set(Instant::now());
}

fn now_ms() -> i64 {
    super::accounts::now_ms()
}

/// Total size of the files under `dir` (0 when it does not exist).
fn dir_bytes(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(e.path()),
                Ok(m) => total += m.len(),
                Err(_) => {}
            }
        }
    }
    total
}

/// Size of the blob directory. Walking it is slow on a big store, so the answer is cached for
/// ten minutes; a stale answer is returned at once while a background walk refreshes it. Only
/// the very first call waits.
async fn blob_bytes(dir: &Path) -> Option<u64> {
    static CACHE: Mutex<Option<(Instant, u64)>> = Mutex::new(None);
    static REFRESHING: Mutex<bool> = Mutex::new(false);
    let cached = *CACHE.lock().ok()?;
    let walk = |dir: std::path::PathBuf| async move {
        tokio::task::spawn_blocking(move || dir_bytes(&dir))
            .await
            .ok()
    };
    match cached {
        None => {
            let n = walk(dir.to_path_buf()).await?;
            *CACHE.lock().ok()? = Some((Instant::now(), n));
            Some(n)
        }
        Some((at, n)) => {
            if at.elapsed() > BLOB_CACHE {
                let start = {
                    let mut r = REFRESHING.lock().ok()?;
                    !std::mem::replace(&mut *r, true)
                };
                if start {
                    let dir = dir.to_path_buf();
                    tokio::spawn(async move {
                        if let Some(n) = walk(dir).await {
                            if let Ok(mut c) = CACHE.lock() {
                                *c = Some((Instant::now(), n));
                            }
                        }
                        if let Ok(mut r) = REFRESHING.lock() {
                            *r = false;
                        }
                    });
                }
            }
            Some(n)
        }
    }
}

/// `https://mail.example.com:8443/x` becomes `mail.example.com`.
fn host_only(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    let host = if let Some(v6) = host.strip_prefix('[') {
        v6.split(']').next()?
    } else {
        host.split(':').next()?
    };
    (!host.is_empty()).then(|| host.to_owned())
}

/// Builds the attention summary, worst reasons first.
pub(crate) fn attention(
    accounts: &[AccountHealth],
    outbox_failed: u64,
    failing_jobs: u64,
    push_failing: bool,
) -> Attention {
    let mut errors = Vec::new();
    let mut warns = Vec::new();
    for a in accounts {
        match a.status {
            AccountStatus::AuthError => errors.push(AttentionReason {
                code: "auth_error".into(),
                message: format!("{} needs to be reconnected.", a.name),
                account_id: Some(a.id.clone()),
            }),
            AccountStatus::Offline => warns.push(AttentionReason {
                code: "account_offline".into(),
                message: format!("{} cannot reach its provider.", a.name),
                account_id: Some(a.id.clone()),
            }),
            _ => {}
        }
        if a.quota_events_24h > 0 {
            warns.push(AttentionReason {
                code: "quota".into(),
                message: format!("{} was throttled by its provider recently.", a.name),
                account_id: Some(a.id.clone()),
            });
        }
    }
    if outbox_failed > 0 {
        errors.push(AttentionReason {
            code: "outbox_failed".into(),
            message: format!("{outbox_failed} mail(s) could not be sent."),
            account_id: None,
        });
    }
    if failing_jobs > 0 {
        warns.push(AttentionReason {
            code: "jobs_failing".into(),
            message: format!("{failing_jobs} background job(s) are failing."),
            account_id: None,
        });
    }
    if push_failing {
        warns.push(AttentionReason {
            code: "push_failing".into(),
            message: "The last push to a device failed.".into(),
            account_id: None,
        });
    }
    let level = if !errors.is_empty() {
        AttentionLevel::Error
    } else if !warns.is_empty() {
        AttentionLevel::Warn
    } else {
        AttentionLevel::Ok
    };
    errors.extend(warns);
    Attention {
        level,
        reasons: errors,
    }
}

async fn status(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<StatusResponse>, ApiError> {
    let now = now_ms();
    let mut conn = s.store.pool().acquire().await?;

    let mut accounts = Vec::new();
    for a in list_accounts(&mut conn, &ctx.user_id).await? {
        let mailboxes = hs::mailbox_syncs(&mut conn, &a.id).await?;
        let last_synced_at = mailboxes
            .iter()
            .filter_map(|m| m.last_synced_at)
            .max_by_key(|t| t.0);
        let missing = count_missing_bodies(&mut conn, &a.id, now - BODY_WINDOW_MS).await?;
        let throttled = hs::throttled_since(&mut conn, &a.id, now - 3_600_000).await?;
        let (quota_events_24h, recent_quota_events) =
            hs::quota_events(&mut conn, &a.id, now - DAY_MS).await?;
        accounts.push(AccountHealth {
            id: AccountId::new(&a.id),
            name: a.name.clone(),
            email: a.email.clone(),
            provider: a.provider,
            status: a.status,
            status_detail: a.status_detail.clone(),
            last_synced_at,
            mailboxes,
            bodies_missing: missing,
            backfill: hs::backfill_state(missing, throttled),
            quota_events_24h,
            recent_quota_events,
        });
    }

    let jobs = hs::jobs_health(&mut conn, now).await?;
    let outbox = hs::outbox_health(&mut conn).await?;
    let devices = hs::push_devices(&mut conn, &ctx.user_id).await?;
    let skipped_24h = hs::push_skips(&mut conn, now).await?;
    let message_count = hs::message_count(&mut conn).await?;
    let db_bytes = hs::db_bytes(&mut conn).await?;
    drop(conn);

    let data_dir = s.blobs.root().parent().map(Path::to_path_buf);
    let (blob, index) = match &data_dir {
        Some(d) => {
            let index_dir = d.join(crate::INDEX_DIR);
            (
                blob_bytes(s.blobs.root()).await,
                tokio::task::spawn_blocking(move || dir_bytes(&index_dir))
                    .await
                    .unwrap_or(0),
            )
        }
        None => (None, 0),
    };

    let failing_jobs: u64 = jobs.by_kind.iter().map(|k| k.retrying + k.failed).sum();
    let push_failing = devices.iter().any(|d| {
        d.last_failure_at
            .is_some_and(|f| d.last_success_at.is_none_or(|ok| f.0 > ok.0) && now - f.0 < DAY_MS)
    });
    let attention = attention(&accounts, outbox.failed, failing_jobs, push_failing);

    let started = *STARTED.get_or_init(Instant::now);
    Ok(Json(StatusResponse {
        attention,
        server: ServerHealth {
            version: crate::VERSION.to_owned(),
            uptime_seconds: started.elapsed().as_secs(),
            db_bytes,
            blob_bytes: blob,
            search_index_bytes: index,
            message_count,
            public_host: s.public_url.as_deref().and_then(host_only),
        },
        accounts,
        jobs,
        outbox,
        push: mael_proto::PushHealth {
            fcm_configured: s.push.is_some(),
            devices,
            skipped_24h,
        },
    }))
}

#[cfg(test)]
mod tests {
    use super::host_only;

    #[test]
    fn public_url_is_reduced_to_its_host() {
        assert_eq!(
            host_only("https://mail.example.com:8443/app?x=1").as_deref(),
            Some("mail.example.com")
        );
        assert_eq!(
            host_only("http://user:pw@host.test/").as_deref(),
            Some("host.test")
        );
        assert_eq!(host_only("https://[::1]:3000/").as_deref(), Some("::1"));
        assert_eq!(host_only("https://").as_deref(), None);
    }
}
