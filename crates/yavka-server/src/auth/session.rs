//! Sessions: a random token in an HttpOnly cookie, and only its hash in the
//! database. Sessions end after a week without use, or a month in any case.

use axum::extract::FromRequestParts;
use axum::http::HeaderMap;
use axum::http::request::Parts;
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand_core::{OsRng, RngCore};
use sqlx::SqlitePool;

use crate::db::now;
use crate::error::AppError;
use crate::settings::CookieSecure;
use crate::state::AppState;

pub const COOKIE: &str = "yavka_session";
pub const IDLE_SECS: i64 = 7 * 24 * 3600;
pub const ABSOLUTE_SECS: i64 = 30 * 24 * 3600;
/// `last_seen_at` is only written when it is older than this, to spare the disk.
const TOUCH_SECS: i64 = 60;

/// The signed-in user, for handlers that need one. Answers 401 otherwise.
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: i64,
    pub username: String,
    pub is_admin: bool,
    pub token_hash: String,
}

pub fn hash_token(token: &str) -> String {
    blake3::hash(token.as_bytes()).to_hex().to_string()
}

pub fn new_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

pub async fn create(db: &SqlitePool, user_id: i64, user_agent: Option<&str>) -> Result<String, AppError> {
    let token = new_token();
    let t = now();
    let ua: Option<String> = user_agent.map(|u| u.chars().take(200).collect());
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, created_at, last_seen_at, user_agent) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(hash_token(&token))
    .bind(user_id)
    .bind(t)
    .bind(t)
    .bind(ua)
    .execute(db)
    .await?;
    Ok(token)
}

/// Finds the live session for a token; ends it when it has run out.
pub async fn lookup(db: &SqlitePool, token: &str) -> Result<Option<CurrentUser>, AppError> {
    if token.is_empty() || token.len() > 100 {
        return Ok(None);
    }
    let token_hash = hash_token(token);
    let row: Option<(i64, String, bool, i64, i64)> = sqlx::query_as(
        "SELECT u.id, u.username, u.is_admin, s.created_at, s.last_seen_at
           FROM sessions s JOIN users u ON u.id = s.user_id
          WHERE s.token_hash = ?",
    )
    .bind(&token_hash)
    .fetch_optional(db)
    .await?;
    let Some((id, username, is_admin, created, seen)) = row else { return Ok(None) };
    let t = now();
    if t - seen > IDLE_SECS || t - created > ABSOLUTE_SECS {
        revoke(db, &token_hash).await?;
        return Ok(None);
    }
    if t - seen > TOUCH_SECS {
        sqlx::query("UPDATE sessions SET last_seen_at = ? WHERE token_hash = ?")
            .bind(t)
            .bind(&token_hash)
            .execute(db)
            .await?;
    }
    Ok(Some(CurrentUser { id, username, is_admin, token_hash }))
}

pub async fn revoke(db: &SqlitePool, token_hash: &str) -> Result<(), AppError> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?").bind(token_hash).execute(db).await?;
    Ok(())
}

/// Signs the user out everywhere except this session.
pub async fn revoke_others(db: &SqlitePool, user_id: i64, keep_hash: &str) -> Result<u64, AppError> {
    let r = sqlx::query("DELETE FROM sessions WHERE user_id = ? AND token_hash <> ?")
        .bind(user_id)
        .bind(keep_hash)
        .execute(db)
        .await?;
    Ok(r.rows_affected())
}

fn secure(mode: CookieSecure, headers: &HeaderMap) -> bool {
    match mode {
        CookieSecure::Always => true,
        CookieSecure::Never => false,
        CookieSecure::Auto => headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.split(',').next().is_some_and(|p| p.trim().eq_ignore_ascii_case("https"))),
    }
}

pub fn cookie(token: String, mode: CookieSecure, headers: &HeaderMap) -> Cookie<'static> {
    Cookie::build((COOKIE, token))
        .http_only(true)
        .same_site(SameSite::Strict)
        .secure(secure(mode, headers))
        .path("/")
        .max_age(time_secs(ABSOLUTE_SECS))
        .build()
}

pub fn removal(mode: CookieSecure, headers: &HeaderMap) -> Cookie<'static> {
    let mut c = cookie(String::new(), mode, headers);
    c.make_removal();
    c
}

fn time_secs(s: i64) -> time::Duration {
    time::Duration::seconds(s)
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_headers(&parts.headers);
        let Some(token) = jar.get(COOKIE).map(|c| c.value().to_string()) else { return Err(AppError::Unauthorized) };
        lookup(&state.db, &token).await?.ok_or(AppError::Unauthorized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_long_and_unique() {
        let a = new_token();
        let b = new_token();
        assert_eq!(a.len(), 43);
        assert_ne!(a, b);
        assert_ne!(hash_token(&a), a);
    }

    #[test]
    fn cookie_flags() {
        let mut h = HeaderMap::new();
        let c = cookie("t".into(), CookieSecure::Auto, &h);
        assert!(c.http_only().unwrap());
        assert_eq!(c.same_site(), Some(SameSite::Strict));
        assert_eq!(c.path(), Some("/"));
        assert!(!c.secure().unwrap(), "plain HTTP on the LAN works");
        h.insert("x-forwarded-proto", "https".parse().unwrap());
        assert!(cookie("t".into(), CookieSecure::Auto, &h).secure().unwrap());
        assert!(!cookie("t".into(), CookieSecure::Never, &h).secure().unwrap());
        assert!(cookie("t".into(), CookieSecure::Always, &HeaderMap::new()).secure().unwrap());
    }
}
