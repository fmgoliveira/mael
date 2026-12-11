//! The authentication service: users, logins, refresh rotation, device sessions, audit log.

use std::net::IpAddr;
use std::sync::Arc;

use mael_proto::{Device, LoginRequest, Platform, Timestamp, TokenPair};
use mael_store::sqlx::{self, Row};
use mael_store::{new_id, Store};

use super::limiter::LoginLimiter;
use super::password::{hash_password, verify_password};
use super::totp;
use crate::crypto::{random_token, sha256_hex, CryptoError, MasterKey};

/// Access tokens live 15 minutes.
pub const ACCESS_TTL_SECS: u32 = 15 * 60;
/// Refresh tokens live 90 days and rotate on every use.
pub const REFRESH_TTL_SECS: i64 = 90 * 24 * 3600;

/// How long after a rotation the previous refresh token is still honoured. A client whose
/// refresh response was lost (dropped connection, app killed before saving) retries with the
/// token it still holds; within this window that is a retry, not a replay.
pub const REFRESH_GRACE_MS: i64 = 10 * 60 * 1000;

/// Source of "now" in unix milliseconds; replaced in tests.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// Who is calling, as established by a valid access token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthContext {
    /// The owner.
    pub user_id: String,
    /// The signed-in device.
    pub device_id: String,
}

/// Authentication failures. The login path only ever yields [`AuthError::InvalidCredentials`]
/// for a bad email, password or code, so a caller cannot tell which was wrong.
#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    /// Wrong email, password or authenticator code.
    #[error("invalid credentials")]
    InvalidCredentials,
    /// Too many attempts from this address.
    #[error("too many attempts")]
    RateLimited {
        /// Seconds until the next attempt is allowed.
        retry_after: u32,
    },
    /// Missing, expired, revoked or reused token.
    #[error("invalid token")]
    InvalidToken,
    /// The owner account already exists (single-user server).
    #[error("an owner account already exists")]
    UserExists,
    /// The device does not exist or belongs to someone else.
    #[error("device not found")]
    NotFound,
    /// Internal failure (database, hashing, crypto). Details are logged, never returned.
    #[error("internal error: {0}")]
    Internal(String),
}

impl From<sqlx::Error> for AuthError {
    fn from(e: sqlx::Error) -> Self {
        AuthError::Internal(e.to_string())
    }
}

impl From<mael_store::StoreError> for AuthError {
    fn from(e: mael_store::StoreError) -> Self {
        AuthError::Internal(e.to_string())
    }
}

impl From<CryptoError> for AuthError {
    fn from(e: CryptoError) -> Self {
        AuthError::Internal(e.to_string())
    }
}

/// Owner authentication and device sessions.
pub struct AuthService {
    store: Store,
    key: MasterKey,
    clock: Clock,
    limiter: LoginLimiter,
    /// Hash verified when the email is unknown, so unknown and known emails cost the same.
    dummy_hash: String,
    issuer: String,
}

fn hash_token(t: &str) -> String {
    sha256_hex(t.as_bytes())
}

fn totp_aad(user_id: &str) -> Vec<u8> {
    format!("user_totp|{user_id}").into_bytes()
}

