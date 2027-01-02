//! Mael sync server library: configuration, HTTP API and process lifecycle.
//! The `mael-server` binary is a thin wrapper around this crate so tests can drive the router directly.

pub mod api;
pub mod backup;
pub mod cli;
pub mod config;
pub mod providers;
pub mod proxy;
pub mod push;
pub mod shares;
pub mod state;
pub mod static_files;
pub mod unsub;

use std::net::SocketAddr;

use std::sync::Arc;

use config::{Config, LogFormat};
use mael_core::auth::AuthService;
use mael_store::blobs::BlobStore;
use mael_store::Store;
use mael_sync::ops::OpsEngine;
use mael_sync::supervisor::{AdapterFactory, Supervisor, SupervisorConfig};
use state::AppState;
use tracing_subscriber::EnvFilter;

/// Version string reported by `mael-server --version`, the health endpoint, `/status` and backups.
///
/// Release images set `MAEL_VERSION` at compile time (the tag without its `v`, see
/// `deploy/Dockerfile`); other builds report `<crate version>-dev`.
pub const VERSION: &str = match option_env!("MAEL_VERSION") {
    Some(v) if !v.is_empty() => v,
    _ => concat!(env!("CARGO_PKG_VERSION"), "-dev"),
};

/// Installs the global `tracing` subscriber according to `config`.
pub fn init_logging(config: &Config) -> anyhow::Result<()> {
    let filter = EnvFilter::try_new(&config.log_filter)
        .map_err(|e| anyhow::anyhow!("MAEL_LOG is invalid: {e}"))?;
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    match config.log_format {
        LogFormat::Json => builder.json().try_init(),
        LogFormat::Pretty => builder.try_init(),
    }
    .map_err(|e| anyhow::anyhow!("could not initialise logging: {e}"))
}

/// Resolves when SIGTERM or Ctrl-C is received.
pub async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received");
}

/// Name of the database file inside the data directory.
pub const DB_FILE: &str = "mael.db";

/// Directory (inside the data directory) of the search index. It is derived data: delete it, or
/// run `mael-server reindex`, to rebuild it.
pub const INDEX_DIR: &str = "index";

/// Opens the database and blob store under `config.data_dir` and builds the shared state.
pub async fn build_state(config: &Config) -> anyhow::Result<AppState> {
    api::status::mark_started();
    std::fs::create_dir_all(&config.data_dir).map_err(|e| {
        anyhow::anyhow!(
            "cannot create MAEL_DATA_DIR {}: {e}",
            config.data_dir.display()
        )
    })?;
    let store = Store::open(&config.data_dir.join(DB_FILE)).await?;
    let blobs = BlobStore::open(&config.data_dir).await?;
    let auth = Arc::new(AuthService::new(store.clone(), config.master_key.clone()));
    let http =
        mael_core::tls::http_client().map_err(|e| anyhow::anyhow!("no HTTPS client: {e}"))?;
    let creds = |p: &Option<(String, String)>| {
        p.as_ref()
            .map(|(id, secret)| mael_core::oauth::ClientCredentials {
                client_id: id.clone(),
                client_secret: secret.clone(),
            })
    };
    let oauth = mael_core::oauth::OAuthClient::new(
        http,
        creds(&config.google),
        creds(&config.microsoft),
        mael_core::oauth::Endpoints::production(&config.ms_tenant),
    );
    let factory: Arc<dyn AdapterFactory> = Arc::new(providers::Providers::new(
        oauth.clone(),
        store.clone(),
        config.master_key.clone(),
    ));
    let push =
        match &config.fcm_credentials {
            Some(path) => {
                let http = mael_core::tls::http_client().map_err(|e| anyhow::anyhow!("{e}"))?;
                Some(mael_push::FcmClient::from_file(path, http).map_err(|e| {
                    anyhow::anyhow!("MAEL_FCM_CREDENTIALS ({}): {e}", path.display())
                })?)
            }
            None => None,
        };
    let mut ops = OpsEngine::new(
        store.clone(),
        blobs.clone(),
        config.master_key.clone(),
        factory.clone(),
    )
    .with_poster(Arc::new(unsub::HttpPoster {
        allow_private: false,
    }));
    if let Some(fcm) = &push {
        ops = ops.with_notifier(Arc::new(push::FcmNotifier::new(store.clone(), fcm.clone())));
    }
    ops.register_jobs();
    let supervisor = Supervisor::new(
        store.clone(),
        blobs.clone(),
        config.master_key.clone(),
        factory,
        SupervisorConfig::default(),
    )
    .with_ops(ops.clone());
    let index_dir = config.data_dir.join(INDEX_DIR);
    let search = mael_search::SearchIndex::open(&index_dir).map_err(|e| {
        anyhow::anyhow!(
            "cannot open the search index in {}: {e}",
            index_dir.display()
        )
    })?;
    let indexer = mael_search::indexer::Indexer::new(
        store.clone(),
        blobs.clone(),
        search.clone(),
        &index_dir,
    );
    Ok(AppState {
        search,
        indexer,
        store,
        blobs,
        auth,
        supervisor,
        ops,
        oauth,
        img_allow_private: false,
        push,
        key: config.master_key.clone(),
        trust_proxy: config.trust_proxy,
        cors_origins: config.cors_origins.clone(),
        public_url: config.public_url.clone(),
        shares: shares::ShareConfig::new(config.share_max_file, config.share_max_total),
    })
}

