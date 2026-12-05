use std::net::IpAddr;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use mael_core::auth::{totp_code_at, AuthContext, AuthError, AuthService};
use mael_core::crypto::MasterKey;
use mael_proto::{LoginRequest, Platform};
use mael_store::sqlx::{self, Row};
use mael_store::Store;

const PASSWORD: &str = "correct horse battery";
const IP: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(203, 0, 113, 5));

struct Env {
    _dir: tempfile::TempDir,
    store: Store,
    auth: AuthService,
    now: Arc<AtomicI64>,
    secret: Vec<u8>,
}

impl Env {
    async fn new() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).await.unwrap();
        let now = Arc::new(AtomicI64::new(1_800_000_000_000));
        let clock = {
            let now = now.clone();
            Arc::new(move || now.load(Ordering::SeqCst))
        };
        let key = MasterKey::from_bytes([9; 32]);
        let auth = AuthService::with_clock(store.clone(), key.clone(), clock);
        let (uid, uri) = auth.create_user("Me@Example.com", PASSWORD).await.unwrap();
        assert!(uri.starts_with("otpauth://totp/"));
        // Recover the secret the way an authenticator would: from the enrolment URI.
        let b32 = uri
            .split("secret=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap()
            .to_owned();
        let secret = totp_rs::Secret::try_from_base32(&b32)
            .unwrap()
            .as_bytes()
            .to_vec();
        let _ = uid;
        Env {
            _dir: dir,
            store,
            auth,
            now,
            secret,
        }
    }

    fn advance(&self, secs: i64) {
        self.now.fetch_add(secs * 1000, Ordering::SeqCst);
    }

    fn code(&self) -> String {
        totp_code_at(
            &self.secret,
            (self.now.load(Ordering::SeqCst) / 1000) as u64,
        )
    }

    fn req(&self, password: &str, totp: String) -> LoginRequest {
        LoginRequest {
            email: "me@example.com".into(),
            password: password.into(),
            totp,
            device_name: "Laptop".into(),
            platform: Platform::Web,
        }
    }

    /// Logs in with a fresh, valid code (advancing time past the replay window first).
    async fn login(&self) -> mael_proto::TokenPair {
        self.advance(31);
        self.auth
            .login(&self.req(PASSWORD, self.code()), IP)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn login_returns_working_tokens() {
    let e = Env::new().await;
    let pair = e.login().await;
    assert_eq!(pair.access_expires_in, 900);
    let ctx = e.auth.authenticate(&pair.access_token).await.unwrap();
    assert_eq!(ctx.device_id, pair.device_id);
    assert!(matches!(
        e.auth.authenticate("nonsense").await,
        Err(AuthError::InvalidToken)
    ));
    // Tokens are stored hashed, not in clear.
    let stored: Vec<String> = sqlx::query_scalar("SELECT access_hash FROM session")
        .fetch_all(e.store.pool())
        .await
        .unwrap();
    assert!(!stored.contains(&pair.access_token));
}

#[tokio::test]
async fn bad_password_bad_code_and_unknown_user_are_indistinguishable() {
    let e = Env::new().await;
    let mut unknown = e.req(PASSWORD, e.code());
    unknown.email = "nobody@example.com".into();
    let results = [
        e.auth.login(&e.req("wrong password!", e.code()), IP).await,
        e.auth.login(&e.req(PASSWORD, "000000".into()), IP).await,
        e.auth.login(&unknown, IP).await,
    ];
    for r in results {
        let err = r.unwrap_err();
        assert!(matches!(err, AuthError::InvalidCredentials), "{err:?}");
        assert_eq!(err.to_string(), "invalid credentials");
    }
}

#[tokio::test]
async fn totp_code_cannot_be_replayed() {
    let e = Env::new().await;
    let code = e.code();
    e.auth
        .login(&e.req(PASSWORD, code.clone()), IP)
        .await
        .unwrap();
    assert!(matches!(
        e.auth
            .login(&e.req(PASSWORD, code), "198.51.100.1".parse().unwrap())
            .await,
        Err(AuthError::InvalidCredentials)
    ));
}

#[tokio::test]
async fn access_token_expires_after_15_minutes() {
    let e = Env::new().await;
    let pair = e.login().await;
    e.advance(14 * 60);
    assert!(e.auth.authenticate(&pair.access_token).await.is_ok());
    e.advance(2 * 60);
    assert!(matches!(
        e.auth.authenticate(&pair.access_token).await,
        Err(AuthError::InvalidToken)
    ));
}

#[tokio::test]
async fn refresh_rotates_and_old_access_token_dies() {
    let e = Env::new().await;
    let first = e.login().await;
    e.advance(60);
    let second = e
        .auth
        .refresh(&first.refresh_token, Some(IP))
        .await
        .unwrap();
    assert_ne!(first.refresh_token, second.refresh_token);
    assert_eq!(first.device_id, second.device_id);
    assert!(e.auth.authenticate(&first.access_token).await.is_err());
    assert!(e.auth.authenticate(&second.access_token).await.is_ok());
    // Chain keeps working.
    let third = e.auth.refresh(&second.refresh_token, None).await.unwrap();
    assert!(e.auth.authenticate(&third.access_token).await.is_ok());
}

#[tokio::test]
async fn refresh_token_reuse_revokes_the_device() {
    let e = Env::new().await;
    let first = e.login().await;
    let second = e.auth.refresh(&first.refresh_token, None).await.unwrap();
    // The thief (or a stale client) replays the first refresh token.
    assert!(matches!(
        e.auth.refresh(&first.refresh_token, None).await,
        Err(AuthError::InvalidToken)
    ));
    // The legitimate newest tokens are dead too.
    assert!(e.auth.authenticate(&second.access_token).await.is_err());
    assert!(matches!(
        e.auth.refresh(&second.refresh_token, None).await,
        Err(AuthError::InvalidToken)
    ));
    let kinds: Vec<String> = sqlx::query_scalar("SELECT kind FROM audit_log ORDER BY id")
        .fetch_all(e.store.pool())
        .await
        .unwrap();
    assert!(
        kinds.contains(&"refresh_reuse_revoked".to_string()),
        "{kinds:?}"
    );
}

#[tokio::test]
async fn refresh_token_expires_after_90_days() {
    let e = Env::new().await;
    let pair = e.login().await;
    e.advance(91 * 24 * 3600);
    assert!(matches!(
        e.auth.refresh(&pair.refresh_token, None).await,
        Err(AuthError::InvalidToken)
    ));
}

#[tokio::test]
async fn revoking_a_device_blocks_it_immediately_and_lists_devices() {
    let e = Env::new().await;
    let a = e.login().await;
    let b = e.login().await;
    let ctx_a = AuthContext {
        user_id: e.auth.authenticate(&a.access_token).await.unwrap().user_id,
        device_id: a.device_id.clone(),
    };

    let devices = e.auth.list_devices(&ctx_a).await.unwrap();
    assert_eq!(devices.len(), 2);
    assert!(
        devices
            .iter()
            .find(|d| d.id == a.device_id)
            .unwrap()
            .current
    );
    assert!(
        !devices
            .iter()
            .find(|d| d.id == b.device_id)
            .unwrap()
            .current
    );

    e.auth.revoke_device(&ctx_a, &b.device_id).await.unwrap();
    assert!(e.auth.authenticate(&b.access_token).await.is_err());
    assert!(e.auth.refresh(&b.refresh_token, None).await.is_err());
    assert!(!e.auth.device_active(&b.device_id).await);
    assert!(e.auth.authenticate(&a.access_token).await.is_ok());
    assert_eq!(e.auth.list_devices(&ctx_a).await.unwrap().len(), 1);
    assert!(matches!(
        e.auth.revoke_device(&ctx_a, &b.device_id).await,
        Err(AuthError::NotFound)
    ));

    e.auth.logout(&ctx_a).await.unwrap();
    assert!(e.auth.authenticate(&a.access_token).await.is_err());
}

#[tokio::test]
async fn rate_limit_and_lockout_apply_per_ip() {
    let e = Env::new().await;
    for _ in 0..5 {
        let r = e
            .auth
            .login(&e.req("wrong password!", "000000".into()), IP)
            .await;
        assert!(matches!(r, Err(AuthError::InvalidCredentials)));
    }
    // Sixth attempt, even with perfect credentials, is refused.
    let r = e.auth.login(&e.req(PASSWORD, e.code()), IP).await;
    assert!(matches!(r, Err(AuthError::RateLimited { retry_after }) if retry_after > 0));
    // A different address is not affected.
    e.auth
        .login(&e.req(PASSWORD, e.code()), "198.51.100.2".parse().unwrap())
        .await
        .unwrap();
}

#[tokio::test]
async fn audit_log_records_logins_and_revocations() {
    let e = Env::new().await;
    let p = e.login().await;
    let ctx = e.auth.authenticate(&p.access_token).await.unwrap();
    let _ = e
        .auth
        .login(&e.req("wrong password!", "000000".into()), IP)
        .await;
    e.auth.logout(&ctx).await.unwrap();
    let rows = sqlx::query("SELECT kind, ip FROM audit_log ORDER BY id")
        .fetch_all(e.store.pool())
        .await
        .unwrap();
    let kinds: Vec<String> = rows.iter().map(|r| r.get("kind")).collect();
    assert_eq!(kinds, ["user_created", "login", "login_failed", "logout"]);
    assert_eq!(
        rows[1].get::<Option<String>, _>("ip").as_deref(),
        Some("203.0.113.5")
    );
}

#[tokio::test]
async fn only_one_owner_can_exist() {
    let e = Env::new().await;
    assert!(matches!(
        e.auth.create_user("other@example.com", PASSWORD).await,
        Err(AuthError::UserExists)
    ));
}
