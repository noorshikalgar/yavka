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
async fn uptime_kuma_by_its_status_page() {
    let app = Router::new().route(
        "/api/status-page/heartbeat/{slug}",
        get(|axum::extract::Path(slug): axum::extract::Path<String>| async move {
            if slug != "home" {
                return json_or(StatusCode::NOT_FOUND, json!({ "ok": false, "msg": "Status Page Not Found" }));
            }
            json_or(StatusCode::OK, json!({ "heartbeatList": { "1": [{ "status": 1 }] }, "uptimeList": {} }))
        }),
    );
    let base = serve(app).await;
    let (w, _dir) = widgets().await;
    let s = w
        .read(
            "ops/kuma",
            &widget(
                "type: uptimekuma
slug: home
",
                &base,
            ),
        )
        .await;
    assert_eq!(values(&s), [("Up".into(), "1".into()), ("Down".into(), "0".into())], "{:?}", s.error);
    let s = w
        .read(
            "ops/kuma2",
            &widget(
                "type: uptimekuma
slug: lab
",
                &base,
            ),
        )
        .await;
    assert!(s.error.unwrap().contains("no status page \"lab\""));
}

#[tokio::test]
async fn home_assistant_entities() {
    let ok = |h: &HeaderMap| h.get("authorization").is_some_and(|v| v == "Bearer tok");
    let app = Router::new().route(
        "/api/states/{id}",
        get(move |h: HeaderMap, axum::extract::Path(id): axum::extract::Path<String>| async move {
            if !ok(&h) {
                return json_or(StatusCode::UNAUTHORIZED, json!({ "message": "Invalid authentication" }));
            }
            if id != "light.porch" {
                return json_or(StatusCode::NOT_FOUND, json!({ "message": "Entity not found." }));
            }
            json_or(StatusCode::OK, json!({ "state": "on", "attributes": { "friendly_name": "Porch" } }))
        }),
    );
    let base = serve(app).await;
    let (w, _dir) = widgets().await;
    let spec = widget(
        "type: homeassistant
key: tok
entities: [light.porch, sensor.gone]
",
        &base,
    );
    let s = w.read("home/ha", &spec).await;
    assert_eq!(values(&s), [("Porch".into(), "On".into()), ("gone".into(), "Not found".into())], "{:?}", s.error);
    let s = w
        .read(
            "home/ha2",
            &widget(
                "type: homeassistant
key: bad
entities: [light.porch]
",
                &base,
            ),
        )
        .await;
    assert!(s.error.unwrap().contains("Home Assistant refused the key"));
}

