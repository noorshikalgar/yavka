//! The `check:` key of a service: how Yavka tells whether it is up.
//!
//! ```yaml
//! check: false                      # no checks
//! check: http://nas.lan/api/health  # check this address instead of `url`
//! check:                            # all the options
//!   type: http                      # or tcp, or container
//!   url: http://nas.lan/health      # tcp: host:port
//!   container: jellyfin             # type container: is it running? (needs YAVKA_DOCKER)
//!   expect: [200-399, 401]          # status codes that mean "up"
//!   keyword: "ok"                   # must appear in the answer
//!   interval: 30s                   # 10s to 1h
//!   timeout: 5s                     # 1s to 30s
//!   verify_tls: true                # off by default: homelabs use self-signed certificates
//! ```

use std::time::Duration;

use schemars::JsonSchema;
use serde::Deserialize;

pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(30);
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

/// How Yavka checks the service. Left out: an HTTP check of `url`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum CheckDef {
    /// `false` turns checks off; `true` is the default check.
    Switch(bool),
    /// Another address to check, such as a /health endpoint.
    Url(String),
    /// All the options.
    Full(CheckFull),
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckFull {
    /// `http` (default), `tcp`, or `container` (Docker says it is running
    /// and healthy; needs YAVKA_DOCKER).
    #[serde(default, rename = "type")]
    pub kind: Option<CheckKind>,
    /// For `type: container`: the container's name.
    #[serde(default)]
    pub container: Option<String>,
    /// What to check. HTTP: an address (default: the service's url). TCP: host:port.
    #[serde(default)]
    pub url: Option<String>,
    /// HTTP status codes that mean "up": numbers or ranges like `200-399`.
    /// Default: 200-399, 401 and 403 (it answered, so it is up).
    #[serde(default)]
    pub expect: Option<Vec<Expect>>,
    /// Text that must appear in the answer (first 256 KB).
    #[serde(default)]
    pub keyword: Option<String>,
    /// How often: `30s`, `2m`, `1h`. 10 seconds to 1 hour. Default 30s.
    #[serde(default)]
    pub interval: Option<String>,
    /// How long to wait for an answer: 1 to 30 seconds. Default 5s.
    #[serde(default)]
    pub timeout: Option<String>,
    /// Check the TLS certificate too. Off by default, since homelabs often
    /// use self-signed certificates and a check sends no secrets.
    #[serde(default)]
    pub verify_tls: Option<bool>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CheckKind {
    Http,
    Tcp,
    Container,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Expect {
    Code(u16),
    Range(String),
}

/// A validated check, ready to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckSpec {
    pub probe: Probe,
    pub interval: Duration,
    pub timeout: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    Http {
        url: String,
        expect: Vec<(u16, u16)>,
        keyword: Option<String>,
        verify_tls: bool,
    },
    Tcp {
        host: String,
        port: u16,
    },
    /// Docker's view of a container: running, and healthy if it has a health check.
    Container {
        name: String,
    },
}

impl Probe {
    /// What is being checked, for people: `media.lan:8096`.
    pub fn target(&self) -> String {
        match self {
            Probe::Http { url, .. } => url::Url::parse(url)
                .ok()
                .and_then(|u| u.host_str().map(|h| u.port().map_or(h.to_string(), |p| format!("{h}:{p}"))))
                .unwrap_or_else(|| url.clone()),
            Probe::Tcp { host, port } => format!("{host}:{port}"),
            Probe::Container { name } => format!("container {name}"),
        }
    }
}

pub fn default_expect() -> Vec<(u16, u16)> {
    vec![(200, 399), (401, 401), (403, 403)]
}

/// `30s`, `2m`, `1h`, or a plain number of seconds.
pub fn parse_duration(s: &str) -> Option<Duration> {
    let s = s.trim();
    let (num, unit) = s.find(|c: char| !c.is_ascii_digit()).map_or((s, ""), |i| s.split_at(i));
    let n: u64 = num.parse().ok()?;
    let secs = match unit.trim() {
        "" | "s" | "sec" | "secs" => n,
        "m" | "min" | "mins" => n.checked_mul(60)?,
        "h" | "hr" | "hrs" => n.checked_mul(3600)?,
        "ms" => return Some(Duration::from_millis(n)),
        _ => return None,
    };
    Some(Duration::from_secs(secs))
}

fn parse_expect(items: &[Expect]) -> Result<Vec<(u16, u16)>, String> {
    let mut out = vec![];
    for e in items {
        let (lo, hi) = match e {
            Expect::Code(c) => (*c, *c),
            Expect::Range(r) => {
                let r = r.trim().to_lowercase();
                if let Some(d) = r.strip_suffix("xx").and_then(|d| d.parse::<u16>().ok()) {
                    (d * 100, d * 100 + 99)
                } else if let Some((a, b)) = r.split_once('-') {
                    let a = a.trim().parse::<u16>().map_err(|_| format!("`{r}` is not a range like 200-399."))?;
                    let b = b.trim().parse::<u16>().map_err(|_| format!("`{r}` is not a range like 200-399."))?;
                    (a, b)
                } else {
                    let c =
                        r.parse::<u16>().map_err(|_| format!("`{r}` is not a status code or a range like 200-399."))?;
                    (c, c)
                }
            }
        };
        if !(100..=599).contains(&lo) || !(100..=599).contains(&hi) || lo > hi {
            return Err(format!("`{lo}-{hi}` is not a range of HTTP status codes (100 to 599)."));
        }
        out.push((lo, hi));
    }
    if out.is_empty() {
        return Err("`expect` is empty; leave it out for the default (200-399, 401, 403).".into());
    }
    Ok(out)
}

fn http_url(raw: &str) -> Result<String, String> {
    let u = url::Url::parse(raw.trim()).map_err(|_| format!("The check address `{raw}` is not a valid URL."))?;
    if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none_or(str::is_empty) {
        return Err(format!("The check address `{raw}` must be an http:// or https:// address."));
    }
    if !u.username().is_empty() || u.password().is_some() {
        return Err("The check address has a user name or password in it; remove it.".into());
    }
    Ok(u.to_string())
}

fn tcp_target(raw: &str) -> Result<(String, u16), String> {
    let s = raw.trim().trim_start_matches("tcp://").trim_end_matches('/');
    let (host, port) =
        s.rsplit_once(':').ok_or_else(|| format!("A TCP check needs host:port, e.g. nas.lan:22; got `{raw}`."))?;
    let port: u16 = port.parse().map_err(|_| format!("`{port}` is not a port number (1 to 65535)."))?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() || port == 0 || host.contains(['/', ' ', '@']) {
        return Err(format!("A TCP check needs host:port, e.g. nas.lan:22; got `{raw}`."));
    }
    Ok((host.to_string(), port))
}

/// A Docker container name: letters, digits, `_`, `.` and `-`.
pub fn container_name(raw: &str) -> Result<String, String> {
    let n = raw.trim().trim_start_matches('/');
    let ok = !n.is_empty()
        && n.len() <= 128
        && n.starts_with(|c: char| c.is_ascii_alphanumeric())
        && n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
    if ok { Ok(n.to_string()) } else { Err(format!("`{raw}` is not a container name like jellyfin.")) }
}

/// A container check with the usual timing.
pub fn container_check(name: &str) -> Result<CheckSpec, String> {
    Ok(CheckSpec {
        probe: Probe::Container { name: container_name(name)? },
        interval: DEFAULT_INTERVAL,
        timeout: DEFAULT_TIMEOUT,
    })
}

/// Turns the config into a check, given the service's own (already valid) url.
/// `Ok(None)` means: not checked.
pub fn spec(def: Option<&CheckDef>, service_url: &str) -> Result<Option<CheckSpec>, String> {
    let http = |url: String| Probe::Http { url, expect: default_expect(), keyword: None, verify_tls: false };
    let full = match def {
        None | Some(CheckDef::Switch(true)) => {
            return Ok(Some(CheckSpec {
                probe: http(service_url.to_string()),
                interval: DEFAULT_INTERVAL,
                timeout: DEFAULT_TIMEOUT,
            }));
        }
        Some(CheckDef::Switch(false)) => return Ok(None),
        Some(CheckDef::Url(u)) => {
            return Ok(Some(CheckSpec {
                probe: http(http_url(u)?),
                interval: DEFAULT_INTERVAL,
                timeout: DEFAULT_TIMEOUT,
            }));
        }
        Some(CheckDef::Full(f)) => f,
    };
    let interval = match &full.interval {
        None => DEFAULT_INTERVAL,
        Some(s) => parse_duration(s).ok_or_else(|| format!("`interval: {s}` is not a duration like 30s, 2m or 1h."))?,
    };
    if interval < Duration::from_secs(10) || interval > Duration::from_secs(3600) {
        return Err("`interval` must be between 10s and 1h.".into());
    }
    let timeout = match &full.timeout {
        None => DEFAULT_TIMEOUT.min(interval),
        Some(s) => parse_duration(s).ok_or_else(|| format!("`timeout: {s}` is not a duration like 5s."))?,
    };
    if timeout < Duration::from_secs(1) || timeout > Duration::from_secs(30) || timeout > interval {
        return Err("`timeout` must be between 1s and 30s, and not longer than the interval.".into());
    }
    let kind = full.kind.unwrap_or(CheckKind::Http);
    if full.container.is_some() && kind != CheckKind::Container {
        return Err("`container` goes with `type: container`.".into());
    }
    let probe = match kind {
        CheckKind::Container => {
            if full.url.is_some() || full.expect.is_some() || full.keyword.is_some() || full.verify_tls.is_some() {
                return Err("A container check takes only `container`, `interval` and `timeout`.".into());
            }
            let raw = full.container.as_deref().ok_or("A container check needs `container: <name>`.")?;
            Probe::Container { name: container_name(raw)? }
        }
        CheckKind::Http => {
            let url = match &full.url {
                Some(u) => http_url(u)?,
                None => service_url.to_string(),
            };
            let expect = match &full.expect {
                Some(e) => parse_expect(e)?,
                None => default_expect(),
            };
            let keyword = full.keyword.as_deref().map(str::trim).filter(|k| !k.is_empty()).map(str::to_string);
            if keyword.as_ref().is_some_and(|k| k.len() > 200) {
                return Err("`keyword` is over 200 characters.".into());
            }
            Probe::Http { url, expect, keyword, verify_tls: full.verify_tls.unwrap_or(false) }
        }
        CheckKind::Tcp => {
            if full.expect.is_some() || full.keyword.is_some() || full.verify_tls.is_some() {
                return Err("`expect`, `keyword` and `verify_tls` are for HTTP checks, not TCP.".into());
            }
            let raw = full.url.as_deref().ok_or("A TCP check needs `url: host:port`, e.g. nas.lan:22.")?;
            let (host, port) = tcp_target(raw)?;
            Probe::Tcp { host, port }
        }
    };
    Ok(Some(CheckSpec { probe, interval, timeout }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full(yaml: &str) -> CheckDef {
        serde_saphyr::from_str(yaml).unwrap()
    }

    #[test]
    fn defaults() {
        let s = spec(None, "http://a.lan/").unwrap().unwrap();
        assert_eq!(s.interval, DEFAULT_INTERVAL);
        assert_eq!(
            s.probe,
            Probe::Http { url: "http://a.lan/".into(), expect: default_expect(), keyword: None, verify_tls: false }
        );
        assert!(spec(Some(&CheckDef::Switch(false)), "http://a.lan/").unwrap().is_none());
        assert!(spec(Some(&CheckDef::Switch(true)), "http://a.lan/").unwrap().is_some());
        let s = spec(Some(&CheckDef::Url("http://a.lan/health".into())), "http://a.lan/").unwrap().unwrap();
        assert!(matches!(s.probe, Probe::Http { ref url, .. } if url == "http://a.lan/health"));
    }

    #[test]
    fn full_http() {
        let d = full(
            "url: https://nas.lan/api\nexpect: [200, '300-302', 4xx]\nkeyword: ok\ninterval: 2m\ntimeout: 10s\nverify_tls: true\n",
        );
        let s = spec(Some(&d), "http://x/").unwrap().unwrap();
        assert_eq!(s.interval, Duration::from_secs(120));
        assert_eq!(s.timeout, Duration::from_secs(10));
        assert_eq!(
            s.probe,
            Probe::Http {
                url: "https://nas.lan/api".into(),
                expect: vec![(200, 200), (300, 302), (400, 499)],
                keyword: Some("ok".into()),
                verify_tls: true
            }
        );
    }

    #[test]
    fn tcp() {
        let s = spec(Some(&full("type: tcp\nurl: nas.lan:22\n")), "http://x/").unwrap().unwrap();
        assert_eq!(s.probe, Probe::Tcp { host: "nas.lan".into(), port: 22 });
        assert_eq!(s.probe.target(), "nas.lan:22");
        let s = spec(Some(&full("type: tcp\nurl: 'tcp://[::1]:5432'\n")), "http://x/").unwrap().unwrap();
        assert_eq!(s.probe, Probe::Tcp { host: "::1".into(), port: 5432 });
        for bad in [
            "type: tcp\n",
            "type: tcp\nurl: nas.lan\n",
            "type: tcp\nurl: 'nas.lan:99999'\n",
            "type: tcp\nurl: 'a:22'\nkeyword: x\n",
        ] {
            assert!(spec(Some(&full(bad)), "http://x/").is_err(), "{bad}");
        }
    }

    #[test]
    fn limits_and_mistakes() {
        for bad in [
            "interval: 5s\n",
            "interval: 2h\n",
            "interval: soon\n",
            "timeout: 31s\n",
            "interval: 10s\ntimeout: 20s\n",
            "expect: []\n",
            "expect: [700]\n",
            "expect: ['399-200']\n",
            "url: ftp://x\n",
            "url: 'http://u:p@x'\n",
        ] {
            assert!(spec(Some(&full(bad)), "http://x/").is_err(), "{bad}");
        }
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("45"), Some(Duration::from_secs(45)));
        assert_eq!(parse_duration("2m"), Some(Duration::from_secs(120)));
        assert_eq!(parse_duration("1h"), Some(Duration::from_secs(3600)));
        assert_eq!(parse_duration("500ms"), Some(Duration::from_millis(500)));
        assert_eq!(parse_duration("1d"), None);
        assert_eq!(parse_duration(""), None);
    }

    #[test]
    fn targets() {
        let p = Probe::Http { url: "https://pve.lan:8006/".into(), expect: vec![], keyword: None, verify_tls: false };
        assert_eq!(p.target(), "pve.lan:8006");
    }
}
