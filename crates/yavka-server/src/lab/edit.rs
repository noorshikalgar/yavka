//! The config editor's API: read a config file, check a change, save it
//! with a backup of what was there, and list and read the backups.
//!
//! Only the files the config is made of (the main file and what it
//! includes) can be read or written; the browser names them by their path
//! in the config folder, and anything else is refused. Admins only.

use std::path::{Path, PathBuf};

use axum::Router;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use axum::routing::get;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{FILE_NAME, MAX_FILE_BYTES, Problem, Severity};
use crate::auth::session::CurrentUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Backups kept per file.
pub const KEEP_BACKUPS: i64 = 30;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/config", get(overview))
        .route("/config/file", get(read_file).put(save_file))
        .route("/config/check", axum::routing::post(check))
        .route("/config/backups", get(backups))
        .route("/config/backups/{id}", get(backup))
}

fn admin(user: &CurrentUser) -> AppResult<()> {
    if user.is_admin { Ok(()) } else { Err(AppError::Forbidden("Only an admin can see and change the config.".into())) }
}

/// `lab/media.yaml` for a file in the config folder.
pub fn label(dir: &Path, file: &Path) -> String {
    let base = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let real = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    real.strip_prefix(&base)
        .or_else(|_| file.strip_prefix(dir))
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| file.to_string_lossy().to_string())
}

/// The files that may be edited, as (label, path): the main file (even if
/// it does not exist yet) and every file the last load read.
pub fn editable(st: &AppState) -> Vec<(String, PathBuf)> {
    let dir = st.lab.dir().to_path_buf();
    let main = st.lab.path();
    let mut out = vec![(label(&dir, &main), main.clone())];
    for f in st.lab.files() {
        let l = label(&dir, &f);
        if !out.iter().any(|(o, _)| *o == l) {
            out.push((l, f));
        }
    }
    out
}

fn find(st: &AppState, path: &str) -> AppResult<(String, PathBuf)> {
    editable(st).into_iter().find(|(l, _)| l == path).ok_or_else(|| {
        AppError::bad(
            "That is not one of the config's files. Only config.yml and the files it includes can be edited here.",
        )
    })
}

pub fn hash(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex()[..16].to_string()
}

