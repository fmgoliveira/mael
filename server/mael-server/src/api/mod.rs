//! HTTP API, versioned under `/api/v1`.

mod accounts;
mod auth;
mod avatars;
mod changes;
mod error;
mod events;
mod health;
pub mod img;
mod library;
mod oauth;
mod ops;
mod productivity;
mod search;
mod threads;
mod uploads;

pub use auth::require_auth;
pub use error::ApiError;

use axum::http::{HeaderName, Request};
use axum::middleware;
use axum::Router;
use tower_http::request_id::{
    MakeRequestId, PropagateRequestIdLayer, RequestId, SetRequestIdLayer,
};
use tower_http::trace::TraceLayer;

use crate::proxy;
use crate::state::AppState;

const REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

/// Generates a random request id when the caller did not send one.
#[derive(Clone, Copy)]
struct UuidRequestId;

impl MakeRequestId for UuidRequestId {
    fn make_request_id<B>(&mut self, _req: &Request<B>) -> Option<RequestId> {
        let id = uuid::Uuid::new_v4().to_string();
        Some(RequestId::new(id.parse().ok()?))
    }
}

/// Builds the full application router.
///
/// Routes in the protected group require a bearer token (see [`require_auth`]).
pub fn router(state: AppState) -> Router {
    let trust_proxy = state.trust_proxy;
    let protected = Router::new()
        .merge(auth::protected_routes())
        .merge(accounts::routes())
        .merge(ops::routes())
        .merge(oauth::routes())
        .merge(changes::routes())
        .merge(threads::routes())
        .merge(uploads::routes())
        .merge(library::routes())
        .merge(productivity::routes())
        .merge(search::routes())
        .merge(avatars::routes())
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_auth,
        ));
    let v1 = Router::new()
        .merge(health::routes())
        .merge(auth::public_routes())
        .merge(events::routes())
        .merge(img::routes())
        .merge(oauth::public_routes())
        .merge(protected)
        .with_state(state);

    Router::new()
        .nest("/api/v1", v1)
        .fallback(crate::static_files::handler)
        .layer(middleware::from_fn_with_state(
            trust_proxy,
            proxy::attach_client_info,
        ))
        // Only method, path and request id are logged: never query strings, headers or bodies.
        .layer(
            TraceLayer::new_for_http().make_span_with(|req: &Request<_>| {
                let id = req
                    .headers()
                    .get(&REQUEST_ID)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("-");
                tracing::info_span!("request", method = %req.method(), path = %req.uri().path(), request_id = %id)
            }),
        )
        .layer(PropagateRequestIdLayer::new(REQUEST_ID))
        .layer(SetRequestIdLayer::new(REQUEST_ID, UuidRequestId))
}
