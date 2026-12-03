//! API tests through the whole router: guards, headers, setup, sign-in, sessions.

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::settings::Settings;
use crate::state::AppState;

const CODE: &str = "TEST-CODE";
const PASS: &str = "blue tram at dusk";

struct Harness {
    app: Router,
    state: AppState,
    pub _dir: tempfile::TempDir,
}

struct Res {
    status: StatusCode,
    headers: HeaderMap,
    text: String,
}

impl Res {
    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::Null)
    }
    /// The session token from Set-Cookie, if one was set.
    fn session(&self) -> Option<String> {
        self.headers.get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).find_map(|c| {
            let v = c.strip_prefix("yavka_session=")?.split(';').next()?;
            (!v.is_empty()).then(|| v.to_string())
        })
    }
}

async fn harness_with(cfg: impl FnOnce(&mut Settings)) -> Harness {
    let mut c = Settings::from_lookup(|_| None).unwrap();
    cfg(&mut c);
    let db = crate::db::open_memory().await;
    let dir = tempfile::tempdir().unwrap();
    let lab = std::sync::Arc::new(crate::lab::store::LabStore::open(dir.path().to_path_buf()));
    let docker = crate::docker::Discovery::new(None, lab.clone());
    let checks = crate::checks::Engine::new(db.clone(), lab.clone(), docker.clone()).unwrap();
    let roots = crate::host::read::Roots { proc: dir.path().join("no-proc"), sys: dir.path().join("no-sys") };
    let host = crate::host::Host::new(roots, dir.path().to_path_buf(), lab.clone());
    let widgets = crate::widgets::Widgets::new(lab.clone(), checks.clone()).unwrap();
    let state = AppState::new(db, c, lab, checks, host, docker, widgets, Some(CODE.into()));
    Harness { app: crate::app::router(state.clone()), state, _dir: dir }
}

async fn harness() -> Harness {
    harness_with(|_| {}).await
}

impl Harness {
    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        cookie: Option<&str>,
        extra: &[(&str, &str)],
    ) -> Res {
        let mut b = Request::builder().method(method).uri(path);
        if !extra.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
            b = b.header("host", "localhost:8470");
        }
        if let Some(c) = cookie {
            b = b.header("cookie", format!("yavka_session={c}"));
        }
        for (k, v) in extra {
            b = b.header(*k, *v);
        }
        let req = match body {
            Some(j) => b.header("content-type", "application/json").body(Body::from(j.to_string())).unwrap(),
            None => b.body(Body::empty()).unwrap(),
        };
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        Res { status, headers, text: String::from_utf8_lossy(&bytes).into_owned() }
    }

    async fn get(&self, path: &str, cookie: Option<&str>) -> Res {
        self.send(Method::GET, path, None, cookie, &[]).await
    }

    async fn post(&self, path: &str, body: Value, cookie: Option<&str>) -> Res {
        self.send(Method::POST, path, Some(body), cookie, &[]).await
    }

    /// Runs setup and returns the admin's session token.
    async fn setup(&self) -> String {
        let r =
            self.post("/api/setup", json!({ "setup_code": CODE, "username": "Asha", "password": PASS }), None).await;
        assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
        r.session().expect("setup signs the admin in")
    }

    async fn login(&self, user: &str, pass: &str) -> Res {
        self.post("/api/auth/login", json!({ "username": user, "password": pass }), None).await
    }

    async fn audit_events(&self) -> Vec<String> {
        sqlx::query_scalar("SELECT event FROM audit_log ORDER BY id").fetch_all(&self.state.db).await.unwrap()
    }
}

// ---------- basics ----------

#[tokio::test]
async fn health_reports_ok_and_version() {
    let h = harness().await;
    let r = h.get("/api/health", None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.headers["content-type"], "application/json");
    assert_eq!(r.json()["status"], "ok");
    assert_eq!(r.json()["version"], crate::app::VERSION);
}

#[tokio::test]
async fn unknown_api_path_is_json_404() {
    let r = harness().await.get("/api/nope", None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.json()["error"], "not_found");
}