/// The file's text, or "" when it does not exist yet.
fn current(path: &Path) -> AppResult<String> {
    match std::fs::read(path) {
        Ok(b) => {
            String::from_utf8(b).map_err(|_| AppError::bad("The file is not UTF-8 text, so it cannot be edited here."))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(AppError::bad(format!("Cannot read the file: {e}."))),
    }
}

async fn overview(State(st): State<AppState>, user: CurrentUser) -> AppResult<Json<Value>> {
    admin(&user)?;
    let files: Vec<Value> = editable(&st)
        .into_iter()
        .map(|(l, p)| {
            let meta = std::fs::metadata(&p).ok();
            json!({
                "path": l,
                "exists": meta.is_some(),
                "size": meta.as_ref().map(|m| m.len()),
                "writable": meta.as_ref().map(|m| !m.permissions().readonly()).unwrap_or(true),
            })
        })
        .collect();
    let snap = st.lab.snapshot();
    Ok(Json(json!({
        "dir": st.lab.dir().display().to_string(),
        "main": label(st.lab.dir(), &st.lab.path()),
        "files": files,
        "errors": snap.errors,
        "warnings": snap.warnings,
        "max_bytes": MAX_FILE_BYTES,
    })))
}

#[derive(Deserialize)]
struct PathQuery {
    path: String,
}

async fn read_file(
    State(st): State<AppState>,
    user: CurrentUser,
    Query(q): Query<PathQuery>,
) -> AppResult<Json<Value>> {
    admin(&user)?;
    let (l, p) = find(&st, &q.path)?;
    let text = current(&p)?;
    Ok(Json(json!({ "path": l, "text": text, "hash": hash(&text), "exists": p.exists() })))
}

#[derive(Deserialize)]
struct Change {
    path: String,
    text: String,
}

/// What the config would be with this change: its problems, and a count.
pub struct Verdict {
    pub errors: Vec<Problem>,
    pub warnings: Vec<Problem>,
    pub summary: Option<(usize, usize, usize)>,
}

pub fn judge(st: &AppState, file: &Path, text: &str) -> Verdict {
    let l = super::load_with(&st.lab.path(), Some((file.to_path_buf(), text.to_string())));
    match l.outcome {
        Ok((d, warnings)) => {
            Verdict { errors: vec![], warnings, summary: Some((d.service_count(), d.groups.len(), d.bookmarks.len())) }
        }
        Err(errors) => Verdict { errors, warnings: vec![], summary: None },
    }
}

fn too_big(text: &str) -> AppResult<()> {
    if text.len() > MAX_FILE_BYTES {
        return Err(AppError::bad(format!(
            "The file is over {} KB. That is too big for a config.",
            MAX_FILE_BYTES / 1024
        )));
    }
    Ok(())
}

fn verdict_json(v: &Verdict) -> Value {
    json!({
        "errors": v.errors,
        "warnings": v.warnings,
        "summary": v.summary.map(|(s, g, b)| json!({ "services": s, "groups": g, "bookmarks": b })),
    })
}

/// `POST /api/config/check`: the problems the config would have with this change.
async fn check(State(st): State<AppState>, user: CurrentUser, Json(c): Json<Change>) -> AppResult<Json<Value>> {
    admin(&user)?;
    too_big(&c.text)?;
    let (_, p) = find(&st, &c.path)?;
    let st2 = st.clone();
    let v = tokio::task::spawn_blocking(move || judge(&st2, &p, &c.text)).await.map_err(|e| anyhow::anyhow!(e))?;
    Ok(Json(verdict_json(&v)))
}

#[derive(Deserialize)]
struct Save {
    path: String,
    text: String,
    /// The hash of the file as the editor opened it, to catch changes made
    /// meanwhile (in another tab, or on disk).
    hash: String,
}

/// Errors the change brings: those in the edited file, and any elsewhere
/// that were not there before. A config already broken in another file
/// does not stop this one from being saved.
fn new_errors(after: &[Problem], before: &[Problem], edited: &str) -> Vec<Problem> {
    after
        .iter()
        .filter(|e| e.severity == Severity::Error)
        .filter(|e| {
            e.file.as_deref() == Some(edited) || !before.iter().any(|b| b.file == e.file && b.message == e.message)
        })
        .cloned()
        .collect()
}

/// `PUT /api/config/file`: checks the change, keeps a backup, writes it.
async fn save_file(State(st): State<AppState>, user: CurrentUser, Json(s): Json<Save>) -> AppResult<Response> {
    admin(&user)?;
    too_big(&s.text)?;
    let (l, p) = find(&st, &s.path)?;
    let old = current(&p)?;
    if hash(&old) != s.hash {
        return Err(AppError::Conflict(format!(
            "{l} changed since you opened it (in another tab, or on disk). Copy your changes, open it again, and redo them."
        )));
    }
    if old == s.text {
        return Ok(Json(json!({ "saved": false, "unchanged": true, "hash": s.hash })).into_response());
    }
    let (st2, p2, text) = (st.clone(), p.clone(), s.text.clone());
    let before = st.lab.snapshot().errors.clone();
    let v = tokio::task::spawn_blocking(move || judge(&st2, &p2, &text)).await.map_err(|e| anyhow::anyhow!(e))?;
    let blocking = new_errors(&v.errors, &before, &l);
    if !blocking.is_empty() {
        let body = json!({
            "saved": false,
            "error": "invalid",
            "message": "The change has problems, so it was not saved.",
            "errors": blocking,
        });
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(body)).into_response());
    }
    if p.exists() {
        sqlx::query("INSERT INTO config_backups (at, actor, path, text) VALUES (?, ?, ?, ?)")
            .bind(crate::db::now())
            .bind(&user.username)
            .bind(&l)
            .bind(&old)
            .execute(&st.db)
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
        sqlx::query(
            "DELETE FROM config_backups WHERE path = ?1 AND id NOT IN
               (SELECT id FROM config_backups WHERE path = ?1 ORDER BY id DESC LIMIT ?2)",
        )
        .bind(&l)
        .bind(KEEP_BACKUPS)
        .execute(&st.db)
        .await
        .map_err(|e| anyhow::anyhow!(e))?;
    }
    write(&p, &s.text).map_err(AppError::bad)?;
    let detail = format!("{l}, {} bytes", s.text.len());
    crate::db::audit(&st.db, Some(&user.username), "config.save", Some(&detail)).await;
    tracing::info!("{} saved {l} in the editor", user.username);
    let lab = st.lab.clone();
    let _ = tokio::task::spawn_blocking(move || lab.reload_now()).await;
    let snap = st.lab.snapshot();
    Ok(Json(json!({
        "saved": true,
        "hash": hash(&s.text),
        "revision": snap.revision,
        "warnings": v.warnings,
    }))
    .into_response())
}

