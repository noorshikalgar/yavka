//! Health checks: run on the server on a schedule, kept for 7 days, and sent
//! to browsers as they happen.
//!
//! Rules:
//! - **down** after 2 failed checks in a row, so one glitch does not flap;
//! - **slow** when an answer takes over 3 times the usual (24-hour median)
//!   and over 500 ms, or over 2 s while there is no usual yet;
//! - **up** otherwise; **pending** before the first result.

pub mod api;
pub mod probe;

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use sqlx::SqlitePool;
use tokio::sync::{Semaphore, broadcast};

use crate::db::now;
use crate::lab::check::CheckSpec;
use crate::lab::store::{Cause, LabStore};
use probe::{Clients, Outcome};

pub const FAILS_FOR_DOWN: u32 = 2;
pub const KEEP_CHECKS_SECS: i64 = 7 * 24 * 3600;
pub const KEEP_EVENTS_SECS: i64 = 30 * 24 * 3600;
/// 48 buckets of 30 minutes: the 24-hour sparkline.
pub const BUCKET_SECS: i64 = 1800;
pub const BUCKETS: i64 = 48;
const PARALLEL: usize = 16;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Pending,
    Up,
    Slow,
    Down,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Bucket {
    /// Start of the 30 minutes (seconds since 1970).
    pub t: i64,
    /// Average answer time of the good checks, if any.
    pub ms: Option<u32>,
    pub ok: u32,
    pub fail: u32,
}

/// Everything the dashboard shows about one service's health.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub id: String,
    pub state: State,
    /// Since when the service has been in this state.
    pub since: Option<i64>,
    pub checked_at: Option<i64>,
    pub latency_ms: Option<u32>,
    pub code: Option<u16>,
    /// What went wrong in the last check, if it failed.
    pub error: Option<String>,
    /// Failed checks in a row.
    pub failures: u32,
    /// The usual answer time: the median of the last 24 hours.
    pub baseline_ms: Option<u32>,
    pub uptime_24h: Option<f64>,
    pub uptime_7d: Option<f64>,
    /// The last good check.
    pub last_ok_at: Option<i64>,
    /// What is checked, e.g. `media.lan:8096`.
    pub target: String,
    pub interval_s: u64,
    pub history: Vec<Bucket>,
}

/// One line in the activity list.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Event {
    pub id: i64,
    pub at: i64,
    pub service_id: Option<String>,
    pub kind: String,
    pub title: String,
    pub detail: Option<String>,
}

/// What browsers are told about as it happens.
#[derive(Debug, Clone)]
pub enum Live {
    Status(Box<Status>),
    Event(Event),
    /// The config changed: fetch the dashboard again.
    Dashboard(u64),
    /// A new sample of the host's CPU, memory, disks and network.
    Host(Box<crate::host::Stats>),
    /// New numbers (or a failure) from an app's widget.
    Widget(Box<crate::widgets::WidgetState>),
}

struct Entry {
    name: String,
    spec: CheckSpec,
    next_due: Instant,
    running: bool,
}

pub struct Engine {
    db: SqlitePool,
    lab: Arc<LabStore>,
    clients: Clients,
    statuses: RwLock<HashMap<String, Status>>,
    entries: RwLock<HashMap<String, Entry>>,
    /// The last settled state per service (up/slow/down), to know what is news.
    settled: RwLock<HashMap<String, State>>,
    uptime7: RwLock<HashMap<String, (f64, Instant)>>,
    revision: RwLock<u64>,
    sem: Arc<Semaphore>,
    tx: broadcast::Sender<Live>,
}

