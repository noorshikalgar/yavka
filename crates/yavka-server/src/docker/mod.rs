//! Docker discovery: containers with `yavka.*` labels become tiles,
//! containers without labels become suggestions, and container checks ask
//! Docker whether a container is running and healthy.
//!
//! Off unless `YAVKA_DOCKER` is set. Yavka only reads the container list, so
//! a socket proxy that allows nothing but `CONTAINERS=1` is enough.

pub mod client;
pub mod labels;

use std::sync::{Arc, RwLock};
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::response::Json;
use axum::routing::get;
use serde_json::{Value, json};

use crate::auth::session::CurrentUser;
use crate::checks::probe::Outcome;
use crate::lab::store::LabStore;
use crate::state::AppState;
use client::Endpoint;
use labels::{Container, DockerPart, Labelled};

/// How often the container list is read.
pub const EVERY: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Default)]
struct View {
    containers: Vec<Container>,
    /// Why the last read failed, if it did.
    error: Option<String>,
    /// When the last read succeeded.
    read_at: Option<i64>,
}

pub struct Discovery {
    endpoint: Option<Endpoint>,
    lab: Arc<LabStore>,
    view: RwLock<View>,
    /// Docker names a container's host after its short id, so this is
    /// Yavka's own container (never suggested).
    self_id: Option<String>,
}

impl Discovery {
    pub fn new(endpoint: Option<Endpoint>, lab: Arc<LabStore>) -> Arc<Self> {
        let self_id =
            std::env::var("HOSTNAME").ok().filter(|h| h.len() >= 12 && h.chars().all(|c| c.is_ascii_hexdigit()));
        Arc::new(Self { endpoint, lab, view: RwLock::default(), self_id })
    }

    pub fn enabled(&self) -> bool {
        self.endpoint.is_some()
    }

    /// Reads the containers now and then every 10 s.
    pub fn start(self: &Arc<Self>) {
        let Some(ep) = &self.endpoint else { return };
        tracing::info!("Docker discovery is on: reading containers from {}", ep.describe());
        let me = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(EVERY);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                me.poll().await;
            }
        });
    }

    pub async fn poll(&self) {
        let Some(ep) = &self.endpoint else { return };
        let result = client::containers(ep).await;
        self.apply(result.map(|raw| raw.into_iter().map(Container::from_raw).collect()));
    }

    /// Takes in a read of the container list (or why it failed), and hands
    /// the labelled containers to the config store.
    pub fn apply(&self, result: Result<Vec<Container>, String>) {
        let (part, was) = {
            let mut v = self.view.write().unwrap_or_else(|e| e.into_inner());
            let was = v.error.clone();
            match result {
                Ok(containers) => {
                    v.containers = containers;
                    v.error = None;
                    v.read_at = Some(crate::db::now());
                }
                // Keep the last list: tiles stay, and their checks say why.
                Err(e) => v.error = Some(e),
            }
            let labelled: Vec<Labelled> =
                v.containers.iter().filter(|c| c.enabled() == Some(true)).map(Labelled::from).collect();
            (DockerPart { labelled, problem: v.error.clone() }, was)
        };
        match (&was, &part.problem) {
            (_, Some(e)) if was.as_ref() != Some(e) => tracing::warn!("Docker: {e}"),
            (Some(_), None) => tracing::info!("Docker answers again"),
            _ => {}
        }
        self.lab.set_docker(part);
    }

    /// The health of a container, for `type: container` checks.
    pub fn outcome(&self, name: &str) -> Outcome {
        let fail = |e: String| Outcome { ok: false, latency_ms: None, code: None, error: Some(e) };
        if self.endpoint.is_none() {
            return fail("Docker discovery is off; set YAVKA_DOCKER to use container checks.".into());
        }
        let v = self.view.read().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = &v.error {
            return fail(format!("Cannot ask Docker: {e}"));
        }
        if v.read_at.is_none() {
            return fail("Docker has not been asked yet.".into());
        }
        let Some(c) = v.containers.iter().find(|c| c.name == name) else {
            return fail(format!("There is no container called {name}."));
        };
        match (c.state.as_str(), c.health.as_deref()) {
            ("running", Some("unhealthy")) => fail("Docker says it is unhealthy.".into()),
            ("running", _) => Outcome { ok: true, latency_ms: None, code: None, error: None },
            ("restarting", _) => fail(format!("It keeps restarting ({}).", c.status)),
            ("paused", _) => fail("The container is paused.".into()),
            _ if c.status.is_empty() => fail(format!("The container is {}.", c.state)),
            _ => fail(format!("The container is not running: {}.", c.status)),
        }
    }

    /// What `/api/docker` tells an admin.
    fn report(&self, admin: bool) -> Value {
        let v = self.view.read().unwrap_or_else(|e| e.into_inner());
        if !admin {
            return json!({ "enabled": self.enabled(), "connected": v.error.is_none() && v.read_at.is_some() });
        }
        let snap = self.lab.snapshot();
        let suggest = snap.dashboard.docker.suggest;
        let suggestions =
            if suggest { labels::suggestions(&v.containers, &snap.dashboard, self.self_id.as_deref()) } else { vec![] };
        json!({
            "enabled": self.enabled(),
            "endpoint": self.endpoint.as_ref().map(Endpoint::describe),
            "connected": v.error.is_none() && v.read_at.is_some(),
            "error": v.error,
            "read_at": v.read_at,
            "containers": v.containers.len(),
            "labelled": v.containers.iter().filter(|c| c.enabled() == Some(true)).count(),
            "host": snap.dashboard.docker.host,
            "group": snap.dashboard.docker.group,
            "suggest": suggest,
            "suggestions": suggestions,
        })
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/docker", get(docker))
}

