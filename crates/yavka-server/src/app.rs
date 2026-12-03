//! The HTTP router: the API under `/api`, the web app for everything else,
//! the request guards, and security headers on every response.

use axum::Router;
use axum::http::{HeaderName, HeaderValue};
use axum::middleware;
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use serde_json::json;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;

use crate::auth::session::CurrentUser;
use crate::error::AppError;
use crate::guard;
use crate::state::AppState;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The commit this was built from (12 characters), or "unknown".
pub const COMMIT: &str = env!("YAVKA_COMMIT");
/// The day it was built (the commit's date), `2026-12-03`, or "unknown".
pub const BUILD_DATE: &str = env!("YAVKA_BUILD_DATE");

/// `0.1.2 (1a2b3c4d5e6f, 2026-12-03, linux/aarch64)`.
pub fn long_version() -> String {
    format!("{VERSION} ({COMMIT}, {BUILD_DATE}, {}/{})", std::env::consts::OS, std::env::consts::ARCH)
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .merge(crate::auth::routes())
        .route("/dashboard", get(dashboard))
        .merge(crate::checks::api::routes())
        .merge(crate::host::routes())
        .merge(crate::docker::routes())
        .merge(crate::lab::edit::routes())
        .merge(crate::widgets::routes())
        // Unknown API paths answer in JSON, never with the web app's HTML.
        .fallback(|| async { AppError::NotFound })
        // API answers can hold private data about the lab: never cache them.
        .layer(header("cache-control", "no-store"));

    let mut app = Router::new().nest("/api", api);
    if let Some(dir) = &state.cfg.web_dir {
        // Single-page app: unknown paths get index.html and the app routes them.
        let index = ServeFile::new(dir.join("index.html"));
        let files = Router::new()
            .fallback_service(ServeDir::new(dir).fallback(index))
            .layer(middleware::map_response(cache_static));
        app = app.fallback_service(files);
    }

    app.layer(middleware::from_fn(guard::check_origin))
        .layer(middleware::from_fn_with_state(state.clone(), guard::check_host))
        .layer(header("x-content-type-options", "nosniff"))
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
        .layer(middleware::from_fn(log_request))
        .with_state(state)
}

/// One log line per request: debug normally, warn for a server error or a
/// slow answer. The path only: no query string, headers or cookies.
async fn log_request(req: axum::extract::Request, next: middleware::Next) -> axum::response::Response {
    let started = std::time::Instant::now();
    let method = req.method().clone();
    let path = req.uri().path().chars().take(200).collect::<String>();
    let res = next.run(req).await;
    let ms = started.elapsed().as_millis() as u64;
    let status = res.status().as_u16();
    // The live stream stays open for as long as the page is; its time says nothing.
    let slow = ms > 2000 && path != "/api/stream";
    if status >= 500 {
        tracing::warn!(%method, path, status, ms, "request failed");
    } else if slow {
        tracing::warn!(%method, path, status, ms, "slow request");
    } else {
        tracing::debug!(%method, path, status, ms, "request");
    }
    res
}

/// Caching for the web app's files. Hashed build files never change, so
/// they are kept for a year; everything else (index.html above all) is
/// checked again each time, so an upgrade is never hidden behind an old copy.
async fn cache_static(uri: axum::http::Uri, mut res: axum::response::Response) -> axum::response::Response {
    // A missing build file must not be answered with index.html (and then
    // kept for a year as a script): it is simply not there.
    let is_html = res
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    if uri.path().starts_with("/_app/") && is_html {
        let mut nf = axum::http::StatusCode::NOT_FOUND.into_response();
        nf.headers_mut().insert(axum::http::header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        return nf;
    }
    let value = if uri.path().starts_with("/_app/immutable/") && res.status().is_success() {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    res.headers_mut().insert(axum::http::header::CACHE_CONTROL, HeaderValue::from_static(value));
    res
}

fn header(name: &'static str, value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::if_not_present(HeaderName::from_static(name), HeaderValue::from_static(value))
}

/// Everything the dashboard shows from the config, and the config's state.
/// Problems are for admins: they can fix the file.
async fn dashboard(axum::extract::State(st): axum::extract::State<AppState>, user: CurrentUser) -> impl IntoResponse {
    let s = st.lab.snapshot();
    let config = if user.is_admin {
        json!({
            "file": st.lab.path().display().to_string(),
            "files": s.files,
            "loaded_at": s.loaded_at,
            "errors": s.errors,
            "warnings": s.warnings,
        })
    } else {
        json!({ "loaded_at": s.loaded_at, "errors": [], "warnings": [] })
    };
    Json(json!({
        "revision": s.revision,
        "title": s.dashboard.title,
        "groups": s.dashboard.groups,
        "bookmarks": s.dashboard.bookmarks,
        "config": config,
    }))
}

/// Liveness for container health checks and the web app. Says nothing about the lab.
async fn health() -> impl IntoResponse {
    Json(json!({ "status": "ok", "version": VERSION, "commit": COMMIT }))
}