impl Engine {
    pub fn new(db: SqlitePool, lab: Arc<LabStore>, docker: Arc<crate::docker::Discovery>) -> anyhow::Result<Arc<Self>> {
        let (tx, _) = broadcast::channel(512);
        Ok(Arc::new(Self {
            db,
            lab,
            clients: Clients::new(docker)?,
            statuses: RwLock::default(),
            entries: RwLock::default(),
            settled: RwLock::default(),
            uptime7: RwLock::default(),
            revision: RwLock::new(u64::MAX),
            sem: Arc::new(Semaphore::new(PARALLEL)),
            tx,
        }))
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Live> {
        self.tx.subscribe()
    }

    pub fn send(&self, live: Live) {
        let _ = self.tx.send(live);
    }

    pub fn statuses(&self) -> Vec<Status> {
        let mut v: Vec<Status> = self.statuses.read().unwrap_or_else(|e| e.into_inner()).values().cloned().collect();
        v.sort_by(|a, b| a.id.cmp(&b.id));
        v
    }

    pub fn status(&self, id: &str) -> Option<Status> {
        self.statuses.read().unwrap_or_else(|e| e.into_inner()).get(id).cloned()
    }

    /// Starts the scheduler and the clean-up job.
    pub fn start(self: &Arc<Self>) {
        let me = self.clone();
        tokio::spawn(async move {
            me.seed_settled().await;
            let mut tick = tokio::time::interval(Duration::from_millis(500));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                me.sync().await;
                me.dispatch();
            }
        });
        let me = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(3600));
            loop {
                tick.tick().await;
                me.prune().await;
            }
        });
    }

    /// Remembers each service's last known state from its last event, so a
    /// restart does not report a service going down again.
    async fn seed_settled(&self) {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT service_id, kind FROM events e
              WHERE service_id IS NOT NULL AND kind IN ('down', 'up')
                AND id = (SELECT MAX(id) FROM events WHERE service_id = e.service_id AND kind IN ('down', 'up'))",
        )
        .fetch_all(&self.db)
        .await
        .unwrap_or_default();
        let mut s = self.settled.write().unwrap_or_else(|e| e.into_inner());
        for (id, kind) in rows {
            s.insert(id, if kind == "down" { State::Down } else { State::Up });
        }
    }

    /// Follows the config: new services are checked soon, removed ones are
    /// forgotten, changed checks take effect at once.
    pub async fn sync(&self) {
        let snap = self.lab.snapshot();
        let first = {
            let mut rev = self.revision.write().unwrap_or_else(|e| e.into_inner());
            if *rev == snap.revision {
                return;
            }
            let first = *rev == u64::MAX;
            *rev = snap.revision;
            first
        };
        if !first && snap.cause == Cause::Docker {
            self.send(Live::Dashboard(snap.revision));
            if let Some((title, detail)) = &snap.news {
                self.add_event(None, "docker", title, detail.as_deref()).await;
            }
        } else if !first {
            self.send(Live::Dashboard(snap.revision));
            let (title, detail) = match snap.errors.first() {
                Some(e) => (
                    format!(
                        "The config has {} problem{}",
                        snap.errors.len(),
                        if snap.errors.len() == 1 { "" } else { "s" }
                    ),
                    Some(e.to_string()),
                ),
                None => (
                    "Config reloaded".to_string(),
                    Some(format!(
                        "{} in {}",
                        plural(snap.dashboard.service_count(), "service"),
                        plural(snap.dashboard.groups.len(), "group")
                    )),
                ),
            };
            self.add_event(None, "config", &title, detail.as_deref()).await;
        }
        let wanted: Vec<_> = snap
            .dashboard
            .groups
            .iter()
            .flat_map(|g| g.services.iter())
            .filter_map(|s| s.check.clone().map(|c| (s.id.clone(), s.name.clone(), c)))
            .collect();
        let start = Instant::now();
        {
            let mut entries = self.entries.write().unwrap_or_else(|e| e.into_inner());
            entries.retain(|id, _| wanted.iter().any(|(w, _, _)| w == id));
            for (i, (id, name, spec)) in wanted.iter().enumerate() {
                match entries.get_mut(id) {
                    Some(e) if e.spec == *spec => e.name = name.clone(),
                    Some(e) => {
                        e.spec = spec.clone();
                        e.name = name.clone();
                        e.next_due = start;
                    }
                    None => {
                        // Spread the first checks out a little.
                        let stagger = Duration::from_millis(150 * (i as u64 % 40));
                        entries.insert(
                            id.clone(),
                            Entry { name: name.clone(), spec: spec.clone(), next_due: start + stagger, running: false },
                        );
                    }
                }
            }
        }
        // Statuses: keep the known ones, add pending ones with history from disk.
        let mut fresh = vec![];
        {
            let mut st = self.statuses.write().unwrap_or_else(|e| e.into_inner());
            st.retain(|id, _| wanted.iter().any(|(w, _, _)| w == id));
            for (id, _, spec) in &wanted {
                match st.get_mut(id) {
                    Some(s) => {
                        s.target = spec.probe.target();
                        s.interval_s = spec.interval.as_secs();
                    }
                    None => {
                        st.insert(id.clone(), pending(id, spec));
                        fresh.push(id.clone());
                    }
                }
            }
        }
        for id in fresh {
            let _ = self.refresh_numbers(&id).await;
        }
    }

    /// Starts every check that is due, up to the parallel limit.
    fn dispatch(self: &Arc<Self>) {
        let now_i = Instant::now();
        let due: Vec<(String, CheckSpec)> = {
            let mut entries = self.entries.write().unwrap_or_else(|e| e.into_inner());
            entries
                .iter_mut()
                .filter(|(_, e)| !e.running && e.next_due <= now_i)
                .map(|(id, e)| {
                    e.running = true;
                    e.next_due = now_i + e.spec.interval;
                    (id.clone(), e.spec.clone())
                })
                .collect()
        };
        for (id, spec) in due {
            let me = self.clone();
            tokio::spawn(async move {
                let Ok(_permit) = me.sem.clone().acquire_owned().await else { return };
                let outcome = probe::run(&spec, &me.clients).await;
                let _ = me.record(&id, &outcome).await;
                if let Some(e) = me.entries.write().unwrap_or_else(|e| e.into_inner()).get_mut(&id) {
                    e.running = false;
                }
            });
        }
    }

    /// Runs a check right now (the Retry button). `None` for an unknown service.
    pub async fn check_now(&self, id: &str) -> Option<Status> {
        let spec = {
            let mut entries = self.entries.write().unwrap_or_else(|e| e.into_inner());
            let e = entries.get_mut(id)?;
            e.next_due = Instant::now() + e.spec.interval;
            e.spec.clone()
        };
        let outcome = probe::run(&spec, &self.clients).await;
        let _ = self.record(id, &outcome).await;
        self.status(id)
    }

    /// Stores a result, works out the new state, and tells the browsers.
    pub async fn record(&self, id: &str, o: &Outcome) -> Result<(), sqlx::Error> {
        let t = now();
        sqlx::query("INSERT INTO checks (service_id, at, ok, latency_ms, code, error) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(id)
            .bind(t)
            .bind(o.ok)
            .bind(o.latency_ms)
            .bind(o.code)
            .bind(&o.error)
            .execute(&self.db)
            .await?;
        self.refresh_numbers(id).await?;
        let name = self.entries.read().unwrap_or_else(|e| e.into_inner()).get(id).map(|e| e.name.clone());
        let (status, change) = {
            let mut st = self.statuses.write().unwrap_or_else(|e| e.into_inner());
            let Some(s) = st.get_mut(id) else { return Ok(()) };
            s.checked_at = Some(t);
            s.code = o.code;
            s.latency_ms = o.latency_ms;
            if o.ok {
                s.failures = 0;
                s.error = None;
                s.last_ok_at = Some(t);
            } else {
                s.failures += 1;
                s.error = o.error.clone();
            }
            let next = next_state(s.state, o, s.failures, s.baseline_ms);
            if next != s.state {
                s.state = next;
                s.since = Some(t);
            }
            let prev_settled = self.settled.read().unwrap_or_else(|e| e.into_inner()).get(id).copied();
            let change = (next != State::Pending && Some(next) != prev_settled).then_some((prev_settled, next));
            if change.is_some() {
                self.settled.write().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), next);
            }
            (s.clone(), change)
        };
        if let (Some((prev, next)), Some(name)) = (change, name)
            && let Some((kind, title, detail)) = describe(&name, prev, next, &status)
        {
            self.add_event(Some(id), kind, &title, detail.as_deref()).await;
        }
        self.send(Live::Status(Box::new(status)));
        Ok(())
    }

    /// History, usual answer time and uptimes, from the stored checks.
    async fn refresh_numbers(&self, id: &str) -> Result<(), sqlx::Error> {
        let t = now();
        let start = (t / BUCKET_SECS - (BUCKETS - 1)) * BUCKET_SECS;
        let rows: Vec<(i64, i64, i64, Option<f64>)> = sqlx::query_as(
            "SELECT (at - ?1) / ?2 AS b, SUM(ok), SUM(1 - ok), AVG(CASE WHEN ok = 1 THEN latency_ms END)
               FROM checks WHERE service_id = ?3 AND at >= ?1 GROUP BY b",
        )
        .bind(start)
        .bind(BUCKET_SECS)
        .bind(id)
        .fetch_all(&self.db)
        .await?;
        let mut history: Vec<Bucket> =
            (0..BUCKETS).map(|i| Bucket { t: start + i * BUCKET_SECS, ms: None, ok: 0, fail: 0 }).collect();
        for (b, ok, fail, avg) in rows {
            if let Some(h) = usize::try_from(b).ok().and_then(|b| history.get_mut(b)) {
                h.ok = ok as u32;
                h.fail = fail as u32;
                h.ms = avg.map(|a| a.round() as u32);
            }
        }
        let (ok24, all24): (u32, u32) = history.iter().fold((0, 0), |(o, a), h| (o + h.ok, a + h.ok + h.fail));
        let uptime_24h = (all24 > 0).then(|| 100.0 * f64::from(ok24) / f64::from(all24));

        let mut lat: Vec<i64> = sqlx::query_scalar(
            "SELECT latency_ms FROM checks WHERE service_id = ? AND at >= ? AND ok = 1 AND latency_ms IS NOT NULL",
        )
        .bind(id)
        .bind(t - 24 * 3600)
        .fetch_all(&self.db)
        .await?;
        lat.sort_unstable();
        let baseline_ms = (lat.len() >= 10).then(|| lat[lat.len() / 2] as u32);

        let stale = self
            .uptime7
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .is_none_or(|(_, at)| at.elapsed() > Duration::from_secs(300));
        if stale {
            let (ok, all): (i64, i64) =
                sqlx::query_as("SELECT COALESCE(SUM(ok), 0), COUNT(*) FROM checks WHERE service_id = ? AND at >= ?")
                    .bind(id)
                    .bind(t - KEEP_CHECKS_SECS)
                    .fetch_one(&self.db)
                    .await?;
            if all > 0 {
                self.uptime7
                    .write()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(id.to_string(), (100.0 * ok as f64 / all as f64, Instant::now()));
            }
        }
        let uptime_7d = self.uptime7.read().unwrap_or_else(|e| e.into_inner()).get(id).map(|(u, _)| *u);
        let last_ok_at: Option<i64> = sqlx::query_scalar("SELECT MAX(at) FROM checks WHERE service_id = ? AND ok = 1")
            .bind(id)
            .fetch_one(&self.db)
            .await?;

        if let Some(s) = self.statuses.write().unwrap_or_else(|e| e.into_inner()).get_mut(id) {
            s.history = history;
            s.uptime_24h = uptime_24h;
            s.uptime_7d = uptime_7d.or(uptime_24h);
            s.baseline_ms = baseline_ms;
            s.last_ok_at = s.last_ok_at.max(last_ok_at);
        }
        Ok(())
    }

    /// Records an activity event (the dashboard's activity list). A service's
    /// change is logged here too: down or slow as a warning, the rest as info.
    /// (Config and Docker changes are logged where they happen, in the lab store.)
    pub async fn add_event(&self, service_id: Option<&str>, kind: &str, title: &str, detail: Option<&str>) {
        if let Some(id) = service_id {
            let d = detail.unwrap_or("");
            if matches!(kind, "down" | "slow") {
                tracing::warn!(service = id, state = kind, detail = d, "{title}");
            } else {
                tracing::info!(service = id, state = kind, detail = d, "{title}");
            }
        }
        let res: Result<Event, _> = sqlx::query_as(
            "INSERT INTO events (at, service_id, kind, title, detail) VALUES (?, ?, ?, ?, ?)
             RETURNING id, at, service_id, kind, title, detail",
        )
        .bind(now())
        .bind(service_id)
        .bind(kind)
        .bind(title)
        .bind(detail)
        .fetch_one(&self.db)
        .await;
        match res {
            Ok(e) => self.send(Live::Event(e)),
            Err(e) => tracing::warn!("could not record an event: {e}"),
        }
    }

    pub async fn events(&self, limit: i64) -> Result<Vec<Event>, sqlx::Error> {
        sqlx::query_as("SELECT id, at, service_id, kind, title, detail FROM events ORDER BY id DESC LIMIT ?")
            .bind(limit.clamp(1, 200))
            .fetch_all(&self.db)
            .await
    }

    async fn prune(&self) {
        let t = now();
        let a = sqlx::query("DELETE FROM checks WHERE at < ?").bind(t - KEEP_CHECKS_SECS).execute(&self.db).await;
        let b = sqlx::query("DELETE FROM events WHERE at < ?").bind(t - KEEP_EVENTS_SECS).execute(&self.db).await;
        if let (Ok(a), Ok(b)) = (a, b)
            && a.rows_affected() + b.rows_affected() > 0
        {
            tracing::debug!("pruned {} old checks and {} old events", a.rows_affected(), b.rows_affected());
        }
    }
}

