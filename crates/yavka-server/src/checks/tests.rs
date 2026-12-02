use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::http::StatusCode;
use axum::routing::get;

use super::probe::{Clients, Outcome, run};
use super::*;
use crate::lab::check::{CheckSpec, Probe, default_expect};

fn ok(ms: u32) -> Outcome {
    Outcome { ok: true, latency_ms: Some(ms), code: Some(200), error: None }
}
/// Clients with Docker discovery off (the store's folder is leaked: tests only).
fn clients() -> Clients {
    let dir = tempfile::tempdir().unwrap().keep();
    let lab = Arc::new(crate::lab::store::LabStore::open(dir));
    Clients::new(crate::docker::Discovery::new(None, lab)).unwrap()
}

fn bad() -> Outcome {
    Outcome { ok: false, latency_ms: None, code: None, error: Some("Connection refused".into()) }
}

// ---------- rules ----------

#[test]
fn down_needs_two_failures_in_a_row() {
    assert_eq!(next_state(State::Up, &bad(), 1, None), State::Up, "one glitch is not news");
    assert_eq!(next_state(State::Up, &bad(), 2, None), State::Down);
    assert_eq!(next_state(State::Pending, &bad(), 1, None), State::Pending);
    assert_eq!(next_state(State::Pending, &bad(), 2, None), State::Down);
    assert_eq!(next_state(State::Down, &ok(30), 0, Some(30)), State::Up, "one good answer is enough");
}

#[test]
fn slow_is_relative_to_the_usual() {
    assert_eq!(next_state(State::Up, &ok(812), 0, Some(41)), State::Slow);
    assert_eq!(next_state(State::Up, &ok(120), 0, Some(41)), State::Up, "3x but under 500 ms is fine");
    assert_eq!(next_state(State::Up, &ok(900), 0, Some(400)), State::Up, "under 3x the usual is fine");
    assert_eq!(next_state(State::Up, &ok(1500), 0, None), State::Up, "no usual yet: only over 2 s");
    assert_eq!(next_state(State::Up, &ok(2500), 0, None), State::Slow);
}

#[test]
fn a_cold_start_after_being_down_is_not_slow() {
    assert_eq!(next_state(State::Down, &ok(900), 0, Some(41)), State::Up, "first answer back");
    assert_eq!(next_state(State::Up, &ok(900), 0, Some(41)), State::Slow, "still slow next time: now it counts");
}

// ---------- probes against a real local server ----------

