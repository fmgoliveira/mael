//! `GET /api/v1/health`.

use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

/// Response body of the health endpoint.
#[derive(Debug, Serialize)]
struct Health {
    status: &'static str,
    version: &'static str,
}

async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        version: crate::VERSION,
    })
}

pub fn routes() -> Router {
    Router::new().route("/health", get(health))
}
