//! HTTP API, versioned under `/api/v1`.

mod health;

use axum::http::{HeaderName, Request};
use axum::middleware;
use axum::Router;
use tower_http::request_id::{
    MakeRequestId, PropagateRequestIdLayer, RequestId, SetRequestIdLayer,
};
use tower_http::trace::TraceLayer;

use crate::proxy;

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
/// `trust_proxy` controls whether `X-Forwarded-*` headers are believed.
pub fn router(trust_proxy: bool) -> Router {
    let v1 = Router::new().merge(health::routes());

    Router::new()
        .nest("/api/v1", v1)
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
