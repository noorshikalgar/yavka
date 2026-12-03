//! Health over HTTP: the current status, the activity list, "check now", and a
//! Server-Sent Events stream with every change as it happens.

use std::convert::Infallible;
use std::time::Duration;

use axum::Router;
use axum::extract::{Path, Query, State};
use axum::response::Json;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::routing::{get, post};
use axum_extra::extract::cookie::CookieJar;
use futures_util::stream::{self, Stream};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::broadcast::error::RecvError;

use super::Live;
use crate::auth::session::{self, CurrentUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/status", get(status))
        .route("/events", get(events))
        .route("/services/{*id}", post(check_now))
        .route("/stream", get(stream))
}

async fn status(State(st): State<AppState>, _user: CurrentUser) -> Json<Value> {
    Json(json!({ "services": st.checks.statuses(), "now": crate::db::now() }))
}

#[derive(Deserialize)]
struct Limit {
    limit: Option<i64>,
}

async fn events(State(st): State<AppState>, _user: CurrentUser, Query(q): Query<Limit>) -> AppResult<Json<Value>> {
    Ok(Json(json!({ "events": st.checks.events(q.limit.unwrap_or(30)).await? })))
}

/// `POST /api/services/<group>/<service>/check`: check it now.
async fn check_now(State(st): State<AppState>, user: CurrentUser, Path(rest): Path<String>) -> AppResult<Json<Value>> {
    let Some(id) = rest.strip_suffix("/check") else { return Err(AppError::NotFound) };
    // A few manual checks of a service in a row are fine; then a short wait,
    // so a stuck button or a script cannot hammer a service.
    let key = format!("check-now:{id}");
    st.limiter.check(&key).map_err(AppError::TooManyRequests)?;
    let status =
        st.checks.check_now(id).await.ok_or_else(|| AppError::bad("There is no checked service with that id."))?;
    st.limiter.fail(&key);
    tracing::info!("{} asked for a check of {id}", user.username);
    Ok(Json(json!(status)))
}

/// One stream per open dashboard. It ends when the session does.
async fn stream(
    State(st): State<AppState>,
    user: CurrentUser,
    jar: CookieJar,
) -> Sse<impl Stream<Item = Result<SseEvent, Infallible>>> {
    let rx = st.checks.subscribe();
    let token = jar.get(session::COOKIE).map(|c| c.value().to_string()).unwrap_or_default();
    let hello = SseEvent::default().event("hello").data(json!({ "user": user.username }).to_string());
    let mut recheck = tokio::time::interval(Duration::from_secs(60));
    recheck.reset();
    let admin = user.is_admin;
    let state = (rx, st, token, recheck, Some(hello), false);
    let s = stream::unfold(state, move |(mut rx, st, token, mut recheck, hello, ended)| async move {
        if ended {
            return None;
        }
        if let Some(h) = hello {
            return Some((Ok(h), (rx, st, token, recheck, None, false)));
        }
        loop {
            tokio::select! {
                msg = rx.recv() => {
                    let ev = match msg {
                        Ok(Live::Status(s)) => SseEvent::default().event("status").data(json!(*s).to_string()),
                        Ok(Live::Event(e)) => SseEvent::default().event("event").data(json!(e).to_string()),
                        Ok(Live::Host(h)) => SseEvent::default().event("host").data(json!(*h).to_string()),
                        Ok(Live::Dashboard(rev)) => SseEvent::default().event("dashboard").data(json!({ "revision": rev }).to_string()),
                        Ok(Live::Widget(w)) => SseEvent::default().event("widget").data(json!(w.for_user(admin)).to_string()),
                        // Too slow to keep up: the page fetches everything again.
                        Err(RecvError::Lagged(_)) => SseEvent::default().event("resync").data("{}"),
                        Err(RecvError::Closed) => return None,
                    };
                    return Some((Ok(ev), (rx, st, token, recheck, None, false)));
                }
                _ = recheck.tick() => {
                    let alive = matches!(session::lookup(&st.db, &token).await, Ok(Some(_)));
                    if !alive {
                        let bye = SseEvent::default().event("signout").data("{}");
                        return Some((Ok(bye), (rx, st, token, recheck, None, true)));
                    }
                }
            }
        }
    });
    Sse::new(s).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("ping"))
}
