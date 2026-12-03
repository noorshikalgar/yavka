//! Widgets against fake apps on a local port: the requests they make, the
//! keys they send, and what a failure says.

use std::sync::Arc;

use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde_json::{Value, json};

use super::*;
use crate::lab::widget::{WidgetDef, spec};

/// Serves `app` on a free local port; returns its address.
pub async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

pub async fn widgets() -> (Arc<Widgets>, tempfile::TempDir) {
    let db = crate::db::open_memory().await;
    let dir = tempfile::tempdir().unwrap();
    let lab = Arc::new(LabStore::open(dir.path().to_path_buf()));
    let docker = crate::docker::Discovery::new(None, lab.clone());
    let engine = Engine::new(db, lab.clone(), docker).unwrap();
    (Widgets::new(lab, engine).unwrap(), dir)
}

pub fn widget(yaml: &str, url: &str) -> WidgetSpec {
    let def: WidgetDef = serde_saphyr::from_str(yaml).unwrap();
    spec(&def, url).unwrap().0
}

pub fn json_or(status: StatusCode, v: Value) -> Response {
    (status, axum::Json(v)).into_response()
}

pub fn values(s: &WidgetState) -> Vec<(String, String)> {
    s.fields.iter().map(|f| (f.label.clone(), f.value.clone())).collect()
}

fn arr_app() -> Router {
    let key_ok = |h: &HeaderMap| h.get("x-api-key").is_some_and(|v| v == "sonarr-key");
    Router::new()
        .route(
            "/api/v3/queue/status",
            get(move |h: HeaderMap| async move {
                if !key_ok(&h) {
                    return json_or(StatusCode::UNAUTHORIZED, json!({ "error": "Unauthorized" }));
                }
                json_or(StatusCode::OK, json!({ "totalCount": 2, "errors": false, "warnings": false }))
            }),
        )
        .route(
            "/api/v3/wanted/missing",
            get(|| async { json_or(StatusCode::OK, json!({ "totalRecords": 7, "records": [] })) }),
        )
        .route("/api/v3/health", get(|| async { json_or(StatusCode::OK, json!([])) }))
        .route("/html/api/v3/queue/status", get(|| async { "<html>Sign in</html>" }))
}

#[tokio::test]
async fn sonarr_with_its_key() {
    let base = serve(arr_app()).await;
    let (w, _dir) = widgets().await;
    let s = w.read("media/sonarr", &widget("type: sonarr\nkey: sonarr-key\n", &base)).await;
    assert_eq!(s.error, None);
    assert_eq!(
        values(&s),
        [("Queued".into(), "2".into()), ("Missing".into(), "7".into()), ("Health".into(), "OK".into())]
    );
    assert!(s.read_at.is_some());
    assert_eq!(w.states().len(), 1);
}

#[tokio::test]
async fn jellyfin_with_its_token() {
    let app = Router::new()
        .route(
            "/Sessions",
            get(|h: HeaderMap| async move {
                let auth = h.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
                if auth != "MediaBrowser Token=\"jf-key\"" {
                    return json_or(StatusCode::UNAUTHORIZED, json!(null));
                }
                json_or(StatusCode::OK, json!([{ "NowPlayingItem": { "Name": "x" } }]))
            }),
        )
        .route("/Items/Counts", get(|| async { json_or(StatusCode::OK, json!({ "MovieCount": 3 })) }));
    let base = serve(app).await;
    let (w, _dir) = widgets().await;
    let s = w
        .read(
            "media/jellyfin",
            &widget(
                "type: jellyfin
key: jf-key
",
                &base,
            ),
        )
        .await;
    assert_eq!(values(&s), [("Playing".into(), "1".into()), ("Movies".into(), "3".into())], "{:?}", s.error);
    let s = w
        .read(
            "media/jf2",
            &widget(
                "type: jellyfin
key: nope
",
                &base,
            ),
        )
        .await;
    assert!(s.error.unwrap().contains("Jellyfin refused the key"));
}

#[tokio::test]
async fn failures_in_words_keep_the_last_numbers() {
    let base = serve(arr_app()).await;
    let (w, _dir) = widgets().await;
    let good = widget("type: sonarr\nkey: sonarr-key\n", &base);
    w.read("media/sonarr", &good).await;
    let s = w.read("media/sonarr", &widget("type: sonarr\nkey: wrong\n", &base)).await;
    assert!(s.error.as_deref().unwrap().contains("refused the key (HTTP 401)"), "{:?}", s.error);
    assert_eq!(s.fields.len(), 3, "the last numbers stay, marked as failed");

    let s = w.read("media/html", &widget("type: radarr\nkey: k\n", &format!("{base}/html"))).await;
    assert!(s.error.as_deref().unwrap().contains("not with JSON"), "{:?}", s.error);
    let s = w.read("media/gone", &widget("type: radarr\nkey: k\n", "http://127.0.0.1:1")).await;
    assert!(s.error.as_deref().unwrap().contains("refused"), "{:?}", s.error);
    let s = w.read("media/env", &widget("type: radarr\nkey: ${YAVKA_TEST_NO_SUCH_VAR}\n", &base)).await;
    assert!(s.error.as_deref().unwrap().contains("YAVKA_TEST_NO_SUCH_VAR is not set"), "{:?}", s.error);
}