#[tokio::test]
async fn proxmox_with_an_api_token() {
    let app = Router::new().route(
        "/api2/json/cluster/resources",
        get(|h: HeaderMap| async move {
            if h.get("authorization").is_none_or(|v| v != "PVEAPIToken=root@pam!y=s3cret") {
                return json_or(StatusCode::UNAUTHORIZED, json!(null));
            }
            json_or(StatusCode::OK, json!({ "data": [{ "type": "lxc", "status": "running" }] }))
        }),
    );
    let base = serve(app).await;
    let (w, _dir) = widgets().await;
    let s = w
        .read(
            "lab/pve",
            &widget(
                "type: proxmox
key: root@pam!y=s3cret
",
                &base,
            ),
        )
        .await;
    assert_eq!(values(&s), [("LXC".into(), "1/1".into())], "{:?}", s.error);
    let s = w
        .read(
            "lab/pve2",
            &widget(
                "type: proxmox
key: just-a-secret
",
                &base,
            ),
        )
        .await;
    assert!(s.error.unwrap().contains("user@realm!tokenid=secret"));
    let s = w
        .read(
            "lab/pve3",
            &widget(
                "type: proxmox
key: root@pam!y=wrong
",
                &base,
            ),
        )
        .await;
    assert!(s.error.unwrap().contains("Proxmox refused the key"));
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

#[derive(Default)]
struct Hole {
    logins: u32,
    sid: String,
}

fn pihole6_app(state: Arc<std::sync::Mutex<Hole>>) -> Router {
    let s1 = state.clone();
    let s2 = state.clone();
    Router::new()
        .route(
            "/api/auth",
            axum::routing::post(move |axum::Json(b): axum::Json<Value>| async move {
                if b["password"] != "pw" {
                    return json_or(StatusCode::UNAUTHORIZED, json!({ "session": { "valid": false } }));
                }
                let mut h = s1.lock().unwrap();
                h.logins += 1;
                h.sid = format!("sid{}", h.logins);
                json_or(StatusCode::OK, json!({ "session": { "valid": true, "sid": h.sid } }))
            }),
        )
        .route(
            "/api/stats/summary",
            get(move |h: HeaderMap| async move {
                let want = s2.lock().unwrap().sid.clone();
                if h.get("x-ftl-sid").is_none_or(|v| v.to_str().unwrap_or("") != want) {
                    return json_or(StatusCode::UNAUTHORIZED, json!({}));
                }
                json_or(StatusCode::OK, json!({ "queries": { "total": 10, "blocked": 1, "percent_blocked": 10.0 } }))
            }),
        )
        .route("/api/dns/blocking", get(|| async { json_or(StatusCode::OK, json!({ "blocking": "enabled" })) }))
}

#[tokio::test]
async fn pihole_keeps_one_session_and_logs_in_again_when_it_ends() {
    let state = Arc::new(std::sync::Mutex::new(Hole::default()));
    let base = serve(pihole6_app(state.clone())).await;
    let (w, _dir) = widgets().await;
    let spec = widget("type: pihole\npassword: pw\n", &format!("{base}/admin"));
    let s = w.read("net/pihole", &spec).await;
    assert_eq!(s.error, None);
    assert_eq!(values(&s)[0], ("Queries".into(), "10".into()));
    w.read("net/pihole", &spec).await;
    assert_eq!(state.lock().unwrap().logins, 1, "the session is kept between reads");
    state.lock().unwrap().sid = "ended".into();
    let s = w.read("net/pihole", &spec).await;
    assert_eq!(s.error, None, "a new login when the session ended");
    assert_eq!(state.lock().unwrap().logins, 2);

    let s = w.read("net/pihole2", &widget("type: pihole\npassword: wrong\n", &base)).await;
    assert!(s.error.unwrap().contains("refused the password"));
    let s = w.read("net/pihole3", &widget("type: pihole\n", &base)).await;
    assert!(s.error.unwrap().contains("has a password"));
}

#[tokio::test]
async fn pihole5_and_adguard() {
    let app = Router::new()
        .route(
            "/admin/api.php",
            get(|q: axum::extract::Query<std::collections::HashMap<String, String>>| async move {
                if q.get("auth").map(String::as_str) != Some("tok") {
                    return json_or(StatusCode::OK, json!([]));
                }
                json_or(StatusCode::OK, json!({ "dns_queries_today": 5, "ads_blocked_today": 1, "ads_percentage_today": 20.0, "status": "enabled" }))
            }),
        )
        .route(
            "/control/stats",
            get(|h: HeaderMap| async move {
                // admin:pass
                if h.get("authorization").is_none_or(|v| v != "Basic YWRtaW46cGFzcw==") {
                    return json_or(StatusCode::UNAUTHORIZED, json!(null));
                }
                json_or(StatusCode::OK, json!({ "num_dns_queries": 4, "num_blocked_filtering": 1 }))
            }),
        )
        .route("/control/status", get(|| async { json_or(StatusCode::OK, json!({ "protection_enabled": true })) }));
    let base = serve(app).await;
    let (w, _dir) = widgets().await;
    let s = w.read("net/p5", &widget("type: pihole\npassword: tok\n", &base)).await;
    assert_eq!(values(&s).len(), 3, "{:?}", s.error);
    let s = w.read("net/p5b", &widget("type: pihole\npassword: bad\n", &base)).await;
    assert!(s.error.unwrap().contains("refused the API token"));
    let s = w.read("net/ag", &widget("type: adguard\nusername: admin\npassword: pass\n", &base)).await;
    assert_eq!(values(&s)[2], ("Blocked %".into(), "25%".into()), "{:?}", s.error);
    let s = w.read("net/ag2", &widget("type: adguard\nusername: admin\npassword: nope\n", &base)).await;
    assert!(s.error.unwrap().contains("AdGuard Home refused the password"));
}