#[tokio::test]
async fn security_headers_on_every_response() {
    let h = harness().await;
    for path in ["/api/health", "/api/nope", "/api/auth/me"] {
        let r = h.get(path, None).await;
        let hd = &r.headers;
        assert_eq!(hd["x-content-type-options"], "nosniff", "{path}");
        assert_eq!(hd["x-frame-options"], "DENY", "{path}");
        assert_eq!(hd["referrer-policy"], "no-referrer", "{path}");
        assert!(hd["content-security-policy"].to_str().unwrap().contains("frame-ancestors 'none'"), "{path}");
        assert!(hd.contains_key("permissions-policy"), "{path}");
        assert_eq!(hd["cache-control"], "no-store", "{path}: API answers are never cached");
    }
}

#[tokio::test]
async fn web_app_and_spa_fallback() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("index.html"), "<!doctype html><title>Yavka</title>").unwrap();
    std::fs::write(dir.path().join("app.js"), "console.log(1)").unwrap();
    let web = dir.path().to_path_buf();
    let h = harness_with(|c| c.web_dir = Some(web)).await;

    let r = h.get("/", None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.text.contains("<title>Yavka</title>"));
    let r = h.get("/services/proxmox", None).await;
    assert_eq!(r.status, StatusCode::OK, "client-side routes get index.html");
    assert!(r.text.contains("<title>Yavka</title>"));
    assert_eq!(h.get("/app.js", None).await.text, "console.log(1)");
    let r = h.get("/api/nope", None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "the API is never shadowed by the web app");
    assert!(!r.text.contains("<title>"));
}

#[tokio::test]
async fn path_traversal_does_not_escape_web_dir() {
    let root = tempfile::tempdir().unwrap();
    let web = root.path().join("web");
    std::fs::create_dir(&web).unwrap();
    std::fs::write(web.join("index.html"), "INDEX").unwrap();
    std::fs::write(root.path().join("secret.txt"), "SECRET").unwrap();
    let h = harness_with(|c| c.web_dir = Some(web)).await;
    for path in ["/../secret.txt", "/%2e%2e/secret.txt", "/..%2fsecret.txt"] {
        assert!(!h.get(path, None).await.text.contains("SECRET"), "{path} leaked a file outside the web dir");
    }
}

// ---------- guards ----------

#[tokio::test]
async fn foreign_host_names_are_refused() {
    let h = harness().await;
    for host in ["evil.example.com", "rebind.attacker.net:8470"] {
        let r = h.send(Method::GET, "/api/health", None, None, &[("host", host)]).await;
        assert_eq!(r.status, StatusCode::MISDIRECTED_REQUEST, "{host}");
        assert!(r.text.contains("YAVKA_ALLOWED_HOSTS"), "{}", r.text);
        assert_eq!(r.headers["x-content-type-options"], "nosniff", "the refusal is plain text, never HTML");
    }
    for host in ["192.168.1.20:8470", "homelab", "yavka.lan:8470"] {
        let r = h.send(Method::GET, "/api/health", None, None, &[("host", host)]).await;
        assert_eq!(r.status, StatusCode::OK, "{host}");
    }
    let h = harness_with(|c| c.allowed_hosts = vec!["yavka.example.com".into()]).await;
    let r = h.send(Method::GET, "/api/health", None, None, &[("host", "yavka.example.com")]).await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn cross_site_posts_are_refused() {
    let h = harness().await;
    h.setup().await;
    let body = json!({ "username": "asha", "password": PASS });
    let r = h
        .send(Method::POST, "/api/auth/login", Some(body.clone()), None, &[("origin", "https://evil.example.com")])
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert!(r.session().is_none());
    let r = h.send(Method::POST, "/api/auth/login", Some(body), None, &[("origin", "http://localhost:8470")]).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
}

// ---------- setup ----------

#[tokio::test]
async fn setup_needs_the_code_and_happens_once() {
    let h = harness().await;
    assert_eq!(h.get("/api/setup", None).await.json()["needs_setup"], true);

    let r =
        h.post("/api/setup", json!({ "setup_code": "WRONG-CODE", "username": "asha", "password": PASS }), None).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert!(r.json()["message"].as_str().unwrap().contains("docker logs"));

    let r =
        h.post("/api/setup", json!({ "setup_code": "test-code", "username": "asha", "password": "short" }), None).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "codes ignore case; the password is still checked");
    let r = h.post("/api/setup", json!({ "setup_code": CODE, "username": "a b", "password": PASS }), None).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    let r = h.post("/api/setup", json!({ "setup_code": CODE, "username": " Asha ", "password": PASS }), None).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text);
    assert_eq!(r.json()["username"], "asha");
    let cookie = r.headers["set-cookie"].to_str().unwrap().to_string();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict") && cookie.contains("Path=/"), "{cookie}");
    let token = r.session().unwrap();
    assert_eq!(h.get("/api/auth/me", Some(&token)).await.json()["username"], "asha");

    assert_eq!(h.get("/api/setup", None).await.json()["needs_setup"], false);
    assert!(h.state.setup_code().is_none(), "the code is gone once used");
    let r = h.post("/api/setup", json!({ "setup_code": CODE, "username": "eve", "password": PASS }), None).await;
    assert_eq!(r.status, StatusCode::CONFLICT);

    let events = h.audit_events().await;
    assert!(events.contains(&"setup_failed".to_string()) && events.contains(&"setup".to_string()), "{events:?}");
}

