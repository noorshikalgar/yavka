//! Settings that come from the environment. The lab itself (services,
//! bookmarks) is configured in `yavka.yaml` from Phase 2 on.

use std::net::SocketAddr;
use std::path::PathBuf;

/// The default port. Chosen to stay clear of the usual homelab ports.
pub const DEFAULT_PORT: u16 = 8470;

#[derive(Debug, Clone)]
pub struct Config {
    /// Address to listen on. `YAVKA_BIND`, default `0.0.0.0:8470`.
    pub bind: SocketAddr,
    /// Where Yavka keeps its config file and database. `YAVKA_DATA_DIR`, default `./data`.
    pub data_dir: PathBuf,
    /// The built web app. `YAVKA_WEB_DIR`. When unset, only the API is served.
    pub web_dir: Option<PathBuf>,
}

impl Config {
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
        let data_dir = get("YAVKA_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("data"));
        let web_dir = get("YAVKA_WEB_DIR").filter(|v| !v.trim().is_empty()).map(PathBuf::from);
        Ok(Self { bind, data_dir, web_dir })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn with(pairs: &[(&str, &str)]) -> anyhow::Result<Config> {
        let map: HashMap<String, String> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Config::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn defaults() {
        let c = with(&[]).unwrap();
        assert_eq!(c.bind.port(), DEFAULT_PORT);
        assert_eq!(c.data_dir, PathBuf::from("data"));
        assert!(c.web_dir.is_none());
    }

    #[test]
    fn reads_values() {
        let c = with(&[("YAVKA_BIND", "127.0.0.1:9000"), ("YAVKA_DATA_DIR", "/data"), ("YAVKA_WEB_DIR", "/app/web")])
            .unwrap();
        assert_eq!(c.bind, "127.0.0.1:9000".parse().unwrap());
        assert_eq!(c.data_dir, PathBuf::from("/data"));
        assert_eq!(c.web_dir, Some(PathBuf::from("/app/web")));
    }

    #[test]
    fn empty_web_dir_means_api_only() {
        assert!(with(&[("YAVKA_WEB_DIR", "  ")]).unwrap().web_dir.is_none());
    }

    #[test]
    fn bad_bind_is_a_clear_error() {
        let err = with(&[("YAVKA_BIND", "localhost")]).unwrap_err().to_string();
        assert!(err.contains("YAVKA_BIND"), "{err}");
    }
}