async fn test_server() -> (String, tokio::task::JoinHandle<()>) {
    let app = Router::new()
        .route("/ok", get(|| async { "all good: ok" }))
        .route("/missing", get(|| async { (StatusCode::NOT_FOUND, "nope") }))
        .route("/auth", get(|| async { (StatusCode::UNAUTHORIZED, "sign in") }))
        .route("/broken", get(|| async { (StatusCode::BAD_GATEWAY, "bad gateway") }))
        .route(
            "/slow",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(3)).await;
                "late"
            }),
        )
        .route("/redirect", get(|| async { axum::response::Redirect::temporary("/ok") }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let h = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{addr}"), h)
}

fn http(url: String) -> CheckSpec {
    CheckSpec {
        probe: Probe::Http { url, expect: default_expect(), keyword: None, verify_tls: false },
        interval: Duration::from_secs(30),
        timeout: Duration::from_secs(2),
    }
}

#[tokio::test]
async fn http_probes() {
    let (base, _h) = test_server().await;
    let c = clients();

    let o = run(&http(format!("{base}/ok")), &c).await;
    assert!(o.ok && o.code == Some(200) && o.latency_ms.is_some(), "{o:?}");

    let o = run(&http(format!("{base}/auth")), &c).await;
    assert!(o.ok, "401 means it answered, so it is up: {o:?}");

    let o = run(&http(format!("{base}/broken")), &c).await;
    assert!(!o.ok);
    assert_eq!(o.error.as_deref(), Some("HTTP 502 Bad Gateway."));

    let o = run(&http(format!("{base}/missing")), &c).await;
    assert_eq!(o.error.as_deref(), Some("HTTP 404 Not Found."));

    let o = run(&http(format!("{base}/redirect")), &c).await;
    assert!(o.ok && o.code == Some(200), "redirects are followed: {o:?}");

    let o = run(&http(format!("{base}/slow")), &c).await;
    assert!(!o.ok);
    assert_eq!(o.error.as_deref(), Some("No answer within 2 s."));

    let mut spec = http(format!("{base}/ok"));
    spec.probe = Probe::Http {
        url: format!("{base}/ok"),
        expect: default_expect(),
        keyword: Some("all good".into()),
        verify_tls: false,
    };
    assert!(run(&spec, &c).await.ok);
    spec.probe = Probe::Http {
        url: format!("{base}/ok"),
        expect: default_expect(),
        keyword: Some("missing words".into()),
        verify_tls: false,
    };
    let o = run(&spec, &c).await;
    assert_eq!(o.error.as_deref(), Some("The answer does not contain \"missing words\"."));

    spec.probe =
        Probe::Http { url: format!("{base}/missing"), expect: vec![(404, 404)], keyword: None, verify_tls: false };
    assert!(run(&spec, &c).await.ok, "expect decides what is up");
}

/// Linux refuses a closed local port at once; Windows retries for about 2 s,
/// so there the 2 s timeout can come first.
fn refused_or_windows_timeout(o: &Outcome) -> bool {
    let e = o.error.as_deref().unwrap_or("");
    e.contains("refused") || (cfg!(windows) && e.starts_with("No answer within"))
}

#[tokio::test]
async fn connection_problems_are_in_plain_words() {
    let c = clients();
    // A port nothing listens on.
    let port = { tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port() };
    let o = run(&http(format!("http://127.0.0.1:{port}/")), &c).await;
    assert!(!o.ok);
    assert!(refused_or_windows_timeout(&o), "{o:?}");

    let o = run(&http("http://no-such-host.invalid/".into()), &c).await;
    assert!(!o.ok);
    assert!(o.error.as_deref().unwrap().contains("no-such-host.invalid"), "{o:?}");
}

#[tokio::test]
async fn tcp_probes() {
    let c = clients();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let spec = |port| CheckSpec {
        probe: Probe::Tcp { host: "127.0.0.1".into(), port },
        interval: Duration::from_secs(30),
        timeout: Duration::from_secs(2),
    };
    let o = run(&spec(port), &c).await;
    assert!(o.ok && o.latency_ms.is_some(), "{o:?}");
    drop(listener);
    let o = run(&spec(port), &c).await;
    assert!(!o.ok && refused_or_windows_timeout(&o), "{o:?}");
}

// ---------- the engine ----------

async fn engine_with(yaml: &str) -> (Arc<Engine>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config.yml"), yaml).unwrap();
    let lab = Arc::new(crate::lab::store::LabStore::open(dir.path().to_path_buf()));
    let db = crate::db::open_memory().await;
    let docker = crate::docker::Discovery::new(None, lab.clone());
    let e = Engine::new(db, lab, docker).unwrap();
    e.sync().await;
    (e, dir)
}

const LAB: &str = "groups:\n  - name: Media\n    services:\n      - {name: Jellyfin, url: 'http://media.lan:8096'}\n      - {name: Notes, url: 'http://notes.lan', check: false}\n";

#[tokio::test]
async fn services_start_pending_and_unchecked_ones_are_left_out() {
    let (e, _d) = engine_with(LAB).await;
    let all = e.statuses();
    assert_eq!(all.len(), 1, "check: false is not checked");
    assert_eq!(all[0].id, "media/jellyfin");
    assert_eq!(all[0].state, State::Pending);
    assert_eq!(all[0].target, "media.lan:8096");
    assert_eq!(all[0].interval_s, 30);
}

#[tokio::test]
async fn results_change_state_and_make_events() {
    let (e, _d) = engine_with(LAB).await;
    let mut rx = e.subscribe();
    let id = "media/jellyfin";

    e.record(id, &ok(40)).await.unwrap();
    assert_eq!(e.status(id).unwrap().state, State::Up);
    assert!(e.events(10).await.unwrap().is_empty(), "first up is not news");
    assert!(matches!(rx.try_recv(), Ok(Live::Status(_))), "every result is sent live");

    e.record(id, &bad()).await.unwrap();
    let s = e.status(id).unwrap();
    assert_eq!((s.state, s.failures), (State::Up, 1));
    assert_eq!(s.error.as_deref(), Some("Connection refused"));

    e.record(id, &bad()).await.unwrap();
    let s = e.status(id).unwrap();
    assert_eq!(s.state, State::Down);
    assert!(s.since.is_some());
    let ev = e.events(10).await.unwrap();
    assert_eq!(ev[0].kind, "down");
    assert_eq!(ev[0].title, "Jellyfin stopped answering");
    assert_eq!(ev[0].detail.as_deref(), Some("Connection refused"));

    e.record(id, &bad()).await.unwrap();
    assert_eq!(e.events(10).await.unwrap().len(), 1, "still down is not news");

    e.record(id, &ok(38)).await.unwrap();
    let ev = e.events(10).await.unwrap();
    assert_eq!(ev[0].kind, "up");
    assert_eq!(ev[0].title, "Jellyfin is back");
    let s = e.status(id).unwrap();
    assert_eq!(s.state, State::Up);
    assert_eq!(s.failures, 0);
    assert!(s.error.is_none());
}

#[tokio::test]
async fn history_uptime_and_the_usual_answer_time() {
    let (e, _d) = engine_with(LAB).await;
    let id = "media/jellyfin";
    for i in 0..12 {
        e.record(id, &ok(40 + i)).await.unwrap();
    }
    e.record(id, &bad()).await.unwrap();
    let s = e.status(id).unwrap();
    assert_eq!(s.history.len(), BUCKETS as usize);
    let last = s.history.last().unwrap();
    assert_eq!((last.ok, last.fail), (12, 1));
    assert!(last.ms.is_some_and(|m| (40..=52).contains(&m)));
    assert_eq!(s.baseline_ms, Some(46), "the median of the good answers");
    let up = s.uptime_24h.unwrap();
    assert!((up - 100.0 * 12.0 / 13.0).abs() < 0.01, "{up}");
    assert!(s.last_ok_at.is_some());

    // Now a slow answer against that usual is news.
    e.record(id, &ok(900)).await.unwrap();
    assert_eq!(e.status(id).unwrap().state, State::Slow);
    let ev = e.events(5).await.unwrap();
    assert_eq!(ev[0].kind, "slow");
    assert!(ev[0].detail.as_deref().unwrap().contains("usually 46 ms"), "{:?}", ev[0].detail);
}

#[tokio::test]
async fn config_changes_are_followed() {
    let (e, dir) = engine_with(LAB).await;
    let mut rx = e.subscribe();
    std::fs::write(
        dir.path().join("config.yml"),
        "groups:\n  - name: Media\n    services:\n      - {name: Plex, url: 'http://plex.lan', check: {type: tcp, url: 'plex.lan:32400', interval: 1m}}\n",
    )
    .unwrap();
    assert!(e.lab.reload());
    e.sync().await;
    let all = e.statuses();
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].id.as_str(), all[0].target.as_str(), all[0].interval_s), ("media/plex", "plex.lan:32400", 60));
    assert!(matches!(rx.try_recv(), Ok(Live::Dashboard(_))), "browsers are told to fetch the dashboard again");
}

