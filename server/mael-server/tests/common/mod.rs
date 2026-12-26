#![allow(dead_code)]

use axum::body::Body;
use axum::http::{Request, Response, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use mael_core::auth::{totp_code_at, AuthService};
use mael_core::crypto::MasterKey;
use mael_server::state::AppState;
use mael_store::blobs::BlobStore;
use mael_store::Store;
use serde_json::{json, Value};
use tower::ServiceExt;

pub const PASSWORD: &str = "correct horse battery";

pub struct TestApp {
    pub _dir: tempfile::TempDir,
    pub router: Router,
    pub state: AppState,
    pub totp_secret: Vec<u8>,
}

impl TestApp {
    /// Server with an owner already created.
    pub async fn new() -> Self {
        Self::with_cors(vec![]).await
    }

    /// Same, with these origins allowed to call the API cross-origin.
    pub async fn with_cors(cors_origins: Vec<String>) -> Self {
        Self::build(
            cors_origins,
            None,
            mael_server::shares::ShareConfig::default(),
        )
        .await
    }

    /// Server whose public links work: a public URL and these size limits.
    pub async fn with_shares(max_file: u64, max_total: u64) -> Self {
        Self::build(
            vec![],
            Some("https://mail.example.test".into()),
            mael_server::shares::ShareConfig::new(max_file, max_total),
        )
        .await
    }

    async fn build(
        cors_origins: Vec<String>,
        public_url: Option<String>,
        shares: mael_server::shares::ShareConfig,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("t.db")).await.unwrap();
        let blobs = BlobStore::open(dir.path()).await.unwrap();
        let key = MasterKey::from_bytes([5; 32]);
        let auth = std::sync::Arc::new(AuthService::new(store.clone(), key.clone()));
        let (_, uri) = auth.create_user("me@example.com", PASSWORD).await.unwrap();
        let b32 = uri
            .split("secret=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap();
        let totp_secret = totp_rs::Secret::try_from_base32(b32)
            .unwrap()
            .as_bytes()
            .to_vec();
        let oauth = mael_core::oauth::OAuthClient::new(
            mael_core::tls::test_http_client(),
            None,
            None,
            mael_core::oauth::Endpoints::production("common"),
        );
        let factory: std::sync::Arc<dyn mael_sync::supervisor::AdapterFactory> =
            std::sync::Arc::new(mael_server::providers::Providers::new(
                oauth.clone(),
                store.clone(),
                key.clone(),
            ));
        let supervisor = mael_sync::supervisor::Supervisor::new(
            store.clone(),
            blobs.clone(),
            key.clone(),
            factory.clone(),
            mael_sync::supervisor::SupervisorConfig::default(),
        );
        let ops =
            mael_sync::ops::OpsEngine::new(store.clone(), blobs.clone(), key.clone(), factory);
        let index_dir = dir.path().join("index");
        let search = mael_search::SearchIndex::in_ram().unwrap();
        let indexer = mael_search::indexer::Indexer::new(
            store.clone(),
            blobs.clone(),
            search.clone(),
            &index_dir,
        );
        let state = AppState {
            search,
            indexer,
            store,
            blobs,
            auth,
            supervisor,
            ops,
            oauth,
            img_allow_private: false,
            push: None,
            key,
            trust_proxy: true,
            cors_origins,
            public_url,
            shares,
        };
        let router = mael_server::api::router(state.clone());
        Self {
            _dir: dir,
            router,
            state,
            totp_secret,
        }
    }

    pub fn code(&self) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        totp_code_at(&self.totp_secret, now)
    }

    pub async fn send(&self, req: Request<Body>) -> (StatusCode, Response<Body>) {
        let res = self.router.clone().oneshot(req).await.unwrap();
        (res.status(), res)
    }

    pub async fn json(&self, req: Request<Body>) -> (StatusCode, Value) {
        let (status, res) = self.send(req).await;
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let v = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or(Value::Null)
        };
        (status, v)
    }

    /// A code for the step `steps` after now (each code can be used once).
    pub fn code_ahead(&self, steps: u64) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        totp_code_at(&self.totp_secret, now + 30 * steps)
    }

    /// Logs in with the code `steps` ahead, for a second device in the same test.
    pub async fn login_ahead(&self, ip: &str, steps: u64) -> (StatusCode, Value) {
        self.json(post_json(
            "/api/v1/auth/login",
            json!({"email":"me@example.com","password":PASSWORD,"totp":self.code_ahead(steps),"device_name":"Test2","platform":"web"}),
            Some(ip),
        ))
        .await
    }

    pub async fn login(&self, ip: &str) -> (StatusCode, Value) {
        self.json(post_json(
            "/api/v1/auth/login",
            json!({"email":"me@example.com","password":PASSWORD,"totp":self.code(),"device_name":"Test","platform":"web"}),
            Some(ip),
        ))
        .await
    }
}

pub fn post_json(uri: &str, body: Value, ip: Option<&str>) -> Request<Body> {
    let mut b = Request::post(uri).header("content-type", "application/json");
    if let Some(ip) = ip {
        b = b.header("x-forwarded-for", ip);
    }
    b.body(Body::from(body.to_string())).unwrap()
}

pub fn get(uri: &str, token: Option<&str>) -> Request<Body> {
    let mut b = Request::get(uri);
    if let Some(t) = token {
        b = b.header("authorization", format!("Bearer {t}"));
    }
    b.body(Body::empty()).unwrap()
}
