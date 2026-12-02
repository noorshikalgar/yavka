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
use tower_http::trace::TraceLayer;

use crate::auth::session::CurrentUser;
use crate::error::AppError;
use crate::guard;
use crate::state::AppState;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .merge(crate::auth::routes())
        .route("/dashboard", get(dashboard))
        .merge(crate::checks::api::routes())
        // Unknown API paths answer in JSON, never with the web app's HTML.
        .fallback(|| async { AppError::NotFound })
        // API answers can hold private data about the lab: never cache them.
        .layer(header("cache-control", "no-store"));

    let mut app = Router::new().nest("/api", api);
    if let Some(dir) = &state.cfg.web_dir {
        // Single-page app: unknown paths get index.html and the app routes them.
        let index = ServeFile::new(dir.join("index.html"));
        app = app.fallback_service(ServeDir::new(dir).fallback(index));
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
        .layer(TraceLayer::new_for_http())
        .with_state(state)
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
    Json(json!({ "status": "ok", "version": VERSION }))
}