/// Writes through a temporary file and a rename, so a crash never leaves
/// half a file. A file mounted on its own (a Docker bind mount of one file)
/// cannot be renamed over; it is written in place instead.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| FILE_NAME.into());
    let tmp = dir.join(format!(".{name}.yavka-tmp"));
    let words = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::PermissionDenied => format!(
            "Yavka may not write to {}. Is the config folder mounted read-only, or owned by another user?",
            dir.display()
        ),
        _ if e.raw_os_error() == Some(30) => {
            format!("{} is read-only (mounted with :ro?). Edit the file on the server instead.", dir.display())
        }
        _ => format!("Cannot write {}: {e}.", path.display()),
    };
    match std::fs::write(&tmp, text) {
        Ok(()) => match std::fs::rename(&tmp, path) {
            Ok(()) => Ok(()),
            Err(_) => {
                let _ = std::fs::remove_file(&tmp);
                std::fs::write(path, text).map_err(words)
            }
        },
        // The folder itself may not be writable while the file is.
        Err(_) => std::fs::write(path, text).map_err(words),
    }
}

#[derive(Deserialize)]
struct BackupsQuery {
    path: Option<String>,
}

async fn backups(
    State(st): State<AppState>,
    user: CurrentUser,
    Query(q): Query<BackupsQuery>,
) -> AppResult<Json<Value>> {
    admin(&user)?;
    let rows: Vec<(i64, i64, Option<String>, String, i64)> = sqlx::query_as(
        "SELECT id, at, actor, path, length(text) FROM config_backups
          WHERE ?1 IS NULL OR path = ?1 ORDER BY id DESC LIMIT 100",
    )
    .bind(&q.path)
    .fetch_all(&st.db)
    .await
    .map_err(|e| anyhow::anyhow!(e))?;
    let list: Vec<Value> = rows
        .into_iter()
        .map(|(id, at, actor, path, size)| json!({ "id": id, "at": at, "actor": actor, "path": path, "size": size }))
        .collect();
    Ok(Json(json!({ "backups": list })))
}

async fn backup(State(st): State<AppState>, user: CurrentUser, UrlPath(id): UrlPath<i64>) -> AppResult<Json<Value>> {
    admin(&user)?;
    let row: Option<(i64, i64, Option<String>, String, String)> =
        sqlx::query_as("SELECT id, at, actor, path, text FROM config_backups WHERE id = ?")
            .bind(id)
            .fetch_optional(&st.db)
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
    let (id, at, actor, path, text) = row.ok_or(AppError::NotFound)?;
    Ok(Json(json!({ "id": id, "at": at, "actor": actor, "path": path, "text": text })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_whole_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.yml");
        write(&p, "title: one\n").unwrap();
        write(&p, "title: two\n").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "title: two\n");
        assert!(!dir.path().join(".config.yml.yavka-tmp").exists(), "no temporary file is left");
    }

    #[test]
    fn only_new_errors_block_a_save() {
        let e = |file: &str, msg: &str| Problem {
            severity: Severity::Error,
            message: msg.into(),
            file: Some(file.into()),
            line: None,
            column: None,
        };
        let before = vec![e("lab/a.yaml", "broken")];
        assert!(new_errors(&[e("lab/a.yaml", "broken")], &before, "config.yml").is_empty());
        assert_eq!(new_errors(&[e("lab/a.yaml", "broken")], &before, "lab/a.yaml").len(), 1);
        assert_eq!(new_errors(&[e("lab/b.yaml", "new")], &before, "config.yml").len(), 1);
    }

    #[test]
    fn short_stable_hashes() {
        assert_eq!(hash("a"), hash("a"));
        assert_ne!(hash("a"), hash("b"));
        assert_eq!(hash("").len(), 16);
    }
}
