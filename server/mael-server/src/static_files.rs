//! Serves the built web app (`web/dist`) at `/` with a single-page-app fallback.
//!
//! Release builds embed the files in the binary; debug builds read them from disk, so a running dev
//! server picks up `npm run build` without a recompile. When `web/dist` does not exist at build
//! time the embed is empty and `/` answers 404 with a hint (the API still works).

use axum::body::Body;
use axum::http::{header, HeaderValue, Method, StatusCode, Uri};
use axum::response::Response;
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../web/dist/"]
#[allow_missing = true]
struct Dist;

const INDEX: &str = "index.html";

/// Fallback handler for every path that is not an API route.
pub async fn handler(method: Method, uri: Uri) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return status(StatusCode::METHOD_NOT_ALLOWED);
    }
    let path = uri.path().trim_start_matches('/');
    if path == "api" || path.starts_with("api/") {
        return status(StatusCode::NOT_FOUND);
    }
    let wanted = if path.is_empty() { INDEX } else { path };
    if let Some(file) = Dist::get(wanted) {
        return respond(wanted, file, &method);
    }
    // A path with a file extension is a missing asset, not a client-side route.
    let last = wanted.rsplit('/').next().unwrap_or(wanted);
    if last.contains('.') {
        return status(StatusCode::NOT_FOUND);
    }
    match Dist::get(INDEX) {
        Some(file) => respond(INDEX, file, &method),
        None => {
            let mut res = Response::new(Body::from(
                "The web app is not built. Run `npm ci && npm run build` in web/ and rebuild the server.",
            ));
            *res.status_mut() = StatusCode::NOT_FOUND;
            res
        }
    }
}

fn respond(path: &str, file: rust_embed::EmbeddedFile, method: &Method) -> Response {
    let mime = file.metadata.mimetype().to_owned();
    // Vite fingerprints everything under assets/, so it can be cached forever; the shell must revalidate.
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else if path == INDEX {
        "no-cache"
    } else {
        "public, max-age=86400"
    };
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        Body::from(file.data.into_owned())
    };
    let mut res = Response::new(body);
    let h = res.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&mime) {
        h.insert(header::CONTENT_TYPE, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if path == INDEX {
        h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
        h.insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        );
    }
    res
}

fn status(code: StatusCode) -> Response {
    let mut res = Response::new(Body::empty());
    *res.status_mut() = code;
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn api_paths_never_fall_back_to_the_app() {
        assert_eq!(
            handler(Method::GET, "/api/v1/nope".parse().unwrap())
                .await
                .status(),
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn only_get_and_head_are_served() {
        assert_eq!(
            handler(Method::POST, "/".parse().unwrap()).await.status(),
            StatusCode::METHOD_NOT_ALLOWED
        );
    }

    #[tokio::test]
    async fn missing_assets_are_404_and_routes_fall_back() {
        let missing = handler(Method::GET, "/assets/nope.js".parse().unwrap()).await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        // With a built dist the route serves index.html; without one it is the build hint (404).
        let route = handler(Method::GET, "/mail/all_inboxes".parse().unwrap()).await;
        let built = Dist::get(INDEX).is_some();
        assert_eq!(route.status() == StatusCode::OK, built);
    }
}
