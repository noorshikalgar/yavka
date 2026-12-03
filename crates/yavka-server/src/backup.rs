//! `yavka backup` and `yavka restore`: a copy of everything Yavka keeps, the
//! database and the config folder, that is safe to take while Yavka runs.
//!
//! A backup is a folder, `yavka-20261203-071500/`, with `yavka.db` (written
//! by SQLite's `VACUUM INTO`, so it is consistent even mid-write) and
//! `config/` (a copy of the config folder). Restoring first backs up what is
//! there now, so a restore can itself be undone.

use std::path::{Path, PathBuf};
use std::str::FromStr;

use anyhow::{Context, bail};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection};

use crate::db;

/// Where backups go when no folder is given: `backups/` in the data folder.
pub fn default_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("backups")
}

fn stamp() -> String {
    let t = time::OffsetDateTime::now_utc();
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", t.year(), t.month() as u8, t.day(), t.hour(), t.minute(), t.second())
}

/// A new, empty folder in `into` named `{prefix}-{time}`.
fn new_folder(into: &Path, prefix: &str) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(into).with_context(|| format!("cannot create {}", into.display()))?;
    let base = format!("{prefix}-{}", stamp());
    for n in 0..100 {
        let name = if n == 0 { base.clone() } else { format!("{base}-{n}") };
        let path = into.join(name);
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e).with_context(|| format!("cannot create {}", path.display())),
        }
    }
    bail!("too many backups in {} this second", into.display())
}

/// Copies the folder `from` into `to` (which must exist), leaving out `skip`.
fn copy_tree(from: &Path, to: &Path, skip: &Path) -> anyhow::Result<usize> {
    let mut files = 0;
    if !from.is_dir() {
        return Ok(0);
    }
    for entry in std::fs::read_dir(from).with_context(|| format!("cannot read {}", from.display()))? {
        let entry = entry?;
        let src = entry.path();
        if same_path(&src, skip) {
            continue;
        }
        let dst = to.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            std::fs::create_dir_all(&dst)?;
            files += copy_tree(&src, &dst, skip)?;
        } else if kind.is_file() {
            std::fs::copy(&src, &dst).with_context(|| format!("cannot copy {}", src.display()))?;
            files += 1;
        }
        // Symbolic links are left out: they could point anywhere.
    }
    Ok(files)
}

fn same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Backs up the database and the config folder into a new folder in `into`.
pub async fn backup(data_dir: &Path, config_dir: &Path, into: &Path) -> anyhow::Result<PathBuf> {
    backup_named(data_dir, config_dir, into, "yavka").await
}

async fn backup_named(data_dir: &Path, config_dir: &Path, into: &Path, prefix: &str) -> anyhow::Result<PathBuf> {
    let dest = new_folder(into, prefix)?;
    let result = async {
        // Opening through db::open creates and migrates a missing database;
        // the copy itself uses one plain connection, closed before returning.
        db::open(data_dir).await?.close().await;
        let mut conn =
            SqliteConnectOptions::from_str(&format!("sqlite://{}", data_dir.join(db::DB_FILE).to_string_lossy()))?
                .busy_timeout(std::time::Duration::from_secs(10))
                .connect()
                .await?;
        let file = dest.join(db::DB_FILE);
        sqlx::query("VACUUM INTO ?")
            .bind(file.to_string_lossy().into_owned())
            .execute(&mut conn)
            .await
            .context("cannot copy the database")?;
        conn.close().await?;
        let config = dest.join("config");
        std::fs::create_dir_all(&config)?;
        copy_tree(config_dir, &config, into)?;
        anyhow::Ok(())
    }
    .await;
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&dest);
        return Err(e);
    }
    Ok(dest)
}

/// Checks that `file` is a whole, readable Yavka database.
async fn verify(file: &Path) -> anyhow::Result<()> {
    let mut conn = SqliteConnectOptions::from_str(&format!("sqlite://{}", file.to_string_lossy()))?
        .read_only(true)
        .connect()
        .await
        .with_context(|| format!("{} is not a database Yavka can open", file.display()))?;
    let (check,): (String,) = sqlx::query_as("PRAGMA integrity_check").fetch_one(&mut conn).await?;
    if check != "ok" {
        bail!("{} is damaged: {check}", file.display());
    }
    sqlx::query("SELECT count(*) FROM users")
        .fetch_one(&mut conn)
        .await
        .with_context(|| format!("{} is not a Yavka database", file.display()))?;
    conn.close().await?;
    Ok(())
}

/// Removes a file, waiting a little if it is still open. On Windows SQLite's
/// file handles can outlive the connection by a moment.
fn remove_soon(f: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::remove_file(f) {
            Err(e) if tries < 20 && e.kind() != std::io::ErrorKind::NotFound => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            other => return other,
        }
    }
}

