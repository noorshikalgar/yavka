//! First-run setup, sign-in, sign-out and the current user.

pub mod password;
pub mod session;

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Json};
use axum::routing::{get, post};
use axum_extra::extract::cookie::CookieJar;
use rand_core::{OsRng, RngCore};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqlitePool;

use crate::db::{audit, now};
use crate::error::{AppError, AppResult};
use crate::guard::ClientIp;
use crate::settings::normalize_code;
use crate::state::AppState;
use session::CurrentUser;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/setup", get(setup_status).post(setup))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
        .route("/auth/password", post(change_password))
        .route("/session", get(session_info))
}

/// Everything the web app needs to decide where a visitor belongs, in one
/// answer that is always 200: setup needed, signed in (and as whom), version.
async fn session_info(State(st): State<AppState>, jar: CookieJar) -> AppResult<Json<Value>> {
    let user = match jar.get(session::COOKIE) {
        Some(c) => session::lookup(&st.db, c.value()).await?,
        None => None,
    };
    let needs_setup = user.is_none() && needs_setup(&st.db).await?;
    Ok(Json(json!({
        "version": crate::app::VERSION,
        "needs_setup": needs_setup,
        "user": user.as_ref().map(me_json),
    })))
}

pub async fn needs_setup(db: &SqlitePool) -> Result<bool, sqlx::Error> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users").fetch_one(db).await?;
    Ok(n == 0)
}

/// Characters without look-alikes (no 0/O, 1/I/L, U).
const ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTVWXYZ";

fn random_chars(n: usize) -> String {
    let mut bytes = vec![0u8; n];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char).collect()
}

/// Eight characters, shown as `XXXX-XXXX`. About 40 bits: unguessable behind the rate limit.
pub fn generate_setup_code() -> String {
    let s = random_chars(8);
    format!("{}-{}", &s[..4], &s[4..])
}

/// Sets a new random password (about 100 bits) and ends all the user's
/// sessions. With no username, works when there is exactly one account.
pub async fn reset_password(db: &SqlitePool, username: Option<&str>) -> anyhow::Result<(String, String)> {
    let names: Vec<String> = sqlx::query_scalar("SELECT username FROM users ORDER BY id").fetch_all(db).await?;
    let username = match username.map(|u| u.trim().to_lowercase()) {
        Some(u) if names.contains(&u) => u,
        Some(u) => anyhow::bail!("There is no user {u:?}. Users: {}", list(&names)),
        None if names.len() == 1 => names[0].clone(),
        None if names.is_empty() => anyhow::bail!("Yavka is not set up yet: open it in a browser to create the admin."),
        None => anyhow::bail!("Say which user: yavka reset-password <USER>. Users: {}", list(&names)),
    };
    let s = random_chars(20);
    let password = format!("{}-{}-{}-{}", &s[..5], &s[5..10], &s[10..15], &s[15..]).to_lowercase();
    let pw = password.clone();
    let hash = tokio::task::spawn_blocking(move || password::hash(&pw)).await??;
    sqlx::query("UPDATE users SET password_hash = ?, password_changed_at = ? WHERE username = ?")
        .bind(hash)
        .bind(now())
        .bind(&username)
        .execute(db)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = (SELECT id FROM users WHERE username = ?)")
        .bind(&username)
        .execute(db)
        .await?;
    audit(db, Some(&username), "password_reset", Some("from the command line")).await;
    Ok((username, password))
}

fn list(names: &[String]) -> String {
    if names.is_empty() { "none".into() } else { names.join(", ") }
}

/// Usernames: 2 to 32 of a-z, 0-9, dot, dash, underscore; starts with a letter or digit.
fn check_username(raw: &str) -> Result<String, AppError> {
    let u = raw.trim().to_lowercase();
    let ok_chars = u.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_'));
    let ok_start = u.chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
    if !(2..=32).contains(&u.len()) || !ok_chars || !ok_start {
        return Err(AppError::bad(
            "Use 2 to 32 letters, digits, dots, dashes or underscores for the username, starting with a letter or digit.",
        ));
    }
    Ok(u)
}

fn me_json(u: &CurrentUser) -> Value {
    json!({ "username": u.username, "is_admin": u.is_admin })
}

fn user_agent(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok())
}

async fn setup_status(State(st): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "needs_setup": needs_setup(&st.db).await? })))
}

#[derive(Deserialize)]
struct SetupBody {
    setup_code: String,
    username: String,
    password: String,
}

async fn setup(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    jar: CookieJar,
    Json(b): Json<SetupBody>,
) -> AppResult<impl IntoResponse> {
    let key = format!("setup:{ip}");
    st.limiter.check(&key).map_err(AppError::TooManyRequests)?;
    if !needs_setup(&st.db).await? {
        return Err(AppError::Conflict("Yavka is already set up. Sign in instead.".into()));
    }
    // Compare hashes, so the comparison takes the same time however much matches.
    let expected = st.setup_code().map(|c| blake3::hash(c.as_bytes()));
    let given = blake3::hash(normalize_code(&b.setup_code).as_bytes());
    if expected != Some(given) {
        st.limiter.fail(&key);
        audit(&st.db, None, "setup_failed", Some(&format!("wrong setup code from {ip}"))).await;
        return Err(AppError::Forbidden(
            "That setup code is not right. Yavka prints it in its log; with Docker, run: docker logs yavka".into(),
        ));
    }
    let username = check_username(&b.username)?;
    password::check_new(&b.password, &username).map_err(AppError::BadRequest)?;
    let pw = b.password.clone();
    let hash = tokio::task::spawn_blocking(move || password::hash(&pw)).await.map_err(anyhow::Error::from)??;

    // Only ever one first admin, even if two setups race.
    let t = now();
    let res = sqlx::query(
        "INSERT INTO users (username, password_hash, is_admin, created_at, password_changed_at)
         SELECT ?, ?, 1, ?, ? WHERE NOT EXISTS (SELECT 1 FROM users)",
    )
    .bind(&username)
    .bind(&hash)
    .bind(t)
    .bind(t)
    .execute(&st.db)
    .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::Conflict("Yavka is already set up. Sign in instead.".into()));
    }
    let id = res.last_insert_rowid();
    st.clear_setup_code();
    st.limiter.succeed(&key);
    audit(&st.db, Some(&username), "setup", Some(&format!("admin created from {ip}"))).await;
    tracing::info!("Setup done: admin {username:?} created");

    let token = session::create(&st.db, id, user_agent(&headers)).await?;
    let jar = jar.add(session::cookie(token, st.cfg.cookie_secure, &headers));
    Ok((StatusCode::CREATED, jar, Json(json!({ "username": username, "is_admin": true }))))
}

