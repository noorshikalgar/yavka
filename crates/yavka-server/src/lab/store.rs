//! Keeps the current dashboard, reloads it when `yavka.yaml` changes, and
//! keeps the last good version when a save breaks something.
//!
//! The file is polled (every 2 s) rather than watched with inotify: polling
//! also works for bind mounts, network shares and editors that replace files.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

use serde::Serialize;

use super::{Dashboard, Problem, SCHEMA_NAME, STARTER, parse, schema_json};

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    /// Goes up by one every time the dashboard or the problems change.
    pub revision: u64,
    pub dashboard: Arc<Dashboard>,
    /// When the shown dashboard was read (seconds since 1970), if ever.
    pub loaded_at: Option<i64>,
    /// Errors in the file as it is now. When there are any, `dashboard` is
    /// the last version that worked.
    pub errors: Vec<Problem>,
    pub warnings: Vec<Problem>,
}

pub struct LabStore {
    path: PathBuf,
    snap: RwLock<Arc<Snapshot>>,
    seen: RwLock<Option<Fingerprint>>,
}

#[derive(Debug, Clone, PartialEq)]
struct Fingerprint {
    modified: Option<SystemTime>,
    len: u64,
    hash: blake3::Hash,
}

impl LabStore {
    /// Prepares the folder (starter file and schema) and loads the file.
    pub fn open(path: PathBuf) -> Self {
        prepare(&path);
        let store = Self {
            path,
            snap: RwLock::new(Arc::new(Snapshot {
                revision: 0,
                dashboard: Arc::default(),
                loaded_at: None,
                errors: vec![],
                warnings: vec![],
            })),
            seen: RwLock::new(None),
        };
        store.reload();
        store
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.snap.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Reads the file if it changed since the last look. Returns true when
    /// the snapshot changed.
    pub fn reload(&self) -> bool {
        let read = read_file(&self.path);
        let fp = read.as_ref().ok().map(|(fp, _)| fp.clone());
        {
            let mut seen = self.seen.write().unwrap_or_else(|e| e.into_inner());
            if fp.is_some() && *seen == fp {
                return false;
            }
            *seen = fp;
        }
        let cur = self.snapshot();
        let next = match read {
            Err(msg) => Snapshot { errors: vec![problem(msg)], ..(*cur).clone() },
            Ok((_, text)) => match parse(&text) {
                Ok((dashboard, warnings)) => Snapshot {
                    revision: cur.revision,
                    dashboard: Arc::new(dashboard),
                    loaded_at: Some(crate::db::now()),
                    errors: vec![],
                    warnings,
                },
                Err(errors) => Snapshot { errors, ..(*cur).clone() },
            },
        };
        if next.dashboard == cur.dashboard && next.errors == cur.errors && next.warnings == cur.warnings {
            return false;
        }
        match next.errors.first() {
            Some(e) => tracing::warn!(
                "{} has {} problem(s); keeping the last good version. First: {e}",
                self.path.display(),
                next.errors.len()
            ),
            None => tracing::info!(
                "{} loaded: {} services in {} groups, {} bookmarks{}",
                self.path.display(),
                next.dashboard.service_count(),
                next.dashboard.groups.len(),
                next.dashboard.bookmarks.len(),
                if next.warnings.is_empty() { String::new() } else { format!(", {} warning(s)", next.warnings.len()) }
            ),
        }
        *self.snap.write().unwrap_or_else(|e| e.into_inner()) =
            Arc::new(Snapshot { revision: cur.revision + 1, ..next });
        true
    }

    /// Reloads on change until the program ends.
    pub fn watch(self: Arc<Self>, every: Duration) {
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(every);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                let me = self.clone();
                let _ = tokio::task::spawn_blocking(move || me.reload()).await;
            }
        });
    }
}

fn problem(msg: String) -> Problem {
    Problem { severity: super::Severity::Error, message: msg, line: None, column: None }
}

fn read_file(path: &Path) -> Result<(Fingerprint, String), String> {
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            format!("{} is missing. Yavka keeps showing the last version that worked.", path.display())
        }
        _ => format!("Cannot read {}: {e}", path.display()),
    })?;
    if meta.len() as usize > super::MAX_FILE_BYTES {
        return Err(format!(
            "{} is over {} KB. That is too big for a config.",
            path.display(),
            super::MAX_FILE_BYTES / 1024
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let fp = Fingerprint { modified: meta.modified().ok(), len: meta.len(), hash: blake3::hash(&bytes) };
    let text = String::from_utf8(bytes).map_err(|_| format!("{} is not UTF-8 text.", path.display()))?;
    Ok((fp, text))
}

/// Writes the starter config if there is none, and keeps the schema next to it
/// up to date. Failing is not fatal: the folder may be read-only.
fn prepare(path: &Path) {
    let dir = path.parent().unwrap_or(Path::new("."));
    if let Err(e) = std::fs::create_dir_all(dir) {
        tracing::warn!("cannot create {}: {e}", dir.display());
    }
    if !path.exists() {
        match std::fs::write(path, STARTER) {
            Ok(()) => tracing::info!("wrote a starter config to {}", path.display()),
            Err(e) => tracing::warn!("cannot write a starter config to {}: {e}", path.display()),
        }
    }
    let schema_path = dir.join(SCHEMA_NAME);
    let schema = schema_json();
    if std::fs::read_to_string(&schema_path).ok().as_deref() != Some(schema.as_str())
        && let Err(e) = std::fs::write(&schema_path, schema)
    {
        tracing::debug!("cannot write {}: {e}", schema_path.display());
    }
}