#[tokio::test]
async fn guessing_the_setup_code_is_rate_limited() {
    let h = harness().await;
    let mut last = StatusCode::OK;
    for i in 0..8 {
        let r = h
            .post(
                "/api/setup",
                json!({ "setup_code": format!("GUESS-{i:04}"), "username": "eve", "password": PASS }),
                None,
            )
            .await;
        last = r.status;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    let r = h.post("/api/setup", json!({ "setup_code": CODE, "username": "asha", "password": PASS }), None).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS, "even the right code waits out the lockout");
    assert!(r.headers.contains_key("retry-after"));
}

// ---------- sign-in and sessions ----------

#[tokio::test]
async fn sign_in_and_out() {
    let h = harness().await;
    h.setup().await;

    let wrong = h.login("asha", "not the password").await;
    let unknown = h.login("nobody", PASS).await;
    assert_eq!(wrong.status, StatusCode::BAD_REQUEST);
    assert_eq!(wrong.json()["message"], unknown.json()["message"], "never reveals which usernames exist");
    assert!(wrong.session().is_none());

    let r = h.login("ASHA ", PASS).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let token = r.session().unwrap();
    assert_eq!(h.get("/api/auth/me", Some(&token)).await.json()["username"], "asha");

    let r = h.post("/api/auth/logout", json!({}), Some(&token)).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(r.headers["set-cookie"].to_str().unwrap().contains("yavka_session=;"), "cookie is cleared");
    assert_eq!(h.get("/api/auth/me", Some(&token)).await.status, StatusCode::UNAUTHORIZED, "the old token is dead");

    let events = h.audit_events().await;
    assert!(events.contains(&"login_failed".to_string()) && events.contains(&"login".to_string()), "{events:?}");
}

#[tokio::test]
async fn private_endpoints_need_a_session() {
    let h = harness().await;
    h.setup().await;
    for cookie in [None, Some("garbage"), Some(""), Some(&*"x".repeat(500))] {
        let r = h.get("/api/auth/me", cookie).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{cookie:?}");
        assert_eq!(r.json()["error"], "unauthorized");
    }
    let r = h
        .post("/api/auth/password", json!({ "current_password": PASS, "new_password": "another long one" }), None)
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn brute_force_is_locked_out() {
    let h = harness().await;
    h.setup().await;
    let mut statuses = vec![];
    for _ in 0..7 {
        statuses.push(h.login("asha", "wrong password!").await.status);
    }
    assert!(statuses[..5].iter().all(|s| *s == StatusCode::BAD_REQUEST), "{statuses:?}");
    assert_eq!(*statuses.last().unwrap(), StatusCode::TOO_MANY_REQUESTS);
    let r = h.login("asha", PASS).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS, "locked out even with the right password");
    assert!(r.json()["message"].as_str().unwrap().starts_with("Too many attempts"));
    assert!(r.session().is_none());
}

