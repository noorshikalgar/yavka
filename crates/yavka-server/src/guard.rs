//! Request guards that run before any handler:
//!
//! - **Host check** against DNS rebinding: a web page on someone else's
//!   domain can point that domain at your LAN and talk to Yavka through your
//!   browser. Yavka only answers to IP addresses, `localhost`, single-word
//!   names (`homelab`), local-only domains (`.lan`, `.local`, `.home.arpa`,
//!   `.internal`) and the names in `YAVKA_ALLOWED_HOSTS`.
//! - **Origin check** against cross-site requests: anything that changes
//!   state must come from Yavka's own page.

use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::AppError;
use crate::state::AppState;

/// The address of the client (or of the reverse proxy in front of Yavka).
#[derive(Debug, Clone, Copy)]
pub struct ClientIp(pub IpAddr);

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        let ip =
            parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip()).unwrap_or(IpAddr::from([0, 0, 0, 0]));
        Ok(ClientIp(ip))
    }
}

/// The host name from the `Host` header, lower-case, without the port.
fn host_name(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::HOST)?.to_str().ok()?.trim().to_ascii_lowercase();
    if raw.is_empty() {
        return None;
    }
    // [::1]:8470 -> ::1
    if let Some(rest) = raw.strip_prefix('[') {
        return rest.split(']').next().map(str::to_string);
    }
    Some(
        raw.rsplit_once(':')
            .map_or(raw.as_str(), |(h, port)| if port.bytes().all(|b| b.is_ascii_digit()) { h } else { raw.as_str() })
            .to_string(),
    )
}

const LOCAL_SUFFIXES: &[&str] = &[".local", ".lan", ".home.arpa", ".internal", ".localhost", ".home"];

pub fn host_allowed(host: &str, extra: &[String]) -> bool {
    let host = host.trim_end_matches('.');
    if host.parse::<IpAddr>().is_ok() || host == "localhost" {
        return true;
    }
    let valid = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    if !valid {
        return false;
    }
    if !host.contains('.') || LOCAL_SUFFIXES.iter().any(|s| host.ends_with(s)) {
        return true;
    }
    extra
        .iter()
        .any(|a| a == "*" || a == host || a.strip_prefix("*.").is_some_and(|base| host.ends_with(&format!(".{base}"))))
}

pub async fn check_host(State(st): State<AppState>, req: Request, next: Next) -> Response {
    match host_name(req.headers()) {
        Some(h) if host_allowed(&h, &st.cfg.allowed_hosts) => next.run(req).await,
        Some(h) => {
            tracing::warn!("refused a request for host {h:?}; add it to YAVKA_ALLOWED_HOSTS if it is yours");
            let shown: String = h.chars().take(100).collect();
            (
                StatusCode::MISDIRECTED_REQUEST,
                [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                format!(
                    "Yavka does not answer to the host name \"{shown}\".\n\n\
                     If this is your address for Yavka, add it to YAVKA_ALLOWED_HOSTS,\n\
                     for example YAVKA_ALLOWED_HOSTS={shown}\n\n\
                     This protects your lab from DNS rebinding attacks.\n"
                ),
            )
                .into_response()
        }
        None => (StatusCode::BAD_REQUEST, "A Host header is required.\n").into_response(),
    }
}

fn same_origin(origin: &str, host: &str) -> bool {
    let Some(rest) = origin.strip_prefix("http://").or_else(|| origin.strip_prefix("https://")) else { return false };
    rest.trim_end_matches('/').eq_ignore_ascii_case(host)
}

/// `Err` when a state-changing request plainly comes from another site.
pub fn origin_ok(method: &Method, headers: &HeaderMap) -> bool {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return true;
    }
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    if let Some(origin) = headers.get(header::ORIGIN) {
        return origin.to_str().is_ok_and(|o| same_origin(o, host));
    }
    // No Origin header: older browsers send Sec-Fetch-Site; scripts and curl send neither.
    match headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
        Some(site) => site == "same-origin" || site == "none",
        None => true,
    }
}

pub async fn check_origin(req: Request, next: Next) -> Response {
    if origin_ok(req.method(), req.headers()) {
        next.run(req).await
    } else {
        AppError::Forbidden("This request did not come from Yavka's own page, so it was refused.".into())
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut h = HeaderMap::new();
        for (k, v) in pairs {
            h.insert(*k, v.parse().unwrap());
        }
        h
    }

    #[test]
    fn host_names_are_parsed() {
        assert_eq!(host_name(&headers(&[("host", "Yavka.LAN:8470")])).as_deref(), Some("yavka.lan"));
        assert_eq!(host_name(&headers(&[("host", "[::1]:8470")])).as_deref(), Some("::1"));
        assert_eq!(host_name(&headers(&[("host", "10.0.0.4")])).as_deref(), Some("10.0.0.4"));
        assert_eq!(host_name(&HeaderMap::new()), None);
    }

    #[test]
    fn local_hosts_are_allowed_by_default() {
        for h in [
            "localhost",
            "127.0.0.1",
            "192.168.1.20",
            "::1",
            "homelab",
            "yavka.lan",
            "nas.local",
            "dash.home.arpa",
            "x.internal",
        ] {
            assert!(host_allowed(h, &[]), "{h}");
        }
    }

    #[test]
    fn public_names_need_to_be_listed() {
        assert!(!host_allowed("evil.example.com", &[]));
        assert!(!host_allowed("rebind.attacker.net", &[]));
        assert!(!host_allowed("bad host", &[]));
        let extra = vec!["yavka.example.com".to_string(), "*.lab.example.org".to_string()];
        assert!(host_allowed("yavka.example.com", &extra));
        assert!(host_allowed("dash.lab.example.org", &extra));
        assert!(!host_allowed("lab.example.org.evil.com", &extra));
        assert!(!host_allowed("notlab.example.org", &extra));
        assert!(host_allowed("anything.example.com", &["*".to_string()]));
    }

    #[test]
    fn origin_rules() {
        let post = Method::POST;
        assert!(origin_ok(&Method::GET, &headers(&[("host", "a:1"), ("origin", "http://evil")])));
        assert!(origin_ok(&post, &headers(&[("host", "yavka.lan:8470"), ("origin", "http://yavka.lan:8470")])));
        assert!(origin_ok(&post, &headers(&[("host", "yavka.lan"), ("origin", "https://yavka.lan")])));
        assert!(!origin_ok(&post, &headers(&[("host", "yavka.lan"), ("origin", "https://evil.com")])));
        assert!(!origin_ok(&post, &headers(&[("host", "yavka.lan"), ("origin", "null")])));
        assert!(!origin_ok(&post, &headers(&[("host", "yavka.lan:8470"), ("origin", "http://yavka.lan")])));
        assert!(!origin_ok(&post, &headers(&[("host", "yavka.lan"), ("sec-fetch-site", "cross-site")])));
        assert!(origin_ok(&post, &headers(&[("host", "yavka.lan"), ("sec-fetch-site", "same-origin")])));
        assert!(origin_ok(&post, &headers(&[("host", "yavka.lan")])), "scripts without Origin still work");
    }
}
