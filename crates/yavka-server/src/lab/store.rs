//! Keeps the current dashboard, reloads it when `config.yml` (or
//! `config.yaml`) or any file it includes changes, and keeps the last good
//! version when a save breaks something.
//!
//! Files are polled (every 2 s) rather than watched with inotify: polling
//! also works for bind mounts, network shares and editors that replace files.
//!
//! Services from Docker labels are merged in here too, so the rest of Yavka
//! sees one dashboard.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde::Serialize;

use super::{ALT_FILE_NAME, Dashboard, FILE_NAME, Problem, SCHEMA_NAME, STARTER, include, load, schema_json};
use crate::docker::labels::{self, DockerPart};

/// What made the last change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cause {
    #[default]
    Files,
    Docker,
}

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
    #[serde(skip)]
    pub cause: Cause,
    /// For the activity list, when Docker changed something worth telling.
    #[serde(skip)]
    pub news: Option<(String, Option<String>)>,
}

/// The config as last read from the files.
#[derive(Debug, Clone, Default)]
struct FromFiles {
    /// The last version that worked.
    dashboard: Arc<Dashboard>,
    loaded_at: Option<i64>,
    errors: Vec<Problem>,
    warnings: Vec<Problem>,
    files: usize,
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
    from_files: RwLock<FromFiles>,
    docker: RwLock<DockerPart>,
    /// The files the last load read (that exist), for the editor.
    read_files: RwLock<Vec<PathBuf>>,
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
                cause: Cause::Files,
                news: None,
            })),
            from_files: RwLock::default(),
            docker: RwLock::default(),
            read_files: RwLock::default(),
        };
        store.reload();
        store
    }

    /// The config folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The files the config is made of: the main file first, then its
    /// includes, in the order they are read.
    pub fn files(&self) -> Vec<PathBuf> {
        self.read_files.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Reloads now, whatever the fingerprint says (after the editor saved).
    pub fn reload_now(&self) -> bool {
        self.watched.write().unwrap_or_else(|e| e.into_inner()).fingerprint = None;
        self.reload()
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
            let mut seen = std::collections::HashSet::new();
            let existing: Vec<PathBuf> =
                l.files.iter().filter(|f| f.is_file() && seen.insert((*f).clone())).cloned().collect();
            *self.read_files.write().unwrap_or_else(|e| e.into_inner()) = existing;
        }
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
        {
            let mut f = self.from_files.write().unwrap_or_else(|e| e.into_inner());
            f.files = l.files.len();
            match l.outcome {
                Ok((dashboard, warnings)) => {
                    f.dashboard = Arc::new(dashboard);
                    f.loaded_at = Some(crate::db::now());
                    f.errors = vec![];
                    f.warnings = warnings;
                }
                Err(errors) => f.errors = errors,
            }
        }
        self.publish(Cause::Files, None)
    }

    /// Takes in what Docker discovery found. Returns true when the snapshot changed.
    pub fn set_docker(&self, part: DockerPart) -> bool {
        let old = {
            let mut d = self.docker.write().unwrap_or_else(|e| e.into_inner());
            if *d == part {
                return false;
            }
            std::mem::replace(&mut *d, part.clone())
        };
        self.publish(Cause::Docker, docker_news(&old, &part))
    }

    /// Merges the files' dashboard with Docker's services, and makes it the
    /// current snapshot if anything changed.
    fn publish(&self, cause: Cause, news: Option<(String, Option<String>)>) -> bool {
        let f = self.from_files.read().unwrap_or_else(|e| e.into_inner()).clone();
        let part = self.docker.read().unwrap_or_else(|e| e.into_inner()).clone();
        let (dashboard, mut found) = labels::merge(&f.dashboard, &part);
        let mut warnings = f.warnings;
        warnings.append(&mut found);
        let cur = self.snapshot();
        let next = Snapshot {
            revision: cur.revision,
            dashboard: Arc::new(dashboard),
            loaded_at: f.loaded_at,
            errors: f.errors,
            warnings,
            files: f.files,
            cause,
            news,
        };
        if *next.dashboard == *cur.dashboard
            && next.errors == cur.errors
            && next.warnings == cur.warnings
            && next.files == cur.files
            && cur.revision > 0
        {
            return false;
        }
        match (cause, next.errors.first()) {
            (Cause::Docker, _) => {
                if let Some((title, _)) = &next.news {
                    tracing::info!("{title}");
                }
            }
            (Cause::Files, Some(e)) => tracing::warn!(
                problems = next.errors.len(),
                first = %e,
                "the config has problems; keeping the last version that worked"
            ),
            (Cause::Files, None) => {
                let widgets =
                    next.dashboard.groups.iter().flat_map(|g| &g.services).filter(|s| s.widget.is_some()).count();
                tracing::info!(
                    files = next.files,
                    groups = next.dashboard.groups.len(),
                    services = next.dashboard.service_count(),
                    widgets,
                    bookmarks = next.dashboard.bookmarks.len(),
                    warnings = next.warnings.len(),
                    "config loaded"
                );
                for w in next.warnings.iter().take(10) {
                    tracing::warn!(warning = %w, "config warning");
                }
            }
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

/// The activity line for a change from Docker, if it is news.
fn docker_news(old: &DockerPart, new: &DockerPart) -> Option<(String, Option<String>)> {
    let (was, now) = (labels::names(old), labels::names(new));
    let mut added: Vec<&String> = now.difference(&was).collect();
    let mut removed: Vec<&String> = was.difference(&now).collect();
    added.sort();
    removed.sort();
    let containers =
        |n: usize| if n == 1 { "1 labelled container".to_string() } else { format!("{n} labelled containers") };
    let mut bits = vec![];
    let mut detail = vec![];
    if !added.is_empty() {
        bits.push(format!("found {}", containers(added.len())));
        detail.push(format!("Found: {}.", added.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
    }
    if !removed.is_empty() {
        bits.push(format!("{} gone", containers(removed.len())));
        detail.push(format!("Gone: {}.", removed.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
    }
    let detail = (!detail.is_empty()).then(|| detail.join(" "));
    match (&old.problem, &new.problem) {
        (None, Some(p)) => Some(("Cannot reach Docker".into(), Some(p.clone()))),
        (Some(_), None) if bits.is_empty() => Some(("Docker answers again".into(), None)),
        (Some(_), None) => Some((format!("Docker answers again; {}", bits.join(", ")), detail)),
        _ if bits.is_empty() => None,
        _ => Some((format!("Docker: {}", bits.join(", ")), detail)),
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
