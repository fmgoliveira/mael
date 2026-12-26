//! HTTP API, versioned under `/api/v1`.

mod accounts;
mod agenda;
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
mod push;
mod search;
mod senders;
pub mod status;
mod threads;
mod uploads;

pub use auth::require_auth;
pub use error::ApiError;

use axum::http::{header, HeaderName, HeaderValue, Method, Request};
use axum::middleware;
use axum::Router;
use tower_http::cors::CorsLayer;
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

/// CORS for the API, only when `MAEL_CORS_ORIGINS` names origins (the Windows app's webview).
/// The API uses bearer tokens, not cookies, so no credentials mode is needed.
fn cors_layer(origins: &[String]) -> Option<CorsLayer> {
    let allowed: Vec<HeaderValue> = origins
        .iter()
        .filter_map(|o| HeaderValue::from_str(o).ok())
        .collect();
    if allowed.is_empty() {
        return None;
    }
    Some(
        CorsLayer::new()
            .allow_origin(allowed)
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
            ])
            .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, REQUEST_ID])
            .expose_headers([header::RETRY_AFTER, REQUEST_ID, header::CONTENT_DISPOSITION])
            .max_age(std::time::Duration::from_secs(600)),
    )
}

/// Builds the full application router.
///
/// Routes in the protected group require a bearer token (see [`require_auth`]).
pub fn router(state: AppState) -> Router {
    let trust_proxy = state.trust_proxy;
    let cors = cors_layer(&state.cors_origins);
    let protected = Router::new()
        .merge(auth::protected_routes())
        .merge(accounts::routes())
        .merge(agenda::routes())
        .merge(ops::routes())
        .merge(oauth::routes())
        .merge(changes::routes())
        .merge(threads::routes())
        .merge(uploads::routes())
        .merge(library::routes())
        .merge(productivity::routes())
        .merge(senders::routes())
        .merge(search::routes())
        .merge(avatars::routes())
        .merge(push::routes())
        .merge(status::routes())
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
    // Outermost on the API so a preflight is answered before authentication.
    let v1 = match cors {
        Some(cors) => v1.layer(cors),
        None => v1,
    };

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