impl AuthService {
    /// Creates the service using the system clock.
    pub fn new(store: Store, key: MasterKey) -> Self {
        Self::with_clock(
            store,
            key,
            Arc::new(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as i64)
            }),
        )
    }

    /// Creates the service with an injected clock.
    pub fn with_clock(store: Store, key: MasterKey, clock: Clock) -> Self {
        Self {
            store,
            key,
            clock,
            limiter: LoginLimiter::new(),
            dummy_hash: hash_password("mael-dummy-password").unwrap_or_default(),
            issuer: "Mael".into(),
        }
    }

    fn now(&self) -> i64 {
        (self.clock)()
    }

    /// Creates the owner. Returns the user id and the `otpauth://` enrolment URI.
    /// Fails with [`AuthError::UserExists`] if an owner already exists.
    pub async fn create_user(
        &self,
        email: &str,
        password: &str,
    ) -> Result<(String, String), AuthError> {
        let email = email.trim().to_lowercase();
        if email.is_empty() || !email.contains('@') {
            return Err(AuthError::Internal("email address is not valid".into()));
        }
        if password.len() < 12 {
            return Err(AuthError::Internal(
                "password must be at least 12 characters".into(),
            ));
        }
        let mut conn = self.store.pool().acquire().await?;
        let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user WHERE deleted = 0")
            .fetch_one(&mut *conn)
            .await?;
        if existing > 0 {
            return Err(AuthError::UserExists);
        }
        let id = new_id();
        let hash = hash_password(password).map_err(AuthError::Internal)?;
        let secret = totp::new_secret();
        let sealed = self.key.seal(&secret, &totp_aad(&id));
        let uri = totp::otpauth_uri(&secret, &self.issuer, &email)
            .ok_or_else(|| AuthError::Internal("could not build TOTP enrolment URI".into()))?;
        sqlx::query("INSERT INTO user (id, email, password_hash, totp_secret, created_at) VALUES (?1,?2,?3,?4,?5)")
            .bind(&id)
            .bind(&email)
            .bind(hash)
            .bind(sealed)
            .bind(self.now())
            .execute(&mut *conn)
            .await?;
        self.audit(Some(&id), "user_created", None, None).await;
        Ok((id, uri))
    }

    /// Signs a device in. Any wrong email, password or code yields the same error.
    pub async fn login(&self, req: &LoginRequest, ip: IpAddr) -> Result<TokenPair, AuthError> {
        let now = self.now();
        if let Err(retry_after) = self.limiter.check(ip, now) {
            self.audit(None, "login_rate_limited", None, Some(ip)).await;
            return Err(AuthError::RateLimited { retry_after });
        }
        let email = req.email.trim().to_lowercase();
        let row = sqlx::query("SELECT id, password_hash, totp_secret, totp_last_step FROM user WHERE email = ?1 AND deleted = 0")
            .bind(&email)
            .fetch_optional(self.store.pool())
            .await?;

        // Always do the expensive hash and the TOTP check, whatever was wrong.
        let (user_id, hash, sealed, last_step) = match &row {
            Some(r) => (
                Some(r.get::<String, _>("id")),
                r.get::<String, _>("password_hash"),
                r.get::<Option<Vec<u8>>, _>("totp_secret"),
                r.get::<i64, _>("totp_last_step") as u64,
            ),
            None => (None, self.dummy_hash.clone(), None, 0),
        };
        let password_ok = verify_password(&req.password, &hash);
        let step = match (&user_id, sealed) {
            (Some(id), Some(sealed)) => self
                .key
                .open(&sealed, &totp_aad(id))
                .ok()
                .and_then(|secret| totp::matching_step(&secret, &req.totp, (now / 1000) as u64)),
            _ => None,
        };
        let step_ok = step.is_some_and(|s| s > last_step);

        let Some(user_id) = user_id.filter(|_| password_ok && step_ok) else {
            self.limiter.record_failure(ip, now);
            self.audit(None, "login_failed", Some(&email), Some(ip))
                .await;
            return Err(AuthError::InvalidCredentials);
        };
        // Consume the step so the same code cannot be replayed.
        let consumed = sqlx::query(
            "UPDATE user SET totp_last_step = ?1 WHERE id = ?2 AND totp_last_step < ?1",
        )
        .bind(step.unwrap_or(0) as i64)
        .bind(&user_id)
        .execute(self.store.pool())
        .await?;
        if consumed.rows_affected() == 0 {
            self.limiter.record_failure(ip, now);
            self.audit(
                Some(&user_id),
                "login_failed",
                Some("totp replay"),
                Some(ip),
            )
            .await;
            return Err(AuthError::InvalidCredentials);
        }
        self.limiter.record_success(ip);

        let name: String = req.device_name.chars().take(80).collect();
        let platform = platform_str(req.platform);
        // Apps sign back in on the same hardware after a lost session: reuse that device record
        // instead of listing it again. Browsers share generic names, so they always get a new one.
        let existing: Option<String> = if req.platform == Platform::Web {
            None
        } else {
            sqlx::query_scalar(
                "SELECT id FROM device WHERE user_id = ?1 AND name = ?2 AND platform = ?3
                 AND revoked_at IS NULL ORDER BY last_seen_at DESC, created_at DESC LIMIT 1",
            )
            .bind(&user_id)
            .bind(&name)
            .bind(platform)
            .fetch_optional(self.store.pool())
            .await?
        };
        let device_id = if let Some(id) = existing {
            let mut tx = self.store.begin().await?;
            sqlx::query("UPDATE device SET last_seen_at = ?1 WHERE id = ?2")
                .bind(now)
                .bind(&id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM session WHERE device_id = ?1")
                .bind(&id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            id
        } else {
            let id = new_id();
            sqlx::query("INSERT INTO device (id, user_id, name, platform, created_at, last_seen_at) VALUES (?1,?2,?3,?4,?5,?5)")
                .bind(&id)
                .bind(&user_id)
                .bind(&name)
                .bind(platform)
                .bind(now)
                .execute(self.store.pool())
                .await?;
            id
        };
        let pair = self.new_session(&user_id, &device_id, now).await?;
        self.audit(Some(&user_id), "login", Some(&device_id), Some(ip))
            .await;
        Ok(pair)
    }

    async fn new_session(
        &self,
        user_id: &str,
        device_id: &str,
        now: i64,
    ) -> Result<TokenPair, AuthError> {
        let access = random_token(32);
        let refresh = random_token(32);
        sqlx::query(
            "INSERT INTO session (id, user_id, device_id, access_hash, access_expires_at, refresh_hash, refresh_expires_at, created_at, rotated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?8)",
        )
        .bind(new_id())
        .bind(user_id)
        .bind(device_id)
        .bind(hash_token(&access))
        .bind(now + i64::from(ACCESS_TTL_SECS) * 1000)
        .bind(hash_token(&refresh))
        .bind(now + REFRESH_TTL_SECS * 1000)
        .bind(now)
        .execute(self.store.pool())
        .await?;
        Ok(TokenPair {
            access_token: access,
            access_expires_in: ACCESS_TTL_SECS,
            refresh_token: refresh,
            device_id: device_id.to_owned(),
        })
    }

    /// Exchanges a refresh token for a new pair. Presenting an already-rotated token after the grace window revokes the device.
    pub async fn refresh(
        &self,
        refresh_token: &str,
        ip: Option<IpAddr>,
    ) -> Result<TokenPair, AuthError> {
        let now = self.now();
        let old = hash_token(refresh_token);
        let access = random_token(32);
        let refresh = random_token(32);
        let rotated = sqlx::query(
            "UPDATE session SET access_hash = ?1, access_expires_at = ?2, refresh_hash = ?3,
                                prev_refresh_hash = ?4, refresh_expires_at = ?5, rotated_at = ?6
             WHERE refresh_hash = ?4 AND refresh_expires_at > ?6 AND deleted = 0
               AND device_id IN (SELECT id FROM device WHERE revoked_at IS NULL)
             RETURNING user_id, device_id",
        )
        .bind(hash_token(&access))
        .bind(now + i64::from(ACCESS_TTL_SECS) * 1000)
        .bind(hash_token(&refresh))
        .bind(&old)
        .bind(now + REFRESH_TTL_SECS * 1000)
        .bind(now)
        .fetch_optional(self.store.pool())
        .await?;
        if let Some(r) = rotated {
            let device_id: String = r.get("device_id");
            self.audit(
                Some(&r.get::<String, _>("user_id")),
                "refresh",
                Some(&device_id),
                ip,
            )
            .await;
            return Ok(TokenPair {
                access_token: access,
                access_expires_in: ACCESS_TTL_SECS,
                refresh_token: refresh,
                device_id,
            });
        }
        // Not current. Just superseded (a lost response, or two callers racing)? Rotate again from
        // it; the token it superseded stays valid for the grace window too, so neither caller is
        // locked out.
        let retried = sqlx::query(
            "UPDATE session SET access_hash = ?1, access_expires_at = ?2, refresh_hash = ?3,
                                prev_refresh_hash = refresh_hash, refresh_expires_at = ?5, rotated_at = ?6
             WHERE prev_refresh_hash = ?4 AND rotated_at > ?7 AND refresh_expires_at > ?6 AND deleted = 0
               AND device_id IN (SELECT id FROM device WHERE revoked_at IS NULL)
             RETURNING user_id, device_id",
        )
        .bind(hash_token(&access))
        .bind(now + i64::from(ACCESS_TTL_SECS) * 1000)
        .bind(hash_token(&refresh))
        .bind(&old)
        .bind(now + REFRESH_TTL_SECS * 1000)
        .bind(now)
        .bind(now - REFRESH_GRACE_MS)
        .fetch_optional(self.store.pool())
        .await?;
        if let Some(r) = retried {
            let device_id: String = r.get("device_id");
            self.audit(
                Some(&r.get::<String, _>("user_id")),
                "refresh_retry",
                Some(&device_id),
                ip,
            )
            .await;
            return Ok(TokenPair {
                access_token: access,
                access_expires_in: ACCESS_TTL_SECS,
                refresh_token: refresh,
                device_id,
            });
        }
        // Older than the grace window: someone is replaying a stolen copy.
        let reused = sqlx::query(
            "SELECT user_id, device_id FROM session WHERE prev_refresh_hash = ?1 AND deleted = 0",
        )
        .bind(&old)
        .fetch_optional(self.store.pool())
        .await?;
        if let Some(r) = reused {
            let user_id: String = r.get("user_id");
            let device_id: String = r.get("device_id");
            self.revoke_internal(&device_id).await?;
            self.audit(
                Some(&user_id),
                "refresh_reuse_revoked",
                Some(&device_id),
                ip,
            )
            .await;
        }
        Err(AuthError::InvalidToken)
    }

    /// Validates an access token. Checked against the database on every call, so a revoked
    /// device loses access immediately.
    pub async fn authenticate(&self, access_token: &str) -> Result<AuthContext, AuthError> {
        let now = self.now();
        let row = sqlx::query(
            "SELECT s.user_id, s.device_id, d.last_seen_at FROM session s JOIN device d ON d.id = s.device_id
             WHERE s.access_hash = ?1 AND s.access_expires_at > ?2 AND s.deleted = 0 AND d.revoked_at IS NULL",
        )
        .bind(hash_token(access_token))
        .bind(now)
        .fetch_optional(self.store.pool())
        .await?
        .ok_or(AuthError::InvalidToken)?;
        let device_id: String = row.get("device_id");
        let last_seen: Option<i64> = row.get("last_seen_at");
        if last_seen.is_none_or(|t| now - t > 60_000) {
            sqlx::query("UPDATE device SET last_seen_at = ?1 WHERE id = ?2")
                .bind(now)
                .bind(&device_id)
                .execute(self.store.pool())
                .await?;
        }
        Ok(AuthContext {
            user_id: row.get("user_id"),
            device_id,
        })
    }

    /// Ends the calling device's session.
    pub async fn logout(&self, ctx: &AuthContext) -> Result<(), AuthError> {
        self.revoke_internal(&ctx.device_id).await?;
        self.audit(Some(&ctx.user_id), "logout", Some(&ctx.device_id), None)
            .await;
        Ok(())
    }

    /// Lists the owner's devices that have not been revoked.
    pub async fn list_devices(&self, ctx: &AuthContext) -> Result<Vec<Device>, AuthError> {
        let rows = sqlx::query(
            "SELECT id, name, platform, created_at, last_seen_at FROM device
             WHERE user_id = ?1 AND revoked_at IS NULL ORDER BY created_at, id",
        )
        .bind(&ctx.user_id)
        .fetch_all(self.store.pool())
        .await?;
        rows.iter()
            .map(|r| {
                let id: String = r.get("id");
                Ok(Device {
                    current: id == ctx.device_id,
                    id,
                    name: r.get("name"),
                    platform: platform_from(r.get::<&str, _>("platform"))?,
                    created_at: Timestamp(r.get("created_at")),
                    last_seen_at: r.get::<Option<i64>, _>("last_seen_at").map(Timestamp),
                })
            })
            .collect()
    }

    /// Revokes one of the owner's devices; its tokens stop working at once.
    pub async fn revoke_device(&self, ctx: &AuthContext, device_id: &str) -> Result<(), AuthError> {
        let owned: Option<i64> = sqlx::query_scalar(
            "SELECT 1 FROM device WHERE id = ?1 AND user_id = ?2 AND revoked_at IS NULL",
        )
        .bind(device_id)
        .bind(&ctx.user_id)
        .fetch_optional(self.store.pool())
        .await?;
        if owned.is_none() {
            return Err(AuthError::NotFound);
        }
        self.revoke_internal(device_id).await?;
        self.audit(Some(&ctx.user_id), "device_revoked", Some(device_id), None)
            .await;
        Ok(())
    }

    /// Revokes older duplicates of app devices (same name and platform, not a browser), keeping
    /// the newest of each group and always the caller's own device. Returns the devices left.
    pub async fn prune_devices(&self, ctx: &AuthContext) -> Result<Vec<Device>, AuthError> {
        let devices = self.list_devices(ctx).await?;
        let mut keep: std::collections::HashMap<(String, &'static str), &Device> =
            std::collections::HashMap::new();
        for d in devices.iter().filter(|d| d.platform != Platform::Web) {
            let key = (d.name.clone(), platform_str(d.platform));
            let newer = |a: &Device, b: &Device| {
                (a.current, a.last_seen_at.map(|t| t.0), a.created_at.0)
                    > (b.current, b.last_seen_at.map(|t| t.0), b.created_at.0)
            };
            match keep.get(&key) {
                Some(k) if !newer(d, k) => {}
                _ => {
                    keep.insert(key, d);
                }
            }
        }
        let keep_ids: std::collections::HashSet<&str> =
            keep.values().map(|d| d.id.as_str()).collect();
        for d in devices.iter().filter(|d| d.platform != Platform::Web) {
            if !keep_ids.contains(d.id.as_str()) {
                self.revoke_internal(&d.id).await?;
                self.audit(Some(&ctx.user_id), "device_pruned", Some(&d.id), None)
                    .await;
            }
        }
        self.list_devices(ctx).await
    }

    async fn revoke_internal(&self, device_id: &str) -> Result<(), AuthError> {
        let mut tx = self.store.begin().await?;
        sqlx::query("UPDATE device SET revoked_at = ?1 WHERE id = ?2 AND revoked_at IS NULL")
            .bind(self.now())
            .bind(device_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM session WHERE device_id = ?1")
            .bind(device_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Whether a device is still allowed (used by long-lived connections such as the event socket).
    pub async fn device_active(&self, device_id: &str) -> bool {
        sqlx::query_scalar::<_, i64>("SELECT 1 FROM device WHERE id = ?1 AND revoked_at IS NULL")
            .bind(device_id)
            .fetch_optional(self.store.pool())
            .await
            .ok()
            .flatten()
            .is_some()
    }

    /// Appends to the audit log. Failures are logged, never propagated.
    async fn audit(
        &self,
        user_id: Option<&str>,
        kind: &str,
        detail: Option<&str>,
        ip: Option<IpAddr>,
    ) {
        let res = sqlx::query(
            "INSERT INTO audit_log (user_id, at, kind, detail, ip) VALUES (?1,?2,?3,?4,?5)",
        )
        .bind(user_id)
        .bind(self.now())
        .bind(kind)
        .bind(detail)
        .bind(ip.map(|i| i.to_string()))
        .execute(self.store.pool())
        .await;
        if let Err(e) = res {
            tracing::error!(error = %e, kind, "could not write audit log");
        }
    }
}

fn platform_str(p: Platform) -> &'static str {
    match p {
        Platform::Web => "web",
        Platform::Windows => "windows",
        Platform::Android => "android",
    }
}

fn platform_from(s: &str) -> Result<Platform, AuthError> {
    match s {
        "web" => Ok(Platform::Web),
        "windows" => Ok(Platform::Windows),
        "android" => Ok(Platform::Android),
        other => Err(AuthError::Internal(format!("unknown platform `{other}`"))),
    }
}
