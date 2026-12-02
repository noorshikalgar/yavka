//! The icons a config may name: a curated set of Lucide icons (ISC licence)
//! that the web app bundles. The list lives in `icons.txt` so the web app's
//! tests can check that every name here exists in its icon set.

pub const LIST: &str = include_str!("../../icons.txt");

pub fn names() -> impl Iterator<Item = &'static str> {
    LIST.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

pub fn known(name: &str) -> bool {
    names().any(|n| n == name)
}

/// The closest known icon name, for "did you mean" hints.
pub fn closest(name: &str) -> Option<&'static str> {
    names().map(|n| (crate::lab::distance(name, n), n)).filter(|(d, _)| *d <= 3).min().map(|(_, n)| n)
}

/// A sensible icon from a service's name and address, when none is given.
pub fn guess(name: &str, url: &str) -> Option<&'static str> {
    const HINTS: &[(&[&str], &str)] = &[
        (&["proxmox", "pve", "esxi", "xcp", "hypervisor", "server"], "server"),
        (&["truenas", "unraid", "nas", "synology", "openmediavault", "omv", "minio", "storage"], "hard-drive"),
        (&["portainer", "docker", "dockge", "yacht", "container", "kubernetes", "k8s", "rancher"], "container"),
        (
            &["pihole", "pi-hole", "adguard", "blocky", "technitium", "crowdsec", "authelia", "authentik", "keycloak"],
            "shield",
        ),
        (&["jellyfin", "plex", "emby", "kodi", "stash"], "film"),
        (&["sonarr", "tautulli", "tvheadend"], "tv"),
        (&["radarr", "overseerr", "jellyseerr", "ombi"], "clapperboard"),
        (&["lidarr", "navidrome", "airsonic", "spotify", "music"], "music"),
        (&["readarr", "calibre", "kavita", "komga", "audiobookshelf", "library"], "library"),
        (
            &["prowlarr", "jackett", "qbittorrent", "transmission", "deluge", "sabnzbd", "nzbget", "download"],
            "cloud-download",
        ),
        (&["home assistant", "homeassistant", "hass", "openhab", "homebridge", "node-red", "nodered"], "house"),
        (&["grafana", "prometheus", "influx", "netdata", "glances", "beszel"], "chart-line"),
        (&["uptime", "kuma", "gatus", "healthcheck", "statping"], "activity"),
        (&["nextcloud", "owncloud", "seafile", "syncthing", "cloud"], "cloud"),
        (&["vaultwarden", "bitwarden", "vault", "passbolt", "keepass", "password"], "key-round"),
        (&["immich", "photoprism", "piwigo", "lychee", "photo"], "image"),
        (&["gitea", "forgejo", "gitlab", "github", "git"], "git-branch"),
        (&["paperless", "docs", "document", "wiki", "bookstack", "outline", "notes", "obsidian"], "file-text"),
        (&["router", "opnsense", "pfsense", "openwrt", "mikrotik", "gateway"], "router"),
        (&["unifi", "omada", "wifi", "access point"], "wifi"),
        (&["traefik", "nginx", "caddy", "proxy", "npm"], "network"),
        (&["mail", "mailcow", "stalwart", "roundcube", "smtp"], "mail"),
        (&["frigate", "zoneminder", "shinobi", "camera", "nvr", "scrypted"], "camera"),
        (&["ollama", "open-webui", "openwebui", "llm", "ai"], "bot"),
        (&["code-server", "vscode", "jupyter", "ide"], "code"),
        (&["guacamole", "ssh", "terminal", "shell", "webtop"], "square-terminal"),
        (&["mealie", "tandoor", "recipe", "grocy"], "notebook"),
        (&["firefly", "actual", "budget", "finance"], "wallet"),
        (&["freshrss", "miniflux", "rss"], "rss"),
        (&["mqtt", "zigbee", "z-wave", "zwave", "esphome"], "radio"),
    ];
    let hay = format!("{} {}", name.to_lowercase(), url.to_lowercase());
    // Short hints ("ai", "git", "nas") must be whole words: "plain" is not AI,
    // "digital" is not git. Longer ones may sit inside a word ("pihole.lan").
    let words: Vec<&str> = hay.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let hit = |hint: &str| {
        if hint.len() <= 3 { words.contains(&hint) } else { hay.contains(hint) }
    };
    HINTS.iter().find(|(hints, _)| hints.iter().any(|h| hit(h))).map(|(_, icon)| *icon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_clean() {
        let all: Vec<_> = names().collect();
        assert!(all.len() > 60);
        let mut sorted = all.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), all.len(), "no duplicates");
        assert!(all.iter().all(|n| n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')));
    }

    #[test]
    fn every_guess_is_a_known_icon() {
        for (name, url) in [("Proxmox", ""), ("x", "http://pihole.lan"), ("Home Assistant", ""), ("Vaultwarden", "")] {
            let g = guess(name, url).unwrap();
            assert!(known(g), "{g}");
        }
        assert_eq!(guess("Something Odd", "http://10.0.0.9"), None);
    }

    #[test]
    fn short_hints_are_whole_words() {
        assert_eq!(guess("Plain", "http://plain.lan"), None, "'ai' inside 'plain'");
        assert_eq!(guess("Digital frame", "http://frame.lan"), None, "'git' inside 'digital'");
        assert_eq!(guess("User guide", "http://guide.lan"), None, "'ide' inside 'guide'");
        assert_eq!(guess("Mail", "http://mail.lan"), Some("mail"));
        assert_eq!(guess("Local AI", "http://llm.lan"), Some("bot"));
        assert_eq!(guess("NAS", "http://nas.lan"), Some("hard-drive"));
        assert_eq!(guess("Ads", "http://pihole.lan/admin"), Some("shield"), "long hints still match inside words");
    }

    #[test]
    fn did_you_mean() {
        assert_eq!(closest("sever"), Some("server"));
        assert_eq!(closest("house-x"), Some("house"));
        assert_eq!(closest("completely-unrelated"), None);
    }
}
