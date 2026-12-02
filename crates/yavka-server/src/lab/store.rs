//! Keeps the current dashboard, reloads it when `yavka.yaml` or any file it
//! includes changes, and keeps the last good version when a save breaks
//! something.
//!
//! Files are polled (every 2 s) rather than watched with inotify: polling
//! also works for bind mounts, network shares and editors that replace files.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde::Serialize;

use super::{Dashboard, Problem, SCHEMA_NAME, STARTER, include, load, schema_json};

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    /// Goes up by one every time the dashboard or the problems change.
    pub revision: u64,
    pub dashboard: Arc<Dashboard>,
    /// When the shown dashboard was read (seconds since 1970), if ever.
    pub loaded_at: Option<i64>,
    /// Errors in the files as they are now. When there are any, `dashboard`
    /// is the last version that worked.
    pub errors: Vec<Problem>,
    pub warnings: Vec<Problem>,
    /// How many files the config is made of.
    pub files: usize,
}

/// What the last load read, so the next poll knows what to look at.
#[derive(Default)]
struct Watched {
    files: Vec<PathBuf>,
    patterns: Vec<String>,
    fingerprint: Option<blake3::Hash>,
}

pub struct LabStore {
    path: PathBuf,
    snap: RwLock<Arc<Snapshot>>,
    watched: RwLock<Watched>,
}

impl LabStore {
    /// Prepares the folder (starter file and schema) and loads the config.
    pub fn open(path: PathBuf) -> Self {
        prepare(&path);
        let store = Self {
            watched: RwLock::new(Watched { files: vec![path.clone()], ..Default::default() }),
            path,
            snap: RwLock::new(Arc::new(Snapshot {
                revision: 0,
                dashboard: Arc::default(),
                loaded_at: None,
                errors: vec![],
                warnings: vec![],
                files: 0,
            })),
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

    /// Loads again if any file changed since the last look. Returns true
    /// when the snapshot changed.
    pub fn reload(&self) -> bool {
        {
            let w = self.watched.read().unwrap_or_else(|e| e.into_inner());
            let now = include::fingerprint(&w.files, &w.patterns);
            if w.fingerprint == Some(now) {
                return false;
            }
        }
        let l = load(&self.path);
        {
            let mut w = self.watched.write().unwrap_or_else(|e| e.into_inner());
            w.fingerprint = Some(include::fingerprint(&l.files, &l.patterns));
            w.files = l.files.clone();
            w.patterns = l.patterns;
        }
        let cur = self.snapshot();
        let next = match l.outcome {
            Ok((dashboard, warnings)) => Snapshot {
                revision: cur.revision,
                dashboard: Arc::new(dashboard),
                loaded_at: Some(crate::db::now()),
                errors: vec![],
                warnings,
                files: l.files.len(),
            },
            Err(errors) => Snapshot { errors, files: l.files.len(), ..(*cur).clone() },
        };
        if next.dashboard == cur.dashboard
            && next.errors == cur.errors
            && next.warnings == cur.warnings
            && next.files == cur.files
            && cur.revision > 0
        {
            return false;
        }
        match next.errors.first() {
            Some(e) => tracing::warn!(
                "the config has {} problem(s); keeping the last good version. First: {e}",
                next.errors.len()
            ),
            None => tracing::info!(
                "config loaded from {} file(s): {} services in {} groups, {} bookmarks{}",
                next.files,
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
