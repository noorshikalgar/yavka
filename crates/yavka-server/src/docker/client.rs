//! A tiny, read-only Docker Engine API client. It only ever sends one fixed GET
//! request (`/containers/json`), so nothing from a label, a
//! config file or the web page can reach the Docker API.

use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Where the Docker API is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    Unix(String),
    Tcp(String),
}

impl Endpoint {
    /// `unix:///var/run/docker.sock`, `/var/run/docker.sock` or `tcp://proxy:2375`.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let s = raw.trim();
        if let Some(path) = s.strip_prefix("unix://") {
            return Ok(Endpoint::Unix(path.to_string()));
        }
        if s.starts_with('/') {
            return Ok(Endpoint::Unix(s.to_string()));
        }
        if let Some(rest) = s.strip_prefix("tcp://").or_else(|| s.strip_prefix("http://")) {
            let hostport = rest.trim_end_matches('/');
            if hostport.is_empty() || hostport.contains(['/', '@', ' ']) || !hostport.contains(':') {
                return Err(format!("YAVKA_DOCKER `{raw}` must look like tcp://host:2375."));
            }
            return Ok(Endpoint::Tcp(hostport.to_string()));
        }
        Err(format!("YAVKA_DOCKER `{raw}` must be unix:///var/run/docker.sock or tcp://host:2375."))
    }

    pub fn describe(&self) -> String {
        match self {
            Endpoint::Unix(p) => format!("unix://{p}"),
            Endpoint::Tcp(h) => format!("tcp://{h}"),
        }
    }
}

/// One container, as `/containers/json` lists it (only the fields we use).
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct RawContainer {
    pub id: String,
    #[serde(default)]
    pub names: Vec<String>,
    #[serde(default)]
    pub image: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub ports: Vec<RawPort>,
    #[serde(default)]
    pub labels: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct RawPort {
    #[serde(default)]
    pub private_port: u16,
    #[serde(default)]
    pub public_port: Option<u16>,
    #[serde(default, rename = "Type")]
    pub kind: String,
}

/// Biggest answer we read: thousands of containers fit easily.
const MAX_BODY: usize = 8 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5);

pub async fn containers(ep: &Endpoint) -> Result<Vec<RawContainer>, String> {
    let body = get(ep, "/containers/json?all=1").await?;
    serde_json::from_str(&body).map_err(|e| format!("Docker's container list could not be read: {e}."))
}

async fn get(ep: &Endpoint, path: &str) -> Result<String, String> {
    let fut = async {
        match ep {
            #[cfg(unix)]
            Endpoint::Unix(p) => {
                let s = tokio::net::UnixStream::connect(p).await.map_err(|e| socket_words(&e, p))?;
                exchange(s, path).await
            }
            #[cfg(not(unix))]
            Endpoint::Unix(_) => Err("A Docker socket can only be used on Linux; use tcp:// here.".to_string()),
            Endpoint::Tcp(h) => {
                let s = tokio::net::TcpStream::connect(h.as_str())
                    .await
                    .map_err(|e| format!("Cannot connect to Docker at {h}: {e}."))?;
                exchange(s, path).await
            }
        }
    };
    tokio::time::timeout(TIMEOUT, fut).await.map_err(|_| "Docker did not answer within 5 s.".to_string())?
}

#[cfg(unix)]
fn socket_words(e: &std::io::Error, p: &str) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => format!(
            "Yavka may not use {p}. Give its user the socket's group (group_add in compose), or use a socket proxy."
        ),
        std::io::ErrorKind::NotFound => format!("There is no Docker socket at {p}. Is it mounted into the container?"),
        _ => format!("Cannot connect to {p}: {e}."),
    }
}

async fn exchange<S: AsyncRead + AsyncWrite + Unpin>(mut s: S, path: &str) -> Result<String, String> {
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: docker\r\nUser-Agent: Yavka\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    s.write_all(req.as_bytes()).await.map_err(|e| format!("Cannot talk to Docker: {e}."))?;
    let mut raw = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = s.read(&mut buf).await.map_err(|e| format!("Docker's answer broke off: {e}."))?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if raw.len() > MAX_BODY {
            return Err("Docker's answer is too big.".into());
        }
    }
    parse_response(&raw)
}

