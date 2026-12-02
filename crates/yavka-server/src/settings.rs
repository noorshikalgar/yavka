//! Settings that come from the environment. The lab itself (services,
//! bookmarks) is configured in `config.yml` in the config folder.

use std::net::SocketAddr;
use std::path::PathBuf;

/// The default port. Chosen to stay clear of the usual homelab ports.
pub const DEFAULT_PORT: u16 = 8470;

/// When the session cookie gets the `Secure` flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookieSecure {
    /// Only when a reverse proxy says the request came in over HTTPS
    /// (`X-Forwarded-Proto: https`). A forged header can only make the cookie
    /// stricter, never weaker.
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone)]
pub struct Settings {
    /// Address to listen on. `YAVKA_BIND`, default `0.0.0.0:8470`.
    pub bind: SocketAddr,
    /// Where Yavka keeps its database. `YAVKA_DATA_DIR`; `/data` in Docker,
    /// otherwise `$XDG_DATA_HOME/yavka` (`~/.local/share/yavka`).
    pub data_dir: PathBuf,
    /// The built web app. `YAVKA_WEB_DIR`. When unset, only the API is served.
    pub web_dir: Option<PathBuf>,
    /// The folder with `config.yml` (and any files it includes).
    /// `YAVKA_CONFIG_DIR`; `/config` in Docker, otherwise
    /// `$XDG_CONFIG_HOME/yavka` (`~/.config/yavka`).
    pub config_dir: PathBuf,
    /// Extra host names Yavka answers to, besides IP addresses, `localhost`,
    /// single-word names and local-only domains. `YAVKA_ALLOWED_HOSTS`,
    /// comma-separated, `*.example.com` allowed, `*` turns the check off.
    pub allowed_hosts: Vec<String>,
    /// A fixed first-run setup code. `YAVKA_SETUP_CODE`. When unset, Yavka
    /// makes one up and prints it in its log.
    pub setup_code: Option<String>,
    /// `YAVKA_COOKIE_SECURE`: `auto` (default), `true` or `false`.
    pub cookie_secure: CookieSecure,
    /// Where to read the host's /proc and /sys. `YAVKA_HOST_PROC` (e.g.
    /// `/host/proc` with the host's /proc mounted there) and `YAVKA_HOST_SYS`.
    pub host_proc: PathBuf,
    pub host_sys: PathBuf,
    /// Where to read containers from, for tiles from Docker labels.
    /// `YAVKA_DOCKER`: `unix:///var/run/docker.sock` or `tcp://socket-proxy:2375`.
    /// Off when unset.
    pub docker: Option<crate::docker::client::Endpoint>,
}

impl Settings {
    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Reads settings through `get`, so tests can pass their own values.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let bind = match get("YAVKA_BIND") {
            Some(v) => {
                v.trim().parse().map_err(|_| anyhow::anyhow!("YAVKA_BIND must look like 0.0.0.0:8470, got {v:?}"))?
            }
            None => SocketAddr::from(([0, 0, 0, 0], DEFAULT_PORT)),
        };
        let dir = |key: &str| get(key).filter(|v| !v.trim().is_empty()).map(PathBuf::from);
        let data_dir =
            dir("YAVKA_DATA_DIR").unwrap_or_else(|| default_dir(&get, "XDG_DATA_HOME", ".local/share", "LOCALAPPDATA"));
        let web_dir = get("YAVKA_WEB_DIR").filter(|v| !v.trim().is_empty()).map(PathBuf::from);
        let config_dir =
            dir("YAVKA_CONFIG_DIR").unwrap_or_else(|| default_dir(&get, "XDG_CONFIG_HOME", ".config", "APPDATA"));
        let allowed_hosts = get("YAVKA_ALLOWED_HOSTS")
            .map(|v| v.split(',').map(|h| h.trim().to_ascii_lowercase()).filter(|h| !h.is_empty()).collect())
            .unwrap_or_default();
        let setup_code = match get("YAVKA_SETUP_CODE").map(|c| c.trim().to_string()).filter(|c| !c.is_empty()) {
            Some(c) if normalize_code(&c).len() < 8 => {
                anyhow::bail!("YAVKA_SETUP_CODE must have at least 8 letters or digits")
            }
            other => other,
        };
        let cookie_secure = match get("YAVKA_COOKIE_SECURE").map(|v| v.trim().to_ascii_lowercase()).as_deref() {
            None | Some("" | "auto") => CookieSecure::Auto,
            Some("true" | "1" | "yes") => CookieSecure::Always,
            Some("false" | "0" | "no") => CookieSecure::Never,
            Some(v) => anyhow::bail!("YAVKA_COOKIE_SECURE must be auto, true or false, got {v:?}"),
        };
        let host_proc = dir("YAVKA_HOST_PROC").unwrap_or_else(|| PathBuf::from("/proc"));
        let host_sys = dir("YAVKA_HOST_SYS").unwrap_or_else(|| PathBuf::from("/sys"));
        let docker = match get("YAVKA_DOCKER").map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
            None => None,
            Some(v) if matches!(v.to_ascii_lowercase().as_str(), "false" | "off" | "no" | "0") => None,
            Some(v) => Some(crate::docker::client::Endpoint::parse(&v).map_err(|e| anyhow::anyhow!(e))?),
        };
        Ok(Self {
            bind,
            data_dir,
            web_dir,
            config_dir,
            allowed_hosts,
            setup_code,
            cookie_secure,
            host_proc,
            host_sys,
            docker,
        })
    }
}

