//! The HTTP router: the API under `/api`, the web app for everything else,
//! and security headers on every response.

use axum::Router;
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use serde_json::json;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::config::Config;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn router(cfg: &Config) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        // Unknown API paths answer in JSON, never with the web app's HTML.
        .fallback(api_not_found);

    let mut app = Router::new().nest("/api", api);
    if let Some(dir) = &cfg.web_dir {
        // Single-page app: unknown paths get index.html and the app routes them.
        let index = ServeFile::new(dir.join("index.html"));
        app = app.fallback_service(ServeDir::new(dir).fallback(index));
    }

    app.layer(header("x-content-type-options", "nosniff"))
        .layer(header("referrer-policy", "no-referrer"))
        .layer(header("x-frame-options", "DENY"))
        // The web app adds its full policy, with hashes for its start-up
        // script, as a <meta> tag. This header adds what a meta tag cannot.
        .layer(header(
            "content-security-policy",
            "frame-ancestors 'none'; object-src 'none'; base-uri 'self'; form-action 'self'",
        ))
        .layer(header(
            "permissions-policy",
            "camera=(), microphone=(), geolocation=(), payment=(), usb=(), interest-cohort=()",
        ))
        .layer(header("cross-origin-opener-policy", "same-origin"))
        .layer(TraceLayer::new_for_http())
}

fn header(name: &'static str, value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::if_not_present(HeaderName::from_static(name), HeaderValue::from_static(value))
}

/// Liveness for container health checks and the web app. Says nothing about the lab.
async fn health() -> impl IntoResponse {
    Json(json!({ "status": "ok", "version": VERSION }))
}

async fn api_not_found() -> impl IntoResponse {
    (StatusCode::NOT_FOUND, Json(json!({ "error": "not_found", "message": "No such API endpoint." })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn cfg(web_dir: Option<std::path::PathBuf>) -> Config {
        Config { bind: "127.0.0.1:0".parse().unwrap(), data_dir: "data".into(), web_dir }
    }

    async fn get_path(app: Router, path: &str) -> (StatusCode, axum::http::HeaderMap, String) {
        let res = app.oneshot(Request::get(path).body(Body::empty()).unwrap()).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let body = res.into_body().collect().await.unwrap().to_bytes();
        (status, headers, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn health_reports_ok_and_version() {
        let (status, headers, body) = get_path(router(&cfg(None)), "/api/health").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers["content-type"], "application/json");
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["status"], "ok");
        assert_eq!(v["version"], VERSION);
    }

    #[tokio::test]
    async fn unknown_api_path_is_json_404() {
        let (status, _, body) = get_path(router(&cfg(None)), "/api/nope").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(body.contains("not_found"), "{body}");
    }

    #[tokio::test]
    async fn security_headers_on_every_response() {
        for path in ["/api/health", "/api/nope"] {
            let (_, h, _) = get_path(router(&cfg(None)), path).await;
            assert_eq!(h["x-content-type-options"], "nosniff", "{path}");
            assert_eq!(h["x-frame-options"], "DENY", "{path}");
            assert_eq!(h["referrer-policy"], "no-referrer", "{path}");
            assert!(h["content-security-policy"].to_str().unwrap().contains("frame-ancestors 'none'"), "{path}");
            assert!(h.contains_key("permissions-policy"), "{path}");
        }
    }

    #[tokio::test]
    async fn web_app_and_spa_fallback() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), "<!doctype html><title>Yavka</title>").unwrap();
        std::fs::write(dir.path().join("app.js"), "console.log(1)").unwrap();
        let app = router(&cfg(Some(dir.path().to_path_buf())));

        let (s, _, body) = get_path(app.clone(), "/").await;
        assert_eq!(s, StatusCode::OK);
        assert!(body.contains("<title>Yavka</title>"));

        let (s, _, body) = get_path(app.clone(), "/services/proxmox").await;
        assert_eq!(s, StatusCode::OK, "client-side routes get index.html");
        assert!(body.contains("<title>Yavka</title>"));

        let (s, _, body) = get_path(app.clone(), "/app.js").await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(body, "console.log(1)");

        // The API is never shadowed by the web app.
        let (s, _, body) = get_path(app, "/api/nope").await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        assert!(!body.contains("<title>"));
    }

    #[tokio::test]
    async fn path_traversal_does_not_escape_web_dir() {
        let root = tempfile::tempdir().unwrap();
        let web = root.path().join("web");
        std::fs::create_dir(&web).unwrap();
        std::fs::write(web.join("index.html"), "INDEX").unwrap();
        std::fs::write(root.path().join("secret.txt"), "SECRET").unwrap();
        let app = router(&cfg(Some(web)));
        for path in ["/../secret.txt", "/%2e%2e/secret.txt", "/..%2fsecret.txt"] {
            let (_, _, body) = get_path(app.clone(), path).await;
            assert!(!body.contains("SECRET"), "{path} leaked a file outside the web dir");
        }
    }
}