/// Puts the backup in `from` back: the database and the whole config folder.
/// Yavka must not be running. Returns the backup made of what was there.
pub async fn restore(data_dir: &Path, config_dir: &Path, from: &Path) -> anyhow::Result<PathBuf> {
    let db_file = from.join(db::DB_FILE);
    if !db_file.is_file() {
        bail!("{} has no {}: is it a folder made by `yavka backup`?", from.display(), db::DB_FILE);
    }
    verify(&db_file).await?;

    // First keep what is there now, so this can be undone.
    let safety = backup_named(data_dir, config_dir, &default_dir(data_dir), "before-restore").await?;

    let live = data_dir.join(db::DB_FILE);
    for ext in ["", "-wal", "-shm"] {
        let f = PathBuf::from(format!("{}{ext}", live.to_string_lossy()));
        if f.exists() {
            remove_soon(&f).with_context(|| format!("cannot remove {}", f.display()))?;
        }
    }
    std::fs::copy(&db_file, &live).with_context(|| format!("cannot write {}", live.display()))?;

    // The config folder becomes exactly the backup's (backups kept inside it stay).
    std::fs::create_dir_all(config_dir)?;
    let keep = default_dir(data_dir);
    for entry in std::fs::read_dir(config_dir)? {
        let path = entry?.path();
        if same_path(&path, &keep) || same_path(&path, data_dir) {
            continue;
        }
        if path.is_dir() {
            std::fs::remove_dir_all(&path)?;
        } else {
            std::fs::remove_file(&path)?;
        }
    }
    copy_tree(&from.join("config"), config_dir, &keep)?;
    Ok(safety)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn users(data: &Path) -> Vec<String> {
        let pool = db::open(data).await.unwrap();
        let rows: Vec<(String,)> =
            sqlx::query_as("SELECT username FROM users ORDER BY username").fetch_all(&pool).await.unwrap();
        pool.close().await;
        rows.into_iter().map(|r| r.0).collect()
    }

    async fn add_user(data: &Path, name: &str) {
        let pool = db::open(data).await.unwrap();
        sqlx::query("INSERT INTO users (username, password_hash, is_admin, created_at, password_changed_at) VALUES (?, 'x', 1, 0, 0)")
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
    }

    #[tokio::test]
    async fn backup_then_restore_puts_everything_back() {
        let root = tempfile::tempdir().unwrap();
        let (data, config) = (root.path().join("data"), root.path().join("config"));
        std::fs::create_dir_all(config.join("lab")).unwrap();
        std::fs::write(config.join("config.yml"), "title: Before\ninclude: lab/*.yaml\n").unwrap();
        std::fs::write(config.join("lab/media.yaml"), "groups: []\n").unwrap();
        add_user(&data, "asha").await;

        let saved = backup(&data, &config, &default_dir(&data)).await.unwrap();
        assert!(saved.file_name().unwrap().to_string_lossy().starts_with("yavka-"));
        assert!(saved.join("yavka.db").is_file());
        assert_eq!(std::fs::read_to_string(saved.join("config/lab/media.yaml")).unwrap(), "groups: []\n");

        // Things go wrong: a user is lost, the config is broken, a stray file appears.
        let pool = db::open(&data).await.unwrap();
        sqlx::query("DELETE FROM users").execute(&pool).await.unwrap();
        pool.close().await;
        add_user(&data, "mallory").await;
        std::fs::write(config.join("config.yml"), "title: [broken\n").unwrap();
        std::fs::write(config.join("stray.yaml"), "x: 1\n").unwrap();

        let safety = restore(&data, &config, &saved).await.unwrap();
        assert_eq!(users(&data).await, ["asha"]);
        assert_eq!(std::fs::read_to_string(config.join("config.yml")).unwrap(), "title: Before\ninclude: lab/*.yaml\n");
        assert!(config.join("lab/media.yaml").is_file());
        assert!(!config.join("stray.yaml").exists(), "the config folder is exactly the backup's");

        // The state before the restore was kept, so the restore can be undone.
        assert!(safety.file_name().unwrap().to_string_lossy().starts_with("before-restore-"));
        assert!(safety.join("config/stray.yaml").is_file());
        restore(&data, &config, &safety).await.unwrap();
        assert_eq!(users(&data).await, ["mallory"]);
    }

    #[tokio::test]
    async fn restore_refuses_what_is_not_a_backup() {
        let root = tempfile::tempdir().unwrap();
        let (data, config, junk) = (root.path().join("data"), root.path().join("config"), root.path().join("junk"));
        std::fs::create_dir_all(&junk).unwrap();
        let err = restore(&data, &config, &junk).await.unwrap_err().to_string();
        assert!(err.contains("yavka backup"), "{err}");
        std::fs::write(junk.join("yavka.db"), "not a database at all").unwrap();
        assert!(restore(&data, &config, &junk).await.is_err());
        assert!(!data.join("yavka.db").exists(), "nothing was touched");
    }

    #[tokio::test]
    async fn backups_inside_the_config_folder_are_not_copied_into_themselves() {
        let root = tempfile::tempdir().unwrap();
        let (data, config) = (root.path().join("data"), root.path().join("config"));
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("config.yml"), "title: x\n").unwrap();
        let into = config.join("backups");
        let first = backup(&data, &config, &into).await.unwrap();
        let second = backup(&data, &config, &into).await.unwrap();
        assert_ne!(first, second);
        assert!(!second.join("config/backups").exists());
    }
}