/// The usual place for a program's files when it runs outside Docker:
/// `$XDG_*_HOME/yavka`, else `~/<fallback>/yavka`, else (Windows)
/// `%APPDATA%\yavka`, else `./yavka` next to where it was started.
fn default_dir(get: &impl Fn(&str) -> Option<String>, xdg: &str, home_rel: &str, windows: &str) -> PathBuf {
    let some = |k: &str| get(k).filter(|v| !v.trim().is_empty()).map(PathBuf::from);
    if let Some(p) = some(xdg) {
        return p.join("yavka");
    }
    if cfg!(windows)
        && let Some(p) = some(windows)
    {
        return p.join("yavka");
    }
    if let Some(home) = some("HOME") {
        return home.join(home_rel).join("yavka");
    }
    PathBuf::from("yavka")
}

/// Setup codes ignore case, spaces and dashes, so `ab12-cd34` = `AB12CD34`.
pub fn normalize_code(code: &str) -> String {
    code.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn with(pairs: &[(&str, &str)]) -> anyhow::Result<Settings> {
        let map: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Settings::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn defaults() {
        let c = with(&[]).unwrap();
        assert_eq!(c.bind.port(), DEFAULT_PORT);
        assert_eq!(c.data_dir, PathBuf::from("yavka"));
        assert_eq!(c.config_dir, PathBuf::from("yavka"));
        assert!(c.web_dir.is_none());
        assert!(c.allowed_hosts.is_empty());
        assert!(c.setup_code.is_none());
        assert_eq!(c.cookie_secure, CookieSecure::Auto);
        assert!(c.docker.is_none());
    }

    #[test]
    fn docker_endpoint() {
        use crate::docker::client::Endpoint;
        let c = with(&[("YAVKA_DOCKER", "unix:///var/run/docker.sock")]).unwrap();
        assert_eq!(c.docker, Some(Endpoint::Unix("/var/run/docker.sock".into())));
        assert!(with(&[("YAVKA_DOCKER", "off")]).unwrap().docker.is_none());
        let err = with(&[("YAVKA_DOCKER", "docker.sock")]).unwrap_err().to_string();
        assert!(err.contains("YAVKA_DOCKER"), "{err}");
    }

    #[test]
    fn reads_values() {
        let c = with(&[
            ("YAVKA_BIND", "127.0.0.1:9000"),
            ("YAVKA_DATA_DIR", "/data"),
            ("YAVKA_WEB_DIR", "/app/web"),
            ("YAVKA_ALLOWED_HOSTS", " Yavka.Example.com, *.lab.example.org ,,"),
            ("YAVKA_SETUP_CODE", "abcd-1234"),
            ("YAVKA_COOKIE_SECURE", "true"),
        ])
        .unwrap();
        assert_eq!(c.bind, "127.0.0.1:9000".parse().unwrap());
        assert_eq!(c.data_dir, PathBuf::from("/data"));
        assert_eq!(c.web_dir, Some(PathBuf::from("/app/web")));
        assert_eq!(c.allowed_hosts, vec!["yavka.example.com", "*.lab.example.org"]);
        assert_eq!(c.setup_code.as_deref(), Some("abcd-1234"));
        assert_eq!(c.cookie_secure, CookieSecure::Always);
    }

    #[test]
    fn empty_web_dir_means_api_only() {
        assert!(with(&[("YAVKA_WEB_DIR", "  ")]).unwrap().web_dir.is_none());
    }

    #[test]
    fn bad_values_are_clear_errors() {
        let err = with(&[("YAVKA_BIND", "localhost")]).unwrap_err().to_string();
        assert!(err.contains("YAVKA_BIND"), "{err}");
        let err = with(&[("YAVKA_SETUP_CODE", "ab-12")]).unwrap_err().to_string();
        assert!(err.contains("YAVKA_SETUP_CODE"), "{err}");
        let err = with(&[("YAVKA_COOKIE_SECURE", "maybe")]).unwrap_err().to_string();
        assert!(err.contains("YAVKA_COOKIE_SECURE"), "{err}");
    }

    #[test]
    fn codes_ignore_case_and_dashes() {
        assert_eq!(normalize_code(" ab12-cd34 "), "AB12CD34");
    }
}