/// "1 service", "3 services".
fn plural(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

fn pending(id: &str, spec: &CheckSpec) -> Status {
    Status {
        id: id.to_string(),
        state: State::Pending,
        since: None,
        checked_at: None,
        latency_ms: None,
        code: None,
        error: None,
        failures: 0,
        baseline_ms: None,
        uptime_24h: None,
        uptime_7d: None,
        last_ok_at: None,
        target: spec.probe.target(),
        interval_s: spec.interval.as_secs(),
        history: vec![],
    }
}

/// The state after a check, from the one before.
pub fn next_state(prev: State, o: &Outcome, failures: u32, baseline_ms: Option<u32>) -> State {
    if !o.ok {
        // One failure keeps the last state (or stays pending); two make it down.
        return if failures >= FAILS_FOR_DOWN { State::Down } else { prev };
    }
    // A service that was just down is often slow on its first answer (a cold
    // start): call it up, and judge its speed from the next check on.
    if prev == State::Down {
        return State::Up;
    }
    let ms = o.latency_ms.unwrap_or(0);
    let slow = match baseline_ms {
        Some(b) => ms > 500 && ms > b.saturating_mul(3),
        None => ms > 2000,
    };
    if slow { State::Slow } else { State::Up }
}

/// The activity line for a change, if it is news.
fn describe(
    name: &str,
    prev: Option<State>,
    next: State,
    s: &Status,
) -> Option<(&'static str, String, Option<String>)> {
    match (prev, next) {
        (_, State::Down) => {
            Some(("down", format!("{name} stopped answering"), s.error.clone().or(Some(s.target.clone()))))
        }
        (Some(State::Down), State::Up | State::Slow) => {
            let detail = s.latency_ms.map(|ms| format!("answering again in {ms} ms"));
            Some(("up", format!("{name} is back"), detail))
        }
        (_, State::Slow) => {
            let usual = s.baseline_ms.map(|b| format!(", usually {b} ms")).unwrap_or_default();
            Some(("slow", format!("{name} got slow"), s.latency_ms.map(|ms| format!("{ms} ms{usual}"))))
        }
        (Some(State::Slow), State::Up) => {
            Some(("normal", format!("{name} is fast again"), s.latency_ms.map(|ms| format!("{ms} ms"))))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
