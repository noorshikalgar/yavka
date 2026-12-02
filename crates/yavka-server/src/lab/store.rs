//! Keeps the current dashboard, reloads it when `config.yml` (or
//! `config.yaml`) or any file it includes changes, and keeps the last good
//! version when a save breaks something.
//!
//! Files are polled (every 2 s) rather than watched with inotify: polling
//! also works for bind mounts, network shares and editors that replace files.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde::Serialize;

use super::{ALT_FILE_NAME, Dashboard, FILE_NAME, Problem, SCHEMA_NAME, STARTER, include, load, schema_json};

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
    dir: PathBuf,
    /// The main file in use: config.yml, or config.yaml when only that exists.
    main: RwLock<PathBuf>,
    /// Why the starter file could not be written, if it could not.
    starter_failed: Option<String>,
    snap: RwLock<Arc<Snapshot>>,
    watched: RwLock<Watched>,
}

/// `config.yml`, else `config.yaml`, else `config.yml` (to be created).
fn main_file(dir: &Path) -> PathBuf {
    let yml = dir.join(FILE_NAME);
    let yaml = dir.join(ALT_FILE_NAME);
    if !yml.exists() && yaml.exists() { yaml } else { yml }
}

impl LabStore {
    /// Prepares the config folder (starter file and schema) and loads it.
    pub fn open(dir: PathBuf) -> Self {
        let starter_failed = prepare(&dir);
        let main = main_file(&dir);
        let store = Self {
            watched: RwLock::new(Watched { files: vec![main.clone()], ..Default::default() }),
            main: RwLock::new(main),
            dir,
            starter_failed,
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

    /// The main config file in use.
    pub fn path(&self) -> PathBuf {
        self.main.read().unwrap_or_else(|e| e.into_inner()).clone()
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
        let main = main_file(&self.dir);
        *self.main.write().unwrap_or_else(|e| e.into_inner()) = main.clone();
        let mut l = load(&main);
        {
            // Both names are watched, so creating or renaming the file is noticed.
            let mut files = l.files.clone();
            for name in [FILE_NAME, ALT_FILE_NAME] {
                let p = self.dir.join(name);
                if !files.contains(&p) {
                    files.push(p);
                }
            }
            let mut w = self.watched.write().unwrap_or_else(|e| e.into_inner());
            w.fingerprint = Some(include::fingerprint(&files, &l.patterns));
            w.files = files;
            w.patterns = std::mem::take(&mut l.patterns);
        }
        let both = self.dir.join(FILE_NAME).exists() && self.dir.join(ALT_FILE_NAME).exists();
        match &mut l.outcome {
            Ok((_, warnings)) if both => warnings.insert(
                0,
                Problem::warning(format!("Both {FILE_NAME} and {ALT_FILE_NAME} exist. Yavka reads {FILE_NAME}; remove the other to avoid confusion."), None),
            ),
            Err(errors) if !main.exists() => {
                errors.retain(|e| !(e.file.as_deref() == Some(FILE_NAME) && e.line.is_none()));
                let why = self.starter_failed.as_deref().map(|r| format!(" Yavka could not create it: {r}")).unwrap_or_default();
                errors.insert(
                    0,
                    Problem::error(
                        format!(
                            "There is no {FILE_NAME} in {}.{why} Create it, or let Yavka write to that folder \
                             (in Docker it runs as user 10001; set `user:` in compose to your own user instead).",
                            self.dir.display()
                        ),
                        None,
                    ),
                );
            }
            _ => {}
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
/// up to date. Failing is not fatal (the folder may be read-only); the reason
/// is returned so the dashboard can explain it.
fn prepare(dir: &Path) -> Option<String> {
    let mut failed = None;
    if let Err(e) = std::fs::create_dir_all(dir) {
        tracing::warn!("cannot create {}: {e}", dir.display());
        failed = Some(e.to_string());
    }
    let path = main_file(dir);
    if !path.exists() {
        match std::fs::write(&path, STARTER) {
            Ok(()) => tracing::info!("wrote a starter config to {}", path.display()),
            Err(e) => {
                tracing::warn!("cannot write a starter config to {}: {e}", path.display());
                failed = Some(e.to_string());
            }
        }
    }
    let schema_path = dir.join(SCHEMA_NAME);
    let schema = schema_json();
    if std::fs::read_to_string(&schema_path).ok().as_deref() != Some(schema.as_str())
        && let Err(e) = std::fs::write(&schema_path, schema)
    {
        tracing::debug!("cannot write {}: {e}", schema_path.display());
    }
    failed
}