#[tokio::test]
async fn idle_and_old_sessions_end() {
    let h = harness().await;
    let token = h.setup().await;
    let hash = crate::auth::session::hash_token(&token);
    let old = crate::db::now() - crate::auth::session::IDLE_SECS - 10;
    sqlx::query("UPDATE sessions SET last_seen_at = ? WHERE token_hash = ?")
        .bind(old)
        .bind(&hash)
        .execute(&h.state.db)
        .await
        .unwrap();
    assert_eq!(h.get("/api/auth/me", Some(&token)).await.status, StatusCode::UNAUTHORIZED);
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions").fetch_one(&h.state.db).await.unwrap();
    assert_eq!(left, 0, "an expired session is deleted");

    let token = h.login("asha", PASS).await.session().unwrap();
    let hash = crate::auth::session::hash_token(&token);
    let ancient = crate::db::now() - crate::auth::session::ABSOLUTE_SECS - 10;
    sqlx::query("UPDATE sessions SET created_at = ? WHERE token_hash = ?")
        .bind(ancient)
        .bind(&hash)
        .execute(&h.state.db)
        .await
        .unwrap();
    assert_eq!(h.get("/api/auth/me", Some(&token)).await.status, StatusCode::UNAUTHORIZED, "a month is the limit");
}

#[tokio::test]
async fn tokens_are_stored_hashed() {
    let h = harness().await;
    let token = h.setup().await;
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM sessions").fetch_one(&h.state.db).await.unwrap();
    assert_ne!(stored, token);
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users").fetch_one(&h.state.db).await.unwrap();
    assert!(hash.starts_with("$argon2id$") && !hash.contains(PASS));
}

