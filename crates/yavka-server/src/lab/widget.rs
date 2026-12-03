//! The `widget:` key of a service: a few numbers from the app's own API,
//! shown on its tile.
//!
//! ```yaml
//! - name: Sonarr
//!   url: http://sonarr.lan:8989
//!   widget:
//!     type: sonarr
//!     key: ${SONARR_KEY}      # from the environment (or the file in SONARR_KEY_FILE)
//! ```
//!
//! Keys stay on the server: the browser only ever gets the numbers.

use std::fmt;
use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::check::parse_duration;

pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(30);
/// Home Assistant entities shown on one tile.
pub const MAX_ENTITIES: usize = 4;

/// Numbers from the app's own API on its tile.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WidgetDef {
    /// Which app: sonarr, radarr, jellyfin, pihole, adguard, portainer,
    /// uptimekuma, homeassistant, proxmox or truenas.
    #[serde(rename = "type")]
    pub kind: String,
    /// The app's address, when it is not the service's `url`.
    #[serde(default)]
    pub url: Option<String>,
    /// The API key or token. Write `${NAME}` to read it from the environment
    /// variable NAME, or from the file named in NAME_FILE (Docker secrets).
    #[serde(default)]
    pub key: Option<String>,
    /// AdGuard Home: the user name. `${NAME}` works here too.
    #[serde(default)]
    pub username: Option<String>,
    /// Pi-hole: the password or an app password (v5: the API token).
    /// AdGuard Home: the password. `${NAME}` works here too.
    #[serde(default)]
    pub password: Option<String>,
    /// Uptime Kuma: the slug of the status page to read.
    #[serde(default)]
    pub slug: Option<String>,
    /// Home Assistant: up to 4 entities to show, like `sensor.outside_temperature`.
    #[serde(default)]
    pub entities: Option<Vec<String>>,
    /// Check the app's TLS certificate. Off by default: homelabs use self-signed ones.
    #[serde(default)]
    pub verify_tls: Option<bool>,
    /// How often to read it: `30s`, `2m`. 10 seconds to 1 hour. Default 30s.
    #[serde(default)]
    pub interval: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Sonarr,
    Radarr,
    Jellyfin,
    Pihole,
    Adguard,
    Portainer,
    Uptimekuma,
    Homeassistant,
    Proxmox,
    Truenas,
}

/// The names a `type:` may use, and what they mean.
const NAMES: &[(&str, Kind)] = &[
    ("sonarr", Kind::Sonarr),
    ("radarr", Kind::Radarr),
    ("jellyfin", Kind::Jellyfin),
    ("pihole", Kind::Pihole),
    ("pi-hole", Kind::Pihole),
    ("adguard", Kind::Adguard),
    ("adguardhome", Kind::Adguard),
    ("adguard-home", Kind::Adguard),
    ("portainer", Kind::Portainer),
    ("uptimekuma", Kind::Uptimekuma),
    ("uptime-kuma", Kind::Uptimekuma),
    ("homeassistant", Kind::Homeassistant),
    ("home-assistant", Kind::Homeassistant),
    ("hass", Kind::Homeassistant),
    ("proxmox", Kind::Proxmox),
    ("pve", Kind::Proxmox),
    ("truenas", Kind::Truenas),
];

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
        let s = s.trim().to_ascii_lowercase().replace(['_', ' '], "-");
        NAMES.iter().find(|(n, _)| *n == s).map(|(_, k)| *k)
    }

    /// The app's own name, for messages.
    pub fn title(self) -> &'static str {
        match self {
            Kind::Sonarr => "Sonarr",
            Kind::Radarr => "Radarr",
            Kind::Jellyfin => "Jellyfin",
            Kind::Pihole => "Pi-hole",
            Kind::Adguard => "AdGuard Home",
            Kind::Portainer => "Portainer",
            Kind::Uptimekuma => "Uptime Kuma",
            Kind::Homeassistant => "Home Assistant",
            Kind::Proxmox => "Proxmox",
            Kind::Truenas => "TrueNAS",
        }
    }

    fn key(self) -> Need {
        match self {
            Kind::Pihole | Kind::Adguard | Kind::Uptimekuma => Need::No,
            _ => Need::Yes,
        }
    }

    fn password(self) -> Need {
        match self {
            Kind::Pihole | Kind::Adguard => Need::Maybe,
            _ => Need::No,
        }
    }

    /// What the key looks like, for messages.
    fn key_hint(self) -> &'static str {
        match self {
            Kind::Sonarr | Kind::Radarr => "Settings, General, API Key",
            Kind::Jellyfin => "Dashboard, API Keys",
            Kind::Portainer => "My account, Access tokens",
            Kind::Homeassistant => "your profile, Security, Long-lived access tokens",
            Kind::Proxmox => "an API token, written as user@pam!name=secret",
            Kind::Truenas => "API Keys in the top-right menu",
            _ => "",
        }
    }
}

