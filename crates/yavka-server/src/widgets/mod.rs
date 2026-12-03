//! Widgets: a few numbers from each app's own API, on its tile.
//!
//! The server reads each app on its own schedule and keeps only the
//! numbers the tile shows. Keys never leave the server, and the browser
//! never talks to the apps. New numbers go out on the live stream.

mod arr;
mod dns;
mod hass;
mod http;
mod jellyfin;
mod kuma;
mod portainer;
mod proxmox;
pub mod secret;
mod truenas;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::State;
use axum::response::Json;
use axum::routing::get;
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::Semaphore;

use crate::auth::session::CurrentUser;
use crate::checks::{Engine, Live};
use crate::lab::store::LabStore;
use crate::lab::widget::{Kind, WidgetSpec};
use crate::state::AppState;

pub use http::Ctx;

/// No widget waits longer than this for its app.
const TIMEOUT: Duration = Duration::from_secs(15);
/// Apps read at the same time.
const PARALLEL: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    Good,
    Warn,
    Bad,
}

/// One number on a tile, already in words: "1,204", "12.5%", "2 of 3".
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Field {
    pub label: String,
    pub value: String,
    pub tone: Option<Tone>,
}

impl Field {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Field { label: label.into(), value: value.into(), tone: None }
    }
    pub fn tone(mut self, t: Option<Tone>) -> Self {
        self.tone = t;
        self
    }
}

/// Fields shown on one tile.
pub const MAX_FIELDS: usize = 4;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WidgetState {
    pub id: String,
    pub kind: Kind,
    /// The numbers from the last time it worked (kept while it fails).
    pub fields: Vec<Field>,
    /// When the fields were read (unix seconds).
    pub read_at: Option<i64>,
    /// Why the last read failed, if it did.
    pub error: Option<String>,
    pub failed_at: Option<i64>,
}

impl WidgetState {
    /// What a person who is not an admin sees: not the details of a failure,
    /// which may name hosts, variables and settings.
    pub fn for_user(&self, admin: bool) -> WidgetState {
        let mut s = self.clone();
        if !admin && s.error.is_some() {
            s.error = Some(format!("Could not read {}. An admin can see why.", self.kind.title()));
        }
        s
    }
}

struct Entry {
    spec: WidgetSpec,
    next: Instant,
    running: bool,
}

pub struct Widgets {
    lab: Arc<LabStore>,
    verify: reqwest::Client,
    lenient: reqwest::Client,
    states: RwLock<HashMap<String, WidgetState>>,
    entries: Mutex<HashMap<String, Entry>>,
    revision: Mutex<Option<u64>>,
    /// Logins some apps hand out (Pi-hole's session id), kept between reads.
    sessions: Mutex<HashMap<String, String>>,
    sem: Arc<Semaphore>,
    live: Arc<Engine>,
}