/// Status line, headers and body (plain or chunked) of an HTTP/1.1 answer.
pub fn parse_response(raw: &[u8]) -> Result<String, String> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("Docker's answer has no headers.")?;
    let head = String::from_utf8_lossy(&raw[..split]);
    let body = &raw[split + 4..];
    let mut lines = head.lines();
    let status: u16 = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse().ok())
        .ok_or("Docker's answer has no status.")?;
    let chunked = lines.any(|l| {
        let l = l.to_ascii_lowercase();
        l.starts_with("transfer-encoding:") && l.contains("chunked")
    });
    let body = if chunked { dechunk(body)? } else { body.to_vec() };
    let text = String::from_utf8_lossy(&body).into_owned();
    if !(200..300).contains(&status) {
        let msg = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(str::to_string))
            .unwrap_or_else(|| text.chars().take(200).collect());
        let hint = if status == 403 { " (a socket proxy needs CONTAINERS=1)" } else { "" };
        return Err(format!("Docker answered HTTP {status}{hint}: {msg}"));
    }
    Ok(text)
}

fn dechunk(mut b: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let line_end = b.windows(2).position(|w| w == b"\r\n").ok_or("Docker's answer is cut short.")?;
        let size_text = String::from_utf8_lossy(&b[..line_end]);
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| "Docker's answer is not valid chunked data.")?;
        b = &b[line_end + 2..];
        if size == 0 {
            return Ok(out);
        }
        if b.len() < size {
            return Err("Docker's answer is cut short.".into());
        }
        out.extend_from_slice(&b[..size]);
        b = b.get(size + 2..).unwrap_or(&[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints() {
        assert_eq!(Endpoint::parse("unix:///var/run/docker.sock"), Ok(Endpoint::Unix("/var/run/docker.sock".into())));
        assert_eq!(Endpoint::parse("/var/run/docker.sock"), Ok(Endpoint::Unix("/var/run/docker.sock".into())));
        assert_eq!(Endpoint::parse("tcp://socket-proxy:2375"), Ok(Endpoint::Tcp("socket-proxy:2375".into())));
        for bad in ["docker", "tcp://", "tcp://proxy", "tcp://a@b:2375", "ftp://x:1"] {
            assert!(Endpoint::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn plain_and_chunked_answers() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\nOK";
        assert_eq!(parse_response(plain).unwrap(), "OK");
        let chunked =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\n[{\"I\r\n5\r\nd\":1}\r\n1\r\n]\r\n0\r\n\r\n";
        assert_eq!(parse_response(chunked).unwrap(), "[{\"Id\":1}]");
        let denied = b"HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\n\r\n{\"message\":\"forbidden\"}";
        let e = parse_response(denied).unwrap_err();
        assert!(e.contains("403") && e.contains("CONTAINERS=1") && e.contains("forbidden"), "{e}");
        assert!(parse_response(b"garbage").is_err());
        assert!(parse_response(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n").is_err());
    }

    #[test]
    fn container_list() {
        let json = r#"[{"Id":"abc","Names":["/jellyfin"],"Image":"jellyfin/jellyfin:latest","State":"running",
            "Status":"Up 2 hours (healthy)","Ports":[{"IP":"0.0.0.0","PrivatePort":8096,"PublicPort":8096,"Type":"tcp"},
            {"PrivatePort":1900,"Type":"udp"}],"Labels":{"yavka.enable":"true","yavka.group":"Media"},"Mounts":[]}]"#;
        let c: Vec<RawContainer> = serde_json::from_str(json).unwrap();
        assert_eq!(c[0].names, ["/jellyfin"]);
        assert_eq!(c[0].ports[0].public_port, Some(8096));
        assert_eq!(c[0].ports[1].public_port, None);
        assert_eq!(c[0].labels.as_ref().unwrap()["yavka.group"], "Media");
        let none: Vec<RawContainer> = serde_json::from_str(r#"[{"Id":"x","Labels":null}]"#).unwrap();
        assert!(none[0].labels.is_none());
    }

    #[tokio::test]
    async fn talks_to_a_fake_docker_over_tcp() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            {
                let (mut s, _) = listener.accept().await.unwrap();
                let mut buf = vec![0u8; 4096];
                let n = s.read(&mut buf).await.unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                assert!(req.starts_with("GET /containers/json?all=1 HTTP/1.1\r\n"), "only this GET is sent: {req}");
                let body = "[]";
                let res = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                s.write_all(res.as_bytes()).await.unwrap();
            }
        });
        let ep = Endpoint::Tcp(addr.to_string());
        assert!(containers(&ep).await.unwrap().is_empty());
    }
}