#[derive(PartialEq)]
enum Need {
    Yes,
    Maybe,
    No,
}

/// A secret from the config: written in it, or the name of an environment variable.
#[derive(Clone, PartialEq, Eq)]
pub enum Secret {
    Literal(String),
    Env(String),
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Secret::Literal(_) => f.write_str("Secret(…)"),
            Secret::Env(n) => write!(f, "Secret(${{{n}}})"),
        }
    }
}

impl Secret {
    fn parse(raw: &str) -> Result<Secret, String> {
        let t = raw.trim();
        if let Some(name) = t.strip_prefix("${").and_then(|r| r.strip_suffix('}')) {
            let ok = !name.is_empty()
                && name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            return if ok {
                Ok(Secret::Env(name.to_string()))
            } else {
                Err(format!("`{t}` is not an environment variable name: letters, digits and _ only."))
            };
        }
        if t.contains("${") {
            return Err("Write the whole value as `${NAME}`; it cannot be mixed with other text.".into());
        }
        Ok(Secret::Literal(t.to_string()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WidgetSpec {
    pub kind: Kind,
    /// The app's address, without a trailing slash.
    pub url: String,
    pub key: Option<Secret>,
    pub username: Option<Secret>,
    pub password: Option<Secret>,
    pub slug: Option<String>,
    pub entities: Vec<String>,
    pub verify_tls: bool,
    pub interval: Duration,
}

/// Checks a `widget:` block. `url` is the service's address. Returns the
/// spec and warnings, or what is wrong.
pub fn spec(def: &WidgetDef, url: &str) -> Result<(WidgetSpec, Vec<String>), String> {
    let kind = Kind::parse(&def.kind).ok_or_else(|| {
        format!(
            "Yavka has no widget for \"{}\". It knows sonarr, radarr, jellyfin, pihole, adguard, portainer, uptimekuma, homeassistant, proxmox and truenas.",
            def.kind.trim()
        )
    })?;
    let app = kind.title();
    let mut warnings = vec![];

    let base = def.url.as_deref().map(str::trim).filter(|u| !u.is_empty()).unwrap_or(url);
    let parsed = url::Url::parse(base).map_err(|_| format!("`url` is not an address: {base}"))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(format!("`url` must start with http:// or https://, like http://{}.lan", kind_slug(kind)));
    }
    let mut url = base.trim_end_matches('/').to_string();
    // Pi-hole's own link is usually http://pi.hole/admin; its API is at the root.
    if kind == Kind::Pihole
        && let Some(root) = url.strip_suffix("/admin")
    {
        url = root.to_string();
    }

    let secret = |field: &str, raw: &Option<String>, warnings: &mut Vec<String>| -> Result<Option<Secret>, String> {
        let Some(raw) = raw.as_deref().map(str::trim).filter(|r| !r.is_empty()) else { return Ok(None) };
        let s = Secret::parse(raw).map_err(|e| format!("`{field}`: {e}"))?;
        if matches!(s, Secret::Literal(_)) {
            warnings.push(format!(
                "The {app} {field} is written in the config file, where anyone who can read the file sees it. Put it in an environment variable and write `{field}: ${{{}_{}}}`.",
                kind_slug(kind).to_uppercase(),
                field.to_uppercase()
            ));
        }
        Ok(Some(s))
    };
    let key = secret("key", &def.key, &mut warnings)?;
    let password = secret("password", &def.password, &mut warnings)?;
    // A user name is no secret, so one written in the file is fine; `${NAME}`
    // is read from the environment like a key.
    let username = match def.username.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
        Some(raw) => Some(Secret::parse(raw).map_err(|e| format!("`username`: {e}"))?),
        None => None,
    };
    let slug = def.slug.as_deref().map(str::trim).filter(|u| !u.is_empty()).map(str::to_string);
    let entities: Vec<String> =
        def.entities.iter().flatten().map(|e| e.trim().to_string()).filter(|e| !e.is_empty()).collect();

    match kind.key() {
        Need::Yes if key.is_none() => {
            return Err(format!("A {app} widget needs `key` ({}).", kind.key_hint()));
        }
        Need::No if key.is_some() => {
            return Err(match kind {
                Kind::Pihole => {
                    "Pi-hole takes `password` (its password, an app password, or the v5 API token), not `key`.".into()
                }
                Kind::Adguard => "AdGuard Home takes `username` and `password`, not `key`.".into(),
                _ => format!("A {app} widget takes no `key`."),
            });
        }
        _ => {}
    }
    if kind.password() == Need::No && password.is_some() {
        return Err(format!("A {app} widget takes no `password`; it uses `key`."));
    }
    if kind == Kind::Adguard && username.is_some() != password.is_some() {
        return Err("AdGuard Home needs both `username` and `password`, or neither.".into());
    }
    if kind != Kind::Adguard && username.is_some() {
        return Err(format!("`username` is for AdGuard Home; a {app} widget takes no user name."));
    }
    match (kind, &slug) {
        (Kind::Uptimekuma, None) => {
            return Err(
                "An Uptime Kuma widget needs `slug`: the status page to read (the end of its address, /status/<slug>)."
                    .into(),
            );
        }
        (Kind::Uptimekuma, Some(s)) if !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') => {
            return Err(format!("`slug` \"{s}\" is not a status page slug: letters, digits and dashes only."));
        }
        (k, Some(_)) if k != Kind::Uptimekuma => return Err("`slug` is for Uptime Kuma widgets.".into()),
        _ => {}
    }
    if kind != Kind::Homeassistant && !entities.is_empty() {
        return Err("`entities` is for Home Assistant widgets.".into());
    }
    if entities.len() > MAX_ENTITIES {
        return Err(format!("Up to {MAX_ENTITIES} entities fit on a tile; there are {}.", entities.len()));
    }
    if let Some(bad) = entities.iter().find(|e| {
        let mut p = e.splitn(2, '.');
        let ok = |s: Option<&str>| {
            s.is_some_and(|s| {
                !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            })
        };
        !(ok(p.next()) && ok(p.next()))
    }) {
        return Err(format!("\"{bad}\" is not an entity id. They look like sensor.outside_temperature."));
    }
    let interval = match def.interval.as_deref() {
        None => DEFAULT_INTERVAL,
        Some(raw) => match parse_duration(raw) {
            Some(d) if (10..=3600).contains(&d.as_secs()) => d,
            _ => return Err(format!("`interval` \"{raw}\" must be 10s to 1h, like 30s or 2m.")),
        },
    };
    let spec = WidgetSpec {
        kind,
        url,
        key,
        username,
        password,
        slug,
        entities,
        verify_tls: def.verify_tls.unwrap_or(false),
        interval,
    };
    Ok((spec, warnings))
}

fn kind_slug(k: Kind) -> &'static str {
    match k {
        Kind::Sonarr => "sonarr",
        Kind::Radarr => "radarr",
        Kind::Jellyfin => "jellyfin",
        Kind::Pihole => "pihole",
        Kind::Adguard => "adguard",
        Kind::Portainer => "portainer",
        Kind::Uptimekuma => "kuma",
        Kind::Homeassistant => "hass",
        Kind::Proxmox => "pve",
        Kind::Truenas => "truenas",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(yaml: &str) -> WidgetDef {
        serde_saphyr::from_str(yaml).unwrap()
    }

    #[test]
    fn a_sonarr_widget() {
        let (s, w) = spec(&def("type: Sonarr\nkey: ${SONARR_KEY}\n"), "http://sonarr.lan:8989/").unwrap();
        assert_eq!(s.kind, Kind::Sonarr);
        assert_eq!(s.url, "http://sonarr.lan:8989");
        assert_eq!(s.key, Some(Secret::Env("SONARR_KEY".into())));
        assert_eq!(s.interval, DEFAULT_INTERVAL);
        assert!(w.is_empty());
    }

    #[test]
    fn an_adguard_user_name_from_the_file_or_the_environment() {
        let (s, w) = spec(&def("type: adguard\nusername: admin\npassword: ${AG_PASS}\n"), "http://ag.lan").unwrap();
        assert_eq!(s.username, Some(Secret::Literal("admin".into())));
        assert!(w.is_empty(), "a user name in the file is no warning: {w:?}");
        let (s, w) =
            spec(&def("type: adguard\nusername: ${AG_USER}\npassword: ${AG_PASS}\n"), "http://ag.lan").unwrap();
        assert_eq!(s.username, Some(Secret::Env("AG_USER".into())));
        assert!(w.is_empty());
    }

    #[test]
    fn keys_in_the_file_are_a_warning_and_never_printed() {
        let (s, w) = spec(&def("type: radarr\nkey: abc123\n"), "http://r.lan").unwrap();
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("${RADARR_KEY}"), "{}", w[0]);
        assert!(!format!("{s:?}").contains("abc123"), "Debug output hides the key");
    }