impl Widgets {
    pub fn new(lab: Arc<LabStore>, live: Arc<Engine>) -> anyhow::Result<Arc<Self>> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let build = |verify: bool| {
            reqwest::Client::builder()
                .user_agent(concat!("Yavka/", env!("CARGO_PKG_VERSION"), " (dashboard widget)"))
                .redirect(reqwest::redirect::Policy::limited(3))
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(10))
                .tls_danger_accept_invalid_certs(!verify)
                .build()
        };
        Ok(Arc::new(Widgets {
            lab,
            verify: build(true)?,
            lenient: build(false)?,
            states: RwLock::default(),
            entries: Mutex::default(),
            revision: Mutex::default(),
            sessions: Mutex::default(),
            sem: Arc::new(Semaphore::new(PARALLEL)),
            live,
        }))
    }

    pub fn start(self: &Arc<Self>) {
        let me = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                me.sync();
                me.dispatch();
            }
        });
    }

    pub fn states(&self) -> Vec<WidgetState> {
        let mut v: Vec<_> = self.states.read().unwrap_or_else(|e| e.into_inner()).values().cloned().collect();
        v.sort_by(|a, b| a.id.cmp(&b.id));
        v
    }

    /// Follows the config: new widgets are read at once, changed ones again,
    /// removed ones forgotten.
    fn sync(&self) {
        let snap = self.lab.snapshot();
        {
            let mut rev = self.revision.lock().unwrap_or_else(|e| e.into_inner());
            if *rev == Some(snap.revision) {
                return;
            }
            *rev = Some(snap.revision);
        }
        let wanted: HashMap<String, WidgetSpec> = snap
            .dashboard
            .groups
            .iter()
            .flat_map(|g| &g.services)
            .filter_map(|s| s.widget_spec.clone().map(|w| (s.id.clone(), w)))
            .collect();
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        entries.retain(|id, _| wanted.contains_key(id));
        for (id, spec) in wanted {
            match entries.get_mut(&id) {
                Some(e) if e.spec == spec => {}
                Some(e) => {
                    e.spec = spec;
                    e.next = Instant::now();
                }
                None => {
                    entries.insert(id, Entry { spec, next: Instant::now(), running: false });
                }
            }
        }
        let keep: Vec<(String, Kind)> = entries.iter().map(|(id, e)| (id.clone(), e.spec.kind)).collect();
        drop(entries);
        let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
        // A widget whose app changed starts over.
        states.retain(|id, s| keep.iter().any(|(k, kind)| k == id && *kind == s.kind));
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).retain(|id, _| keep.iter().any(|(k, _)| k == id));
    }

    fn dispatch(self: &Arc<Self>) {
        let now = Instant::now();
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        for (id, e) in entries.iter_mut() {
            if e.running || e.next > now {
                continue;
            }
            e.running = true;
            let (me, id, spec) = (self.clone(), id.clone(), e.spec.clone());
            tokio::spawn(async move {
                let _permit = me.sem.clone().acquire_owned().await;
                me.read(&id, &spec).await;
                let mut entries = me.entries.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(e) = entries.get_mut(&id) {
                    e.running = false;
                    e.next = Instant::now() + e.spec.interval;
                }
            });
        }
    }

    /// Reads one widget now and keeps (and sends out) what it found.
    pub async fn read(&self, id: &str, spec: &WidgetSpec) -> WidgetState {
        let client = if spec.verify_tls { &self.verify } else { &self.lenient };
        let ctx = Ctx { client, spec, id, sessions: &self.sessions };
        let result = match tokio::time::timeout(TIMEOUT, read_kind(&ctx)).await {
            Ok(r) => r,
            Err(_) => Err(format!("{} did not answer within {} s.", spec.kind.title(), TIMEOUT.as_secs())),
        };
        let now = crate::db::now();
        let state = {
            let mut states = self.states.write().unwrap_or_else(|e| e.into_inner());
            let old = states.get(id).filter(|s| s.kind == spec.kind).cloned();
            let new = match result {
                Ok(mut fields) => {
                    fields.truncate(MAX_FIELDS);
                    match &old {
                        Some(o) if o.error.is_some() => {
                            tracing::info!(widget = id, app = spec.kind.title(), "widget reads again")
                        }
                        None => tracing::debug!(widget = id, app = spec.kind.title(), "widget read"),
                        _ => {}
                    }
                    WidgetState {
                        id: id.to_string(),
                        kind: spec.kind,
                        fields,
                        read_at: Some(now),
                        error: None,
                        failed_at: None,
                    }
                }
                Err(error) => {
                    // Once per new error, not on every failed read.
                    if old.as_ref().and_then(|o| o.error.as_ref()) != Some(&error) {
                        tracing::warn!(widget = id, app = spec.kind.title(), error = %error, "widget cannot be read");
                    }
                    WidgetState {
                        id: id.to_string(),
                        kind: spec.kind,
                        fields: old.as_ref().map(|o| o.fields.clone()).unwrap_or_default(),
                        read_at: old.as_ref().and_then(|o| o.read_at),
                        error: Some(error),
                        failed_at: Some(now),
                    }
                }
            };
            let changed = old.as_ref().is_none_or(|o| o.fields != new.fields || o.error != new.error);
            states.insert(id.to_string(), new.clone());
            changed.then_some(new)
        };
        match state {
            Some(s) => {
                self.live.send(Live::Widget(Box::new(s.clone())));
                s
            }
            None => self.states.read().unwrap_or_else(|e| e.into_inner()).get(id).cloned().expect("just stored"),
        }
    }
}

