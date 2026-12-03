//! The SQLite database: one file, `yavka.db`, in the data folder.

use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use anyhow::Context;
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

pub const DB_FILE: &str = "yavka.db";

/// Opens (creating if needed) the database and applies migrations.
pub async fn open(data_dir: &Path) -> anyhow::Result<SqlitePool> {
    std::fs::create_dir_all(data_dir)
        .with_context(|| format!("cannot create the data folder {}", data_dir.display()))?;
    let path = data_dir.join(DB_FILE);
    let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.to_string_lossy()))?
        .create_if_missing(true)
        // Write-ahead logging: readers never wait for the writer.
        .journal_mode(SqliteJournalMode::Wal)
        // Safe with WAL: a power cut can lose the last moment, never corrupt.
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(10));
    let pool = SqlitePoolOptions::new().max_connections(8).connect_with(options).await?;
    sqlx::migrate!("./migrations").run(&pool).await.context("database migration failed")?;
    Ok(pool)
}

/// One startup line about the database: where it is, how big, what is in
/// it, and which migrations ran. Counts only; never any content.
pub async fn log_summary(db: &SqlitePool, data_dir: &Path) {
    let path = data_dir.join(DB_FILE);
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let wal = path.with_file_name(format!("{DB_FILE}-wal"));
    let mb = (size(&path) + size(&wal)) as f64 / 1_048_576.0;
    let count = |table: &'static str| async move {
        sqlx::query_scalar::<_, i64>(&format!("SELECT COUNT(*) FROM {table}")).fetch_one(db).await.unwrap_or(-1)
    };
    let migration: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(version), 0) FROM _sqlx_migrations").fetch_one(db).await.unwrap_or(-1);
    let sqlite: String = sqlx::query_scalar("SELECT sqlite_version()").fetch_one(db).await.unwrap_or_default();
    tracing::info!(
        file = %path.display(),
        size_mb = format!("{mb:.1}"),
        accounts = count("users").await,
        checks = count("checks").await,
        events = count("events").await,
        migration,
        sqlite,
        "database"
    );
}

/// A private in-memory database for tests.
#[cfg(test)]
pub async fn open_memory() -> SqlitePool {
    let options = SqliteConnectOptions::from_str("sqlite::memory:").unwrap().foreign_keys(true);
    // One connection: every in-memory connection would be its own database.
    let pool = SqlitePoolOptions::new().max_connections(1).connect_with(options).await.unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    pool
}

/// Seconds since 1970.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Writes one audit entry, and the same to the log (tag `audit`). Never
/// fails the request it belongs to.
pub async fn audit(db: &SqlitePool, actor: Option<&str>, event: &str, detail: Option<&str>) {
    let words = match event {
        "setup" => "first admin created",
        "setup_failed" => "wrong setup code",
        "login" => "signed in",
        "login_failed" => "sign-in failed",
        "password_changed" => "password changed",
        "config.save" => "config saved in the editor",
        other => other,
    };
    let user = actor.unwrap_or("-");
    let detail = detail.unwrap_or("");
    if event.ends_with("_failed") {
        tracing::warn!(target: "audit", user, detail, "{words}");
    } else {
        tracing::info!(target: "audit", user, detail, "{words}");
    }
    let res = sqlx::query("INSERT INTO audit_log (at, actor, event, detail) VALUES (?, ?, ?, ?)")
        .bind(now())
        .bind(actor)
        .bind(event)
        .bind(detail)
        .execute(db)
        .await;
    if let Err(e) = res {
        tracing::warn!("could not write the audit log: {e}");
    }
}