    #[test]
    fn what_each_kind_needs() {
        let err = |y: &str| spec(&def(y), "http://a.lan").unwrap_err();
        assert!(err("type: plex\n").contains("no widget for \"plex\""));
        assert!(err("type: jellyfin\n").contains("needs `key`"));
        assert!(err("type: pihole\nkey: x\n").contains("takes `password`"));
        assert!(err("type: adguard\nusername: a\n").contains("both"));
        assert!(err("type: adguard\nusername: x-${U}\npassword: ${P}\n").contains("`username`: Write the whole value"));
        assert!(err("type: uptimekuma\n").contains("needs `slug`"));
        assert!(err("type: sonarr\nkey: ${K}\nslug: x\n").contains("Uptime Kuma"));
        assert!(err("type: homeassistant\nkey: ${K}\nentities: [a, b, c, d, e]\n").contains("Up to 4"));
        assert!(err("type: homeassistant\nkey: ${K}\nentities: [Living Room]\n").contains("not an entity id"));
        assert!(err("type: sonarr\nkey: ${1X}\n").contains("not an environment variable"));
        assert!(err("type: sonarr\nkey: pre-${X}\n").contains("whole value"));
        assert!(err("type: sonarr\nkey: ${K}\ninterval: 2s\n").contains("10s to 1h"));
        assert!(err("type: sonarr\nkey: ${K}\nurl: ftp://x\n").contains("http://"));
        assert!(spec(&def("type: pihole\n"), "http://pi.hole/admin/").unwrap().0.url == "http://pi.hole");
        assert!(spec(&def("type: uptime-kuma\nslug: home\n"), "http://k.lan").is_ok());
        assert!(spec(&def("type: hass\nkey: ${K}\nentities: [sensor.outside_temperature]\n"), "http://h.lan").is_ok());
    }
}
