//! The host panel: CPU, memory, temperature, disks and network of the
//! machine Yavka runs on, sampled every 5 s with 15 minutes of history.
//!
//! In Docker, the container's /proc already shows the host's CPU, memory,
//! load and uptime, and /sys its temperature sensors. Only the network is
//! the container's own, unless the host's /proc is mounted read-only
//! (`/proc:/host/proc:ro` with `YAVKA_HOST_PROC=/host/proc`).

pub mod read;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::State;
use axum::response::Json;
use axum::routing::get;
use serde::Serialize;
use serde_json::{Value, json};

use crate::auth::session::CurrentUser;
use crate::checks::{Engine, Live};
use crate::lab::HostSpec;
use crate::lab::store::LabStore;
use crate::state::AppState;
use read::{CpuTicks, Roots};

pub const EVERY: Duration = Duration::from_secs(5);
/// 15 minutes of 5-second samples.
pub const KEEP: usize = 180;

/// When a bar turns amber.
pub const WARN_CPU: f64 = 80.0;
pub const WARN_MEMORY: f64 = 85.0;
pub const WARN_DISK: f64 = 85.0;
pub const WARN_TEMP: f64 = 80.0;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Cpu {
    pub pct: Option<f64>,
    pub cores: usize,
    pub load: Option<[f64; 3]>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Memory {
    pub total: u64,
    pub used: u64,
    pub pct: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Temp {
    pub celsius: f64,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Disk {
    pub name: String,
    pub path: String,
    pub total: Option<u64>,
    pub used: Option<u64>,
    pub pct: Option<f64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Network {
    pub iface: String,
    /// Bytes per second.
    pub rx_bps: Option<f64>,
    pub tx_bps: Option<f64>,
    /// False when this is the container's own network, not the host's.
    pub host_view: bool,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct History {
    pub t: Vec<i64>,
    pub cpu: Vec<Option<f64>>,
    pub rx: Vec<Option<f64>>,
    pub tx: Vec<Option<f64>>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Stats {
    pub available: bool,
    /// Why there are no stats, when there are none.
    pub reason: Option<String>,
    /// False when the config turns the panel off.
    pub show: bool,
    pub name: String,
    pub sampled_at: i64,
    pub uptime_s: Option<u64>,
    pub cpu: Option<Cpu>,
    pub memory: Option<Memory>,
    pub temp: Option<Temp>,
    pub disks: Vec<Disk>,
    pub network: Option<Network>,
    pub history: History,
    pub warn: Value,
}

/// One point of history: time, CPU %, bytes in and out per second.
type Point = (i64, Option<f64>, Option<f64>, Option<f64>);

struct Prev {
    cpu: Option<CpuTicks>,
    net: Option<(String, u64, u64, Instant)>,
    hist: VecDeque<Point>,
}

pub struct Host {
    roots: Roots,
    data_dir: PathBuf,
    lab: Arc<LabStore>,
    prev: RwLock<Prev>,
    latest: RwLock<Option<Arc<Stats>>>,
}

impl Host {
    pub fn new(roots: Roots, data_dir: PathBuf, lab: Arc<LabStore>) -> Arc<Self> {
        Arc::new(Self {
            roots,
            data_dir,
            lab,
            prev: RwLock::new(Prev { cpu: None, net: None, hist: VecDeque::with_capacity(KEEP) }),
            latest: RwLock::new(None),
        })
    }

    pub fn latest(&self) -> Option<Arc<Stats>> {
        self.latest.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Samples every 5 s and sends each sample to open dashboards.
    pub fn start(self: &Arc<Self>, live: Arc<Engine>) {
        let me = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(EVERY);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                let m = me.clone();
                if let Ok(s) = tokio::task::spawn_blocking(move || m.sample()).await {
                    live.send(Live::Host(Box::new((*s).clone())));
                }
            }
        });
    }

    /// Reads everything once, updates the history, and keeps the result.
    pub fn sample(&self) -> Arc<Stats> {
        let spec = self.lab.snapshot().dashboard.host.clone();
        let stats = Arc::new(self.read(&spec));
        *self.latest.write().unwrap_or_else(|e| e.into_inner()) = Some(stats.clone());
        stats
    }

    fn read(&self, spec: &HostSpec) -> Stats {
        let now = crate::db::now();
        let warn = json!({ "cpu": WARN_CPU, "memory": WARN_MEMORY, "disk": WARN_DISK, "temp": WARN_TEMP });
        let empty = |reason: String| Stats {
            available: false,
            reason: Some(reason),
            show: spec.show,
            name: spec.name.clone(),
            sampled_at: now,
            uptime_s: None,
            cpu: None,
            memory: None,
            temp: None,
            disks: vec![],
            network: None,
            history: History::default(),
            warn: warn.clone(),
        };
        let p = &self.roots.proc;
        let stat = match std::fs::read_to_string(p.join("stat")) {
            Ok(s) => s,
            Err(_) if !cfg!(target_os = "linux") => {
                return empty(format!(
                    "Host stats are read from Linux's /proc, and this server runs on {}. They work in the Docker image.",
                    std::env::consts::OS
                ));
            }
            Err(e) => return empty(format!("Cannot read {}: {e}.", p.join("stat").display())),
        };
        let text = |f: &str| std::fs::read_to_string(p.join(f)).unwrap_or_default();

        let ticks = read::parse_cpu(&stat);
        let mut prev = self.prev.write().unwrap_or_else(|e| e.into_inner());
        let pct = match (prev.cpu, ticks) {
            (Some(a), Some(b)) => read::cpu_pct(a, b),
            _ => None,
        };
        prev.cpu = ticks;
        let cpu = Cpu { pct, cores: read::cores(&stat), load: read::parse_loadavg(&text("loadavg")) };

        let memory = read::parse_meminfo(&text("meminfo")).map(|m| {
            let used = m.total - m.available;
            Memory { total: m.total, used, pct: if m.total > 0 { 100.0 * used as f64 / m.total as f64 } else { 0.0 } }
        });

        let disk_list: Vec<(String, PathBuf)> =
            if spec.disks.is_empty() { vec![("Data".to_string(), self.data_dir.clone())] } else { spec.disks.clone() };
        let disks = disk_list
            .into_iter()
            .map(|(name, path)| match read::disk_space(&path) {
                Ok(d) => Disk {
                    name,
                    path: path.display().to_string(),
                    total: Some(d.total),
                    used: Some(d.used),
                    pct: (d.total > 0).then(|| 100.0 * d.used as f64 / d.total as f64),
                    error: None,
                },
                Err(e) => {
                    Disk { name, path: path.display().to_string(), total: None, used: None, pct: None, error: Some(e) }
                }
            })
            .collect();

        let host_view = self.roots.is_host_proc();
        let net_text =
            std::fs::read_to_string(self.roots.net_dev()).or_else(|_| std::fs::read_to_string(p.join("net/dev")));
        let network = net_text.ok().and_then(|t| {
            let all = read::parse_net_dev(&t);
            let n = read::pick_iface(&all, spec.network.as_deref())?.clone();
            let at = Instant::now();
            let rates = match &prev.net {
                Some((iface, rx, tx, then)) if *iface == n.iface && n.rx >= *rx && n.tx >= *tx => {
                    let s = at.duration_since(*then).as_secs_f64().max(0.001);
                    (Some((n.rx - rx) as f64 / s), Some((n.tx - tx) as f64 / s))
                }
                _ => (None, None),
            };
            prev.net = Some((n.iface.clone(), n.rx, n.tx, at));
            Some(Network { iface: n.iface, rx_bps: rates.0, tx_bps: rates.1, host_view })
        });

        prev.hist.push_back((
            now,
            cpu.pct,
            network.as_ref().and_then(|n| n.rx_bps),
            network.as_ref().and_then(|n| n.tx_bps),
        ));
        while prev.hist.len() > KEEP {
            prev.hist.pop_front();
        }
        let history = History {
            t: prev.hist.iter().map(|h| h.0).collect(),
            cpu: prev.hist.iter().map(|h| h.1).collect(),
            rx: prev.hist.iter().map(|h| h.2).collect(),
            tx: prev.hist.iter().map(|h| h.3).collect(),
        };

        Stats {
            available: true,
            reason: None,
            show: spec.show,
            name: spec.name.clone(),
            sampled_at: now,
            uptime_s: read::parse_uptime(&text("uptime")),
            cpu: Some(cpu),
            memory,
            temp: read::read_temp(&self.roots.sys)
                .map(|t| Temp { celsius: (t.celsius * 10.0).round() / 10.0, label: t.label }),
            disks,
            network,
            history,
            warn,
        }
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/host", get(host))
}

async fn host(State(st): State<AppState>, _user: CurrentUser) -> Json<Value> {
    let s = match st.host.latest() {
        Some(s) => s,
        None => {
            let h = st.host.clone();
            tokio::task::spawn_blocking(move || h.sample()).await.unwrap_or_else(|_| st.host.sample())
        }
    };
    Json(json!(*s))
}

#[cfg(test)]
mod tests;