#[derive(Deserialize)]
struct LoginBody {
    username: String,
    password: String,
}

async fn login(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    jar: CookieJar,
    Json(b): Json<LoginBody>,
) -> AppResult<impl IntoResponse> {
    let username = b.username.trim().to_lowercase();
    let (ip_key, user_key) = (format!("login-ip:{ip}"), format!("login-user:{username}"));
    st.limiter.check_all(&[&ip_key, &user_key]).map_err(AppError::TooManyRequests)?;

    let row: Option<(i64, String, bool)> =
        sqlx::query_as("SELECT id, password_hash, is_admin FROM users WHERE username = ?")
            .bind(&username)
            .fetch_optional(&st.db)
            .await?;
    let pw = b.password;
    let ok = match row.clone() {
        Some((_, hash, _)) if pw.len() <= password::MAX_LEN * 4 => {
            tokio::task::spawn_blocking(move || password::verify(&pw, &hash)).await.unwrap_or(false)
        }
        _ => {
            let _ = tokio::task::spawn_blocking(move || password::verify_dummy(&pw)).await;
            false
        }
    };
    let Some((id, _, is_admin)) = row.filter(|_| ok) else {
        st.limiter.fail(&ip_key);
        st.limiter.fail(&user_key);
        let shown: String = username.chars().take(40).collect();
        audit(&st.db, None, "login_failed", Some(&format!("user {shown:?} from {ip}"))).await;
        return Err(AppError::BadRequest("Wrong username or password.".into()));
    };
    st.limiter.succeed(&ip_key);
    st.limiter.succeed(&user_key);
    let token = session::create(&st.db, id, user_agent(&headers)).await?;
    audit(&st.db, Some(&username), "login", Some(&format!("from {ip}"))).await;
    let jar = jar.add(session::cookie(token, st.cfg.cookie_secure, &headers));
    Ok((jar, Json(json!({ "username": username, "is_admin": is_admin }))))
}

async fn logout(State(st): State<AppState>, headers: HeaderMap, jar: CookieJar) -> AppResult<impl IntoResponse> {
    if let Some(c) = jar.get(session::COOKIE) {
        session::revoke(&st.db, &session::hash_token(c.value())).await?;
    }
    let jar = jar.add(session::removal(st.cfg.cookie_secure, &headers));
    Ok((StatusCode::NO_CONTENT, jar))
}

async fn me(user: CurrentUser) -> Json<Value> {
    Json(me_json(&user))
}

#[derive(Deserialize)]
struct PasswordBody {
    current_password: String,
    new_password: String,
}

async fn change_password(
    State(st): State<AppState>,
    ClientIp(ip): ClientIp,
    user: CurrentUser,
    Json(b): Json<PasswordBody>,
) -> AppResult<Json<Value>> {
    let key = format!("password:{}", user.id);
    st.limiter.check(&key).map_err(AppError::TooManyRequests)?;
    let hash: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ?").bind(user.id).fetch_one(&st.db).await?;
    let cur = b.current_password;
    let ok = tokio::task::spawn_blocking(move || password::verify(&cur, &hash)).await.unwrap_or(false);
    if !ok {
        st.limiter.fail(&key);
        return Err(AppError::BadRequest("The current password is not right.".into()));
    }
    password::check_new(&b.new_password, &user.username).map_err(AppError::BadRequest)?;
    let pw = b.new_password;
    let new_hash = tokio::task::spawn_blocking(move || password::hash(&pw)).await.map_err(anyhow::Error::from)??;
    sqlx::query("UPDATE users SET password_hash = ?, password_changed_at = ? WHERE id = ?")
        .bind(new_hash)
        .bind(now())
        .bind(user.id)
        .execute(&st.db)
        .await?;
    let ended = session::revoke_others(&st.db, user.id, &user.token_hash).await?;
    st.limiter.succeed(&key);
    audit(&st.db, Some(&user.username), "password_changed", Some(&format!("from {ip}, {ended} other sessions ended")))
        .await;
    Ok(Json(json!({ "other_sessions_ended": ended })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_codes_are_readable() {
        let c = generate_setup_code();
        assert_eq!(c.len(), 9);
        assert_eq!(&c[4..5], "-");
        assert!(c.chars().filter(|c| *c != '-').all(|c| "23456789ABCDEFGHJKMNPQRSTVWXYZ".contains(c)));
        assert_ne!(generate_setup_code(), c);
    }

    #[test]
    fn usernames() {
        assert_eq!(check_username("  Asha.K ").unwrap(), "asha.k");
        for bad in ["a", "-asha", "as ha", "asha!", "ásha", &"a".repeat(33)] {
            assert!(check_username(bad).is_err(), "{bad}");
        }
    }
}