#[tokio::test]
async fn changing_the_password_ends_other_sessions() {
    let h = harness().await;
    let phone = h.setup().await;
    let laptop = h.login("asha", PASS).await.session().unwrap();

    let r = h
        .post(
            "/api/auth/password",
            json!({ "current_password": "nope nope nope", "new_password": "green lamp in fog" }),
            Some(&laptop),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r =
        h.post("/api/auth/password", json!({ "current_password": PASS, "new_password": "short" }), Some(&laptop)).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    let r = h
        .post(
            "/api/auth/password",
            json!({ "current_password": PASS, "new_password": "green lamp in fog" }),
            Some(&laptop),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json()["other_sessions_ended"], 1);
    assert_eq!(h.get("/api/auth/me", Some(&laptop)).await.status, StatusCode::OK, "this session stays");
    assert_eq!(h.get("/api/auth/me", Some(&phone)).await.status, StatusCode::UNAUTHORIZED, "the others end");
    assert_eq!(h.login("asha", PASS).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(h.login("asha", "green lamp in fog").await.status, StatusCode::OK);
}

#[tokio::test]
async fn reset_password_from_the_command_line() {
    let h = harness().await;
    let err = crate::auth::reset_password(&h.state.db, None).await.unwrap_err().to_string();
    assert!(err.contains("not set up"), "{err}");

    let token = h.setup().await;
    let err = crate::auth::reset_password(&h.state.db, Some("nobody")).await.unwrap_err().to_string();
    assert!(err.contains("asha"), "lists the users: {err}");

    let (user, pw) = crate::auth::reset_password(&h.state.db, None).await.unwrap();
    assert_eq!(user, "asha");
    assert!(pw.len() >= 20 && pw.chars().filter(|c| *c == '-').count() == 3, "{pw}");
    assert_eq!(h.get("/api/auth/me", Some(&token)).await.status, StatusCode::UNAUTHORIZED, "old sessions end");
    assert_eq!(h.login("asha", PASS).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(h.login("asha", &pw).await.status, StatusCode::OK);
    assert!(h.audit_events().await.contains(&"password_reset".to_string()));
}

#[tokio::test]
async fn session_endpoint_answers_in_one_call() {
    let h = harness().await;
    let r = h.get("/api/session", None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["needs_setup"], true);
    assert_eq!(r.json()["user"], Value::Null);
    assert_eq!(r.json()["version"], crate::app::VERSION);

    let token = h.setup().await;
    let r = h.get("/api/session", Some(&token)).await;
    assert_eq!(r.json()["needs_setup"], false);
    assert_eq!(r.json()["user"]["username"], "asha");

    let r = h.get("/api/session", Some("expired-or-forged")).await;
    assert_eq!(r.status, StatusCode::OK, "a bad cookie is not an error here");
    assert_eq!(r.json()["user"], Value::Null);
    assert_eq!(r.json()["needs_setup"], false);
}

// ---------- health checks over the API ----------

#[tokio::test]
async fn health_endpoints_need_a_session() {
    let h = harness().await;
    h.setup().await;
    for path in ["/api/status", "/api/events", "/api/stream"] {
        assert_eq!(h.get(path, None).await.status, StatusCode::UNAUTHORIZED, "{path}");
    }
    let r = h.send(Method::POST, "/api/services/a/b/check", Some(json!({})), None, &[]).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn check_now_runs_a_real_check() {
    // A tiny service to check.
    let app = axum::Router::new().route("/", axum::routing::get(|| async { "hello" }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let h = harness().await;
    let token = h.setup().await;
    std::fs::write(
        h._dir.path().join("config.yml"),
        format!("groups:\n  - name: Lab\n    services:\n      - {{name: Echo, url: 'http://{addr}/'}}\n"),
    )
    .unwrap();
    assert!(h.state.lab.reload());
    h.state.checks.sync().await;

    let r = h.get("/api/status", Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["services"][0]["state"], "pending");

    let r = h.post("/api/services/lab/echo/check", json!({}), Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json()["state"], "up");
    assert_eq!(r.json()["code"], 200);
    assert_eq!(r.json()["history"].as_array().unwrap().len(), 48);

    for _ in 0..5 {
        assert_eq!(h.post("/api/services/lab/echo/check", json!({}), Some(&token)).await.status, StatusCode::OK);
    }
    let r = h.post("/api/services/lab/echo/check", json!({}), Some(&token)).await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS, "manual checks are limited");

    let r = h.post("/api/services/lab/nope/check", json!({}), Some(&token)).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = h.post("/api/services/lab/echo", json!({}), Some(&token)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    let r = h.get("/api/events?limit=5", Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.json()["events"].as_array().unwrap().is_empty(), "first up is not news");
}

#[tokio::test]
async fn the_live_stream_opens_with_hello() {
    use http_body_util::BodyExt;
    let h = harness().await;
    let token = h.setup().await;
    let req = Request::builder()
        .uri("/api/stream")
        .header("host", "localhost:8470")
        .header("cookie", format!("yavka_session={token}"))
        .body(Body::empty())
        .unwrap();
    let res = h.app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["content-type"], "text/event-stream");
    let mut body = res.into_body();
    let frame = tokio::time::timeout(std::time::Duration::from_secs(2), body.frame()).await.unwrap().unwrap().unwrap();
    let text = String::from_utf8_lossy(frame.data_ref().unwrap()).to_string();
    assert!(text.contains("event: hello") && text.contains("asha"), "{text}");
}

#[tokio::test]
async fn the_app_is_never_served_stale() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("index.html"), "<!doctype html><title>Yavka</title>").unwrap();
    std::fs::create_dir_all(dir.path().join("_app/immutable/entry")).unwrap();
    std::fs::write(dir.path().join("_app/immutable/entry/start.abc123.js"), "1").unwrap();
    std::fs::write(dir.path().join("theme.js"), "1").unwrap();
    let web = dir.path().to_path_buf();
    let h = harness_with(|c| c.web_dir = Some(web)).await;

    for path in ["/", "/login", "/theme.js"] {
        assert_eq!(h.get(path, None).await.headers["cache-control"], "no-cache", "{path} is checked again each time");
    }
    let r = h.get("/_app/immutable/entry/start.abc123.js", None).await;
    assert_eq!(r.headers["cache-control"], "public, max-age=31536000, immutable");
    let r = h.get("/_app/immutable/entry/gone.js", None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "a missing build file is not answered with index.html");
    assert_eq!(r.headers["cache-control"], "no-cache");
    assert_eq!(h.get("/api/health", None).await.headers["cache-control"], "no-store", "the API keeps no-store");
}

#[tokio::test]
async fn host_stats_need_a_session_and_explain_themselves() {
    let h = harness().await;
    let token = h.setup().await;
    assert_eq!(h.get("/api/host", None).await.status, StatusCode::UNAUTHORIZED);
    let r = h.get("/api/host", Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["available"], false, "the harness has no /proc");
    assert!(r.json()["reason"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(r.json()["show"], true);
}

#[tokio::test]
async fn docker_suggestions_and_labelled_tiles() {
    let h = harness().await;
    let token = h.setup().await;
    assert_eq!(h.get("/api/docker", None).await.status, StatusCode::UNAUTHORIZED);
    let r = h.get("/api/docker", Some(&token)).await;
    assert_eq!(r.json()["enabled"], false);
    let raw = serde_json::json!([
        { "Id": "aaaaaaaaaaaaaaaa", "Names": ["/sonarr"], "Image": "linuxserver/sonarr", "State": "running",
          "Status": "Up 1 hour", "Ports": [{ "PrivatePort": 8989, "PublicPort": 8989, "Type": "tcp" }] },
        { "Id": "bbbbbbbbbbbbbbbb", "Names": ["/grafana"], "Image": "grafana/grafana", "State": "running",
          "Status": "Up 1 hour", "Ports": [{ "PrivatePort": 3000, "PublicPort": 3001, "Type": "tcp" }],
          "Labels": { "yavka.enable": "true", "yavka.group": "Metrics" } }
    ]);
    let list: Vec<crate::docker::client::RawContainer> = serde_json::from_value(raw).unwrap();
    h.state.docker.apply(Ok(list.into_iter().map(crate::docker::labels::Container::from_raw).collect()));
    let r = h.get("/api/docker", Some(&token)).await.json();
    let names: Vec<&str> = r["suggestions"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["sonarr"], "the labelled container is a tile, not a suggestion");
    let d = h.get("/api/dashboard", Some(&token)).await.json();
    let metrics =
        d["groups"].as_array().unwrap().iter().find(|g| g["name"] == "Metrics").expect("a group from the label");
    let s = &metrics["services"][0];
    assert_eq!(
        (s["name"].as_str(), s["port"].as_u64(), s["container"].as_str()),
        (Some("grafana"), Some(3001), Some("grafana"))
    );
    assert_eq!(s["url"], "");
}

// ---------- config editor ----------

impl Harness {
    async fn put(&self, path: &str, body: Value, cookie: Option<&str>) -> Res {
        self.send(Method::PUT, path, Some(body), cookie, &[]).await
    }
    fn config_path(&self) -> std::path::PathBuf {
        self.state.lab.path()
    }
}

#[tokio::test]
async fn the_config_editor_saves_with_a_backup() {
    let h = harness().await;
    let token = h.setup().await;
    let first = "groups:\n  - name: Media\n    services:\n      - name: Jellyfin\n        url: http://jelly.lan:8096\n";
    std::fs::write(h.config_path(), first).unwrap();
    h.state.lab.reload_now();

    let o = h.get("/api/config", Some(&token)).await.json();
    assert_eq!(o["main"], "config.yml");
    assert_eq!(o["files"][0]["path"], "config.yml");

    let f = h.get("/api/config/file?path=config.yml", Some(&token)).await.json();
    assert_eq!(f["text"], first);
    let hash = f["hash"].as_str().unwrap().to_string();

    // Checking a change says what it would make, without saving it.
    let second = format!("{first}      - name: Sonarr\n        url: http://sonarr.lan:8989\n");
    let c = h.post("/api/config/check", json!({ "path": "config.yml", "text": second }), Some(&token)).await.json();
    assert_eq!(c["summary"]["services"], 2, "{c}");
    assert_eq!(std::fs::read_to_string(h.config_path()).unwrap(), first);

    let r =
        h.put("/api/config/file", json!({ "path": "config.yml", "text": second, "hash": hash }), Some(&token)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json()["saved"], true);
    assert_eq!(std::fs::read_to_string(h.config_path()).unwrap(), second);
    let d = h.get("/api/dashboard", Some(&token)).await.json();
    assert_eq!(d["groups"][0]["services"].as_array().unwrap().len(), 2, "the dashboard reloads at once");

    let b = h.get("/api/config/backups?path=config.yml", Some(&token)).await.json();
    let id = b["backups"][0]["id"].as_i64().unwrap();
    assert_eq!(b["backups"][0]["actor"], "asha");
    let one = h.get(&format!("/api/config/backups/{id}"), Some(&token)).await.json();
    assert_eq!(one["text"], first, "the backup holds the text before the save");
    assert!(h.audit_events().await.contains(&"config.save".to_string()));

    // Saving again with the old hash: someone changed it meanwhile.
    let r = h.put("/api/config/file", json!({ "path": "config.yml", "text": first, "hash": hash }), Some(&token)).await;
    assert_eq!(r.status, StatusCode::CONFLICT, "{}", r.text);
}

#[tokio::test]
async fn the_config_editor_refuses_broken_configs() {
    let h = harness().await;
    let token = h.setup().await;
    let f = h.get("/api/config/file?path=config.yml", Some(&token)).await.json();
    let starter = f["text"].as_str().unwrap().to_string();
    assert!(starter.contains("groups:"), "the starter config opens");
    let bad = "groups:
  - name: Media
    services:
      - name: Jellyfin
        url: not a url
";
    let r =
        h.put("/api/config/file", json!({ "path": "config.yml", "text": bad, "hash": f["hash"] }), Some(&token)).await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.text);
    assert_eq!(r.json()["saved"], false);
    assert!(!r.json()["errors"].as_array().unwrap().is_empty());
    assert_eq!(std::fs::read_to_string(h.config_path()).unwrap(), starter, "nothing was written");
}

#[tokio::test]
async fn the_config_editor_stays_inside_the_config() {
    let h = harness().await;
    let token = h.setup().await;
    std::fs::write(h._dir.path().join("secret.txt"), "no").unwrap();
    for p in ["../etc/passwd", "secret.txt", "/etc/passwd", "config.yml/../secret.txt", r"C:\Windows\win.ini"] {
        let q = format!("/api/config/file?path={}", p.replace('/', "%2F").replace('\\', "%5C"));
        assert_eq!(h.get(&q, Some(&token)).await.status, StatusCode::BAD_REQUEST, "{p}");
        let r = h.put("/api/config/file", json!({ "path": p, "text": "x", "hash": "" }), Some(&token)).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{p}");
    }
    assert_eq!(std::fs::read_to_string(h._dir.path().join("secret.txt")).unwrap(), "no");
    let big = "#".repeat(crate::lab::MAX_FILE_BYTES + 1);
    let r = h.post("/api/config/check", json!({ "path": "config.yml", "text": big }), Some(&token)).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn only_admins_use_the_config_editor() {
    let h = harness().await;
    let token = h.setup().await;
    assert_eq!(h.get("/api/config", None).await.status, StatusCode::UNAUTHORIZED);
    sqlx::query("UPDATE users SET is_admin = 0").execute(&h.state.db).await.unwrap();
    for p in ["/api/config", "/api/config/file?path=config.yml", "/api/config/backups"] {
        assert_eq!(h.get(p, Some(&token)).await.status, StatusCode::FORBIDDEN, "{p}");
    }
    let r = h.put("/api/config/file", json!({ "path": "config.yml", "text": "", "hash": "" }), Some(&token)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
}