async fn read_kind(ctx: &Ctx<'_>) -> Result<Vec<Field>, String> {
    match ctx.spec.kind {
        Kind::Sonarr | Kind::Radarr => arr::read(ctx).await,
        Kind::Jellyfin => jellyfin::read(ctx).await,
        Kind::Pihole => dns::pihole(ctx).await,
        Kind::Adguard => dns::adguard(ctx).await,
        Kind::Portainer => portainer::read(ctx).await,
        Kind::Uptimekuma => kuma::read(ctx).await,
        Kind::Homeassistant => hass::read(ctx).await,
        Kind::Proxmox => proxmox::read(ctx).await,
        Kind::Truenas => truenas::read(ctx).await,
    }
}

// ---------- numbers in words ----------

/// 950, 9,950, 12.3k, 4.5M.
pub fn count(n: u64) -> String {
    match n {
        0..10_000 => {
            let s = n.to_string();
            let mut out = String::new();
            for (i, c) in s.chars().enumerate() {
                if i > 0 && (s.len() - i) % 3 == 0 {
                    out.push(',');
                }
                out.push(c);
            }
            out
        }
        10_000..1_000_000 => trim_zero(format!("{:.1}k", n as f64 / 1e3)),
        _ => trim_zero(format!("{:.1}M", n as f64 / 1e6)),
    }
}

fn trim_zero(s: String) -> String {
    s.replace(".0k", "k").replace(".0M", "M")
}

/// 0.4%, 12.5%, 100%.
pub fn pct(p: f64) -> String {
    let p = p.clamp(0.0, 100.0);
    let s = if p >= 99.95 || p == 0.0 { format!("{p:.0}") } else { format!("{p:.1}") };
    format!("{}%", s.strip_suffix(".0").unwrap_or(&s))
}

// ---------- API ----------

pub fn routes() -> Router<AppState> {
    Router::new().route("/widgets", get(list))
}

async fn list(State(st): State<AppState>, user: CurrentUser) -> Json<Value> {
    let list: Vec<WidgetState> = st.widgets.states().iter().map(|s| s.for_user(user.is_admin)).collect();
    Json(json!({ "widgets": list }))
}

#[cfg(test)]
mod apps;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_words() {
        assert_eq!(count(0), "0");
        assert_eq!(count(950), "950");
        assert_eq!(count(9950), "9,950");
        assert_eq!(count(12_345), "12.3k");
        assert_eq!(count(40_000), "40k");
        assert_eq!(count(4_500_000), "4.5M");
        assert_eq!(pct(12.345), "12.3%");
        assert_eq!(pct(0.0), "0%");
        assert_eq!(pct(100.0), "100%");
        assert_eq!(pct(25.0), "25%");
    }

    #[test]
    fn failures_are_vague_for_everyone_but_admins() {
        let s = WidgetState {
            id: "media/sonarr".into(),
            kind: Kind::Sonarr,
            fields: vec![],
            read_at: None,
            error: Some("The environment variable SONARR_KEY is not set.".into()),
            failed_at: Some(1),
        };
        assert!(s.for_user(true).error.unwrap().contains("SONARR_KEY"));
        let user = s.for_user(false).error.unwrap();
        assert!(!user.contains("SONARR_KEY") && user.contains("Sonarr"), "{user}");
    }
}