/// `GET /api/docker`: whether discovery is on, and (for admins) the
/// containers that have no tile yet.
async fn docker(State(st): State<AppState>, user: CurrentUser) -> Json<Value> {
    Json(st.docker.report(user.is_admin))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn container(name: &str, state: &str, status: &str) -> Container {
        Container::from_raw(
            serde_json::from_value(json!({ "Id": format!("{name:0<12}"), "Names": [format!("/{name}")],
                "State": state, "Status": status, "Labels": { "yavka.enable": "true" } }))
            .unwrap(),
        )
    }

    fn discovery() -> (tempfile::TempDir, Arc<LabStore>, Arc<Discovery>) {
        let dir = tempfile::tempdir().unwrap();
        let lab = Arc::new(LabStore::open(dir.path().to_path_buf()));
        let d = Discovery::new(Some(Endpoint::Tcp("127.0.0.1:9".into())), lab.clone());
        (dir, lab, d)
    }

    #[test]
    fn container_health() {
        let (_dir, _lab, d) = discovery();
        assert!(d.outcome("web").error.unwrap().contains("not been asked"));
        d.apply(Ok(vec![
            container("web", "running", "Up 3 hours"),
            container("db", "running", "Up 3 hours (healthy)"),
            container("sick", "running", "Up 3 hours (unhealthy)"),
            container("gone", "exited", "Exited (1) 5 minutes ago"),
            container("loop", "restarting", "Restarting (1) 2 seconds ago"),
        ]));
        assert!(d.outcome("web").ok);
        assert!(d.outcome("db").ok);
        assert_eq!(d.outcome("sick").error.as_deref(), Some("Docker says it is unhealthy."));
        assert_eq!(d.outcome("gone").error.as_deref(), Some("The container is not running: Exited (1) 5 minutes ago."));
        assert!(d.outcome("loop").error.unwrap().starts_with("It keeps restarting"));
        assert_eq!(d.outcome("nope").error.as_deref(), Some("There is no container called nope."));
        d.apply(Err("Cannot connect to Docker at 127.0.0.1:9.".into()));
        assert!(d.outcome("web").error.unwrap().starts_with("Cannot ask Docker"));
        let off = Discovery::new(None, d.lab.clone());
        assert!(off.outcome("web").error.unwrap().contains("YAVKA_DOCKER"));
    }

    #[test]
    fn labelled_containers_reach_the_dashboard() {
        let (_dir, lab, d) = discovery();
        let before = lab.snapshot().revision;
        d.apply(Ok(vec![container("web", "running", "Up")]));
        let snap = lab.snapshot();
        assert_eq!(snap.revision, before + 1);
        let names: Vec<&str> =
            snap.dashboard.groups.iter().flat_map(|g| g.services.iter().map(|s| s.name.as_str())).collect();
        assert!(names.contains(&"web"), "{names:?}");
        assert_eq!(snap.news.as_ref().map(|n| n.0.as_str()), Some("Docker: found 1 labelled container"));

        // A state change alone is not a config change.
        d.apply(Ok(vec![container("web", "exited", "Exited (0) 1 second ago")]));
        assert_eq!(lab.snapshot().revision, before + 1);

        // Docker going away keeps the tile and says why.
        d.apply(Err("Cannot connect.".into()));
        let snap = lab.snapshot();
        assert_eq!(snap.revision, before + 2);
        assert!(snap.warnings.iter().any(|w| w.file.as_deref() == Some("Docker")));
        assert_eq!(snap.dashboard.service_count(), lab.snapshot().dashboard.service_count());
        assert_eq!(snap.news.as_ref().map(|n| n.0.as_str()), Some("Cannot reach Docker"));

        d.apply(Ok(vec![]));
        let snap = lab.snapshot();
        assert!(snap.warnings.iter().all(|w| w.file.as_deref() != Some("Docker")));
        assert_eq!(snap.news.as_ref().map(|n| n.0.as_str()), Some("Docker answers again; 1 labelled container gone"));
    }
}
