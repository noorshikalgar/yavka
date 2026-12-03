//! Running one check: an HTTP request or a TCP connect, with the answer in
//! words a person can act on.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::docker::Discovery;

use crate::lab::check::{CheckSpec, Probe};

/// Read at most this much of an answer when looking for a keyword.
const MAX_BODY: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub ok: bool,
    pub latency_ms: Option<u32>,
    pub code: Option<u16>,
    pub error: Option<String>,
}

/// Two clients: one that checks TLS certificates, one that does not. And
/// Docker discovery, which knows how containers are doing.
pub struct Clients {
    verify: reqwest::Client,
    lenient: reqwest::Client,
    docker: Arc<Discovery>,
}

impl Clients {
    pub fn new(docker: Arc<Discovery>) -> anyhow::Result<Self> {
        // reqwest is built without a default crypto provider; use ring.
        let _ = rustls::crypto::ring::default_provider().install_default();
        let build = |verify: bool| {
            reqwest::Client::builder()
                .user_agent(concat!("Yavka/", env!("CARGO_PKG_VERSION"), " (health check)"))
                .redirect(reqwest::redirect::Policy::limited(5))
                // A fresh connection each time, so a restart or a hang is seen.
                .pool_max_idle_per_host(0)
                .tls_danger_accept_invalid_certs(!verify)
                .build()
        };
        Ok(Self { verify: build(true)?, lenient: build(false)?, docker })
    }
}

pub async fn run(spec: &CheckSpec, clients: &Clients) -> Outcome {
    let started = Instant::now();
    let result = tokio::time::timeout(spec.timeout, run_inner(&spec.probe, clients, started)).await;
    match result {
        Ok(o) => o,
        Err(_) => fail(None, None, format!("No answer within {} s.", spec.timeout.as_secs())),
    }
}

fn ms(d: Duration) -> u32 {
    d.as_millis().min(u32::MAX as u128) as u32
}

fn fail(latency: Option<u32>, code: Option<u16>, error: String) -> Outcome {
    Outcome { ok: false, latency_ms: latency, code, error: Some(error) }
}

async fn run_inner(probe: &Probe, clients: &Clients, started: Instant) -> Outcome {
    match probe {
        Probe::Container { name } => clients.docker.outcome(name),
        Probe::Tcp { host, port } => match tokio::net::TcpStream::connect((host.as_str(), *port)).await {
            Ok(_) => Outcome { ok: true, latency_ms: Some(ms(started.elapsed())), code: None, error: None },
            Err(e) => fail(None, None, io_words(&e, host)),
        },
        Probe::Http { url, expect, keyword, verify_tls } => {
            let client = if *verify_tls { &clients.verify } else { &clients.lenient };
            let res = match client.get(url).send().await {
                Ok(r) => r,
                Err(e) => return fail(None, None, http_words(&e, url)),
            };
            let latency = ms(started.elapsed());
            let code = res.status().as_u16();
            if !expect.iter().any(|(lo, hi)| (*lo..=*hi).contains(&code)) {
                let reason = res.status().canonical_reason().map(|r| format!(" {r}")).unwrap_or_default();
                return fail(Some(latency), Some(code), format!("HTTP {code}{reason}."));
            }
            if let Some(k) = keyword {
                match read_limited(res).await {
                    Ok(body) if body.contains(k.as_str()) => {}
                    Ok(_) => return fail(Some(latency), Some(code), format!("The answer does not contain \"{k}\".")),
                    Err(e) => return fail(Some(latency), Some(code), format!("The answer broke off: {e}.")),
                }
            }
            Outcome { ok: true, latency_ms: Some(latency), code: Some(code), error: None }
        }
    }
}

async fn read_limited(mut res: reqwest::Response) -> Result<String, reqwest::Error> {
    let mut buf = Vec::new();
    while buf.len() < MAX_BODY {
        match res.chunk().await? {
            Some(c) => buf.extend_from_slice(&c[..c.len().min(MAX_BODY - buf.len())]),
            None => break,
        }
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn host_of(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_else(|| url.to_string())
}

fn io_words(e: &std::io::Error, host: &str) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        ConnectionRefused => "Connection refused: nothing is listening there.".into(),
        TimedOut => "The connection timed out.".into(),
        HostUnreachable | NetworkUnreachable => format!("{host} cannot be reached on the network."),
        _ if e.to_string().to_lowercase().contains("failed to lookup")
            || e.to_string().to_lowercase().contains("name or service not known")
            || e.to_string().to_lowercase().contains("no such host") =>
        {
            format!("Cannot find {host}: the name does not resolve.")
        }
        _ => format!("Cannot connect: {e}."),
    }
}

/// The whole error chain, lower-cased, to pick a plain explanation.
fn chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut src = e.source();
    while let Some(c) = src {
        s.push_str(": ");
        s.push_str(&c.to_string());
        src = c.source();
    }
    s.to_lowercase()
}

pub(crate) fn http_words(e: &reqwest::Error, url: &str) -> String {
    let all = chain(e);
    let host = host_of(url);
    if e.is_timeout() {
        "No answer in time.".into()
    } else if all.contains("dns")
        || all.contains("failed to lookup")
        || all.contains("no such host")
        || all.contains("name or service not known")
    {
        format!("Cannot find {host}: the name does not resolve.")
    } else if all.contains("connection refused") || all.contains("actively refused") {
        "Connection refused: nothing is listening there.".into()
    } else if all.contains("certificate") || all.contains("tls") && all.contains("invalid") {
        "The TLS certificate is not valid (turn off verify_tls for a self-signed one).".into()
    } else if e.is_redirect() {
        "Too many redirects.".into()
    } else if all.contains("unreachable") {
        format!("{host} cannot be reached on the network.")
    } else if all.contains("reset") || all.contains("closed") || all.contains("eof") {
        "The connection was closed before an answer came.".into()
    } else {
        let first = all.split(": ").last().unwrap_or(&all).to_string();
        format!("Cannot connect: {first}.")
    }
}