/// Serves the API until `shutdown` resolves, letting in-flight requests finish.
pub async fn serve(
    config: &Config,
    shutdown: impl std::future::Future<Output = ()> + Send + 'static,
) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(config.bind).await?;
    tracing::info!(addr = %listener.local_addr()?, version = VERSION, "listening");
    let state = build_state(config).await?;
    state.supervisor.start_all().await?;
    state.indexer.clone().spawn();
    if let Err(e) = (shares::Janitor {
        store: state.store.clone(),
        blobs: state.blobs.clone(),
        scheduler: state.ops.scheduler().clone(),
    })
    .start()
    .await
    {
        tracing::warn!(error = %e, "could not schedule the sweep of expired download links");
    }
    if let Err(e) = state.ops.backfill_category_rules().await {
        tracing::warn!(error = %e, "could not create rules for remembered categories");
    }
    match state.ops.recover_outbox().await {
        Ok(0) => {}
        Ok(n) => tracing::info!(count = n, "queued mail without a job was scheduled again"),
        Err(e) => tracing::warn!(error = %e, "could not check the outbox"),
    }
    match state.ops.recover_draft_mirrors().await {
        Ok(0) => {}
        Ok(n) => tracing::info!(
            count = n,
            "drafts will be brought in line with their providers"
        ),
        Err(e) => tracing::warn!(error = %e, "could not check draft copies"),
    }
    match state.ops.repair_draft_copies().await {
        Ok(0) => {}
        Ok(n) => tracing::info!(
            count = n,
            "copies of drafts stored as messages were dropped"
        ),
        Err(e) => tracing::warn!(error = %e, "could not clean up draft copies"),
    }
    match mael_sync::ingest::move_scheduled_out_of_sent(&state.store).await {
        Ok(0) => {}
        Ok(n) => tracing::info!(count = n, "scheduled mail was moved out of Sent"),
        Err(e) => tracing::warn!(error = %e, "could not move scheduled mail out of Sent"),
    }
    match mael_sync::ingest::restore_missing_headers(&state.store, &state.blobs).await {
        Ok(0) => {}
        Ok(n) => tracing::info!(
            count = n,
            "headers of messages stored without them were restored"
        ),
        Err(e) => tracing::warn!(error = %e, "could not restore missing message headers"),
    }
    {
        // Bodies cached before tracker detection existed are analysed in the background.
        let (store, blobs) = (state.store.clone(), state.blobs.clone());
        tokio::spawn(async move {
            match mael_sync::ingest::analyse_cached_trackers(&store, &blobs).await {
                Ok(0) => {}
                Ok(n) => tracing::info!(
                    count = n,
                    "cached message bodies were analysed for trackers"
                ),
                Err(e) => {
                    tracing::warn!(error = %e, "could not analyse cached bodies for trackers")
                }
            }
        });
    }
    {
        // Conversations that predate bundles get theirs in the background.
        let store = state.store.clone();
        tokio::spawn(async move {
            match mael_sync::bundles::assign_existing(&store).await {
                Ok(0) => {}
                Ok(n) => {
                    tracing::info!(count = n, "existing conversations were sorted into bundles")
                }
                Err(e) => tracing::warn!(error = %e, "could not sort conversations into bundles"),
            }
        });
    }
    // Catches up on everything that came due while the server was down, then keeps time.
    let jobs = state.ops.scheduler().spawn();
    let supervisor = state.supervisor.clone();
    let app = api::router(state);
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await?;
    supervisor.shutdown();
    jobs.abort();
    tracing::info!("server stopped");
    Ok(())
}