#[tokio::test]
async fn a_restart_does_not_repeat_a_down_event() {
    let (e, _d) = engine_with(LAB).await;
    let id = "media/jellyfin";
    e.record(id, &bad()).await.unwrap();
    e.record(id, &bad()).await.unwrap();
    assert_eq!(e.events(10).await.unwrap().len(), 1);
    // A new engine on the same database: the service is still down.
    let e2 = Engine::new(e.db.clone(), e.lab.clone(), crate::docker::Discovery::new(None, e.lab.clone())).unwrap();
    e2.seed_settled().await;
    e2.sync().await;
    e2.record(id, &bad()).await.unwrap();
    e2.record(id, &bad()).await.unwrap();
    assert_eq!(e2.events(10).await.unwrap().len(), 1, "no second 'stopped answering'");
}

#[tokio::test]
async fn old_checks_are_pruned() {
    let (e, _d) = engine_with(LAB).await;
    let old = crate::db::now() - KEEP_CHECKS_SECS - 10;
    sqlx::query("INSERT INTO checks (service_id, at, ok) VALUES ('media/jellyfin', ?, 1)")
        .bind(old)
        .execute(&e.db)
        .await
        .unwrap();
    e.record("media/jellyfin", &ok(10)).await.unwrap();
    e.prune().await;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM checks").fetch_one(&e.db).await.unwrap();
    assert_eq!(n, 1);
}
