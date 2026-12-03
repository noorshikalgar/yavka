//! From containers to tiles: `yavka.*` labels become services, and
//! containers without labels become suggestions.
//!
//! ```yaml
//! labels:
//!   yavka.enable: "true"           # make a tile ("false": never suggest it)
//!   yavka.name: Jellyfin           # default: the container name
//!   yavka.group: Media             # default: docker.group in config.yml, or "Containers"
//!   yavka.url: https://jf.lan      # default: docker.host (or the browser's host) and the published port
//!   yavka.port: "8096"             # which published port to link, when there are several
//!   yavka.icon: film
//!   yavka.description: Movies and shows
//!   yavka.tags: media, video
//!   yavka.check: container         # or false, true, an address, tcp://host:port
//! ```

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;

use super::client::RawContainer;
use crate::lab::check::{self, CheckDef, CheckFull, CheckKind};
use crate::lab::{self, Dashboard, DockerSpec, Group, Problem, Service, icons, slug};

/// A container as Yavka keeps it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Container {
    /// The short id (12 characters).
    pub id: String,
    pub name: String,
    pub image: String,
    /// running, exited, restarting, paused, created or dead.
    pub state: String,
    /// healthy, unhealthy or starting, when the image has a health check.
    pub health: Option<String>,
    /// Docker's own words: "Up 2 hours (healthy)".
    pub status: String,
    /// Published TCP ports.
    pub ports: Vec<Port>,
    /// Only the `yavka.*` labels.
    #[serde(skip)]
    pub labels: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Port {
    /// On the host.
    pub public: u16,
    /// Inside the container.
    pub private: u16,
}

impl Container {
    pub fn from_raw(r: RawContainer) -> Self {
        let name = r.names.iter().map(|n| n.trim_start_matches('/')).find(|n| !n.contains('/')).unwrap_or("");
        let name = if name.is_empty() { r.id.chars().take(12).collect() } else { name.to_string() };
        let mut ports: Vec<Port> = r
            .ports
            .iter()
            .filter(|p| p.kind.is_empty() || p.kind == "tcp")
            .filter_map(|p| p.public_port.filter(|&n| n > 0).map(|public| Port { public, private: p.private_port }))
            .collect();
        // The same port is listed once for IPv4 and once for IPv6.
        ports.sort();
        ports.dedup();
        let lower = r.status.to_ascii_lowercase();
        let health = if lower.contains("(unhealthy)") {
            Some("unhealthy")
        } else if lower.contains("(healthy)") {
            Some("healthy")
        } else if lower.contains("health: starting") {
            Some("starting")
        } else {
            None
        };
        let labels = r
            .labels
            .unwrap_or_default()
            .into_iter()
            .filter(|(k, _)| k.starts_with("yavka."))
            .map(|(k, v)| (k, v.chars().take(500).collect()))
            .collect();
        Self {
            id: r.id.chars().take(12).collect(),
            name,
            image: r.image.chars().take(200).collect(),
            state: r.state.to_ascii_lowercase(),
            health: health.map(str::to_string),
            status: r.status.chars().take(120).collect(),
            ports,
            labels,
        }
    }

    fn label(&self, key: &str) -> Option<&str> {
        self.labels.get(&format!("yavka.{key}")).map(|v| v.trim()).filter(|v| !v.is_empty())
    }

    /// `yavka.enable`: Some(true), Some(false), or None when not set.
    pub fn enabled(&self) -> Option<bool> {
        self.label("enable").map(|v| matches!(v.to_ascii_lowercase().as_str(), "true" | "yes" | "1" | "on"))
    }
}

/// What a labelled container adds to the dashboard. Leaves out the state,
/// so a container stopping does not count as a config change.
#[derive(Debug, Clone, PartialEq)]
pub struct Labelled {
    pub name: String,
    pub image: String,
    pub ports: Vec<Port>,
    pub labels: BTreeMap<String, String>,
}

impl From<&Container> for Labelled {
    fn from(c: &Container) -> Self {
        Self { name: c.name.clone(), image: c.image.clone(), ports: c.ports.clone(), labels: c.labels.clone() }
    }
}

/// What the store merges into the dashboard from Docker.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DockerPart {
    pub labelled: Vec<Labelled>,
    /// Why Docker cannot be asked right now, if it cannot.
    pub problem: Option<String>,
}

/// `lscr.io/linuxserver/sonarr:latest` -> `sonarr`: the part that names the
/// app (the publisher's name would mislead the icon guess).
pub fn image_base(image: &str) -> &str {
    let last = image.rsplit('/').next().unwrap_or(image);
    last.split(['@', ':']).next().unwrap_or(last)
}

/// Ports a web app usually listens on inside its container, best first.
const WEB_PORTS: [u16; 10] = [80, 443, 8080, 8443, 3000, 8000, 5000, 9000, 8096, 8123];

/// The port to link to: the one most likely to be a web page.
pub fn pick_port(ports: &[Port]) -> Option<Port> {
    ports.iter().copied().min_by_key(|p| (WEB_PORTS.iter().position(|w| *w == p.private).unwrap_or(99), p.public))
}

fn scheme(p: Port) -> &'static str {
    if matches!(p.private, 443 | 8443) { "https" } else { "http" }
}

/// One labelled container as a service in a group, or the reasons it cannot be.
/// Warnings (a bad icon, say) are added to `warnings`.
pub fn service(c: &Labelled, spec: &DockerSpec, warnings: &mut Vec<Problem>) -> Result<(String, Service), String> {
    let label = |key: &str| c.labels.get(&format!("yavka.{key}")).map(|v| v.trim()).filter(|v| !v.is_empty());
    let name = label("name").unwrap_or(&c.name).to_string();
    if let Some(p) = lab::name_problem(&name, "service") {
        return Err(format!("yavka.name: {p}"));
    }
    let group = label("group").unwrap_or(&spec.group).to_string();
    if let Some(p) = lab::name_problem(&group, "group") {
        return Err(format!("yavka.group: {p}"));
    }
    let port = match label("port") {
        Some(raw) => {
            let n: u16 =
                raw.parse().ok().filter(|n| *n > 0).ok_or(format!("yavka.port `{raw}` is not a port number."))?;
            Some(c.ports.iter().copied().find(|p| p.public == n).unwrap_or(Port { public: n, private: n }))
        }
        None => pick_port(&c.ports),
    };
    let mut errors = vec![];
    let (url, host, link_port) = match (label("url"), port, &spec.host) {
        (Some(raw), _, _) => {
            let (u, h) = lab::clean_url_at(raw, None, &name, &mut errors)
                .ok_or_else(|| format!("yavka.url: {}", errors.first().map(|e| e.message.as_str()).unwrap_or("")))?;
            (u, h, None)
        }
        (None, Some(p), Some(h)) => {
            let u = format!("{}://{h}:{}/", scheme(p), p.public);
            (u, format!("{h}:{}", p.public), None)
        }
        // The browser links to the port on the host it opened Yavka with.
        (None, Some(p), None) => (String::new(), format!(":{}", p.public), Some(p.public)),
        (None, None, _) => (String::new(), String::new(), None),
    };
    let check = match label("check").map(str::to_ascii_lowercase).as_deref() {
        None | Some("true" | "yes" | "on") if !url.is_empty() => check::spec(None, &url)?,
        None | Some("true" | "yes" | "on" | "container" | "docker") => Some(check::container_check(&c.name)?),
        Some("false" | "no" | "off") => None,
        Some(v) if v.starts_with("tcp://") => {
            let full = CheckFull {
                kind: Some(CheckKind::Tcp),
                url: Some(v.to_string()),
                container: None,
                expect: None,
                keyword: None,
                interval: None,
                timeout: None,
                verify_tls: None,
            };
            check::spec(Some(&CheckDef::Full(full)), &url).map_err(|e| format!("yavka.check: {e}"))?
        }
        Some(_) => {
            let raw = label("check").unwrap_or_default().to_string();
            check::spec(Some(&CheckDef::Url(raw)), &url).map_err(|e| format!("yavka.check: {e}"))?
        }
    };
    let description = label("description").map(|d| d.chars().take(140).collect::<String>());
    let mut tags: Vec<String> = label("tags")
        .unwrap_or("")
        .split(',')
        .map(|t| t.trim().to_lowercase().chars().take(24).collect::<String>())
        .filter(|t| !t.is_empty())
        .collect();
    tags.dedup();
    tags.truncate(8);
    let icon = label("icon")
        .and_then(|i| lab::clean_icon_at(i, None, &name, warnings))
        .or_else(|| icons::guess(&name, image_base(&c.image)).map(str::to_string));
    Ok((
        group,
        Service {
            id: String::new(),
            name,
            url,
            host,
            icon,
            description,
            tags,
            checked: check.is_some(),
            check,
            container: Some(c.name.clone()),
            port: link_port,
            widget: None,
            widget_spec: None,
        },
    ))
}

/// The dashboard from the files, with the labelled containers added: into the
/// group their label names (made if missing, after the others).
pub fn merge(base: &Dashboard, part: &DockerPart) -> (Dashboard, Vec<Problem>) {
    let mut d = base.clone();
    let mut problems = vec![];
    if let Some(p) = &part.problem {
        problems.push(Problem::warning(p.clone(), None).in_file("Docker"));
    }
    let mut ids: HashSet<String> = d.groups.iter().flat_map(|g| g.services.iter().map(|s| s.id.clone())).collect();
    let mut labelled: Vec<&Labelled> = part.labelled.iter().collect();
    labelled.sort_by(|a, b| a.name.cmp(&b.name));
    for c in labelled {
        let where_ = format!("Docker: {}", c.name);
        let mut warnings = vec![];
        let (gname, mut svc) = match service(c, &d.docker, &mut warnings) {
            Ok(s) => s,
            Err(e) => {
                problems.push(Problem::warning(format!("{e} No tile is made for it."), None).in_file(&where_));
                continue;
            }
        };
        problems.extend(warnings.into_iter().map(|w| w.in_file(&where_)));
        let idx = match d.groups.iter().position(|g| g.name.eq_ignore_ascii_case(&gname)) {
            Some(i) => i,
            None => {
                let mut gid = slug(&gname);
                let mut n = 2;
                while d.groups.iter().any(|g| g.id == gid) {
                    gid = format!("{}-{n}", slug(&gname));
                    n += 1;
                }
                let icon = icons::known("container").then(|| "container".to_string());
                d.groups.push(Group { id: gid, name: gname.clone(), icon, services: vec![] });
                d.groups.len() - 1
            }
        };
        let g = &mut d.groups[idx];
        if g.services.iter().any(|s| s.name.eq_ignore_ascii_case(&svc.name)) {
            problems.push(
                Problem::warning(
                    format!(
                        "\"{}\" is already in the group \"{}\"; the labels on this container are ignored.",
                        svc.name, g.name
                    ),
                    None,
                )
                .in_file(&where_),
            );
            continue;
        }
        let mut id = format!("{}/{}", g.id, slug(&svc.name));
        let mut n = 2;
        while !ids.insert(id.clone()) {
            id = format!("{}/{}-{n}", g.id, slug(&svc.name));
            n += 1;
        }
        svc.id = id;
        g.services.push(svc);
    }
    (d, problems)
}

/// A container that has no tile yet, with what a tile for it would need.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Suggestion {
    pub name: String,
    pub image: String,
    pub state: String,
    pub ports: Vec<Port>,
    /// The port a tile would link to.
    pub port: Option<u16>,
    pub scheme: &'static str,
    pub icon: Option<String>,
}

/// Containers worth a tile that have none: they publish a port, are not
/// labelled, are not Yavka itself, and are not already in the config under
/// their name or published port.
pub fn suggestions(all: &[Container], dash: &Dashboard, self_id: Option<&str>) -> Vec<Suggestion> {
    let mut taken_ports = HashSet::new();
    let mut taken_names = HashSet::new();
    let mut taken_containers = HashSet::new();
    for s in dash.groups.iter().flat_map(|g| g.services.iter()) {
        taken_names.insert(slug(&s.name));
        if let Some(c) = &s.container {
            taken_containers.insert(c.clone());
        }
        if let Some(p) = s.port {
            taken_ports.insert(p);
        }
        if let Ok(u) = url::Url::parse(&s.url) {
            if let Some(p) = u.port_or_known_default().filter(|p| !matches!(p, 80 | 443)) {
                taken_ports.insert(p);
            }
            if let Some(first) = u.host_str().and_then(|h| h.split('.').next()) {
                taken_names.insert(slug(first));
            }
        }
        if let Some(check::Probe::Container { name }) = s.check.as_ref().map(|c| &c.probe) {
            taken_containers.insert(name.clone());
        }
    }
    let is_self = |c: &Container| {
        self_id.is_some_and(|id| id.len() >= 12 && c.id.starts_with(&id[..12]))
            || c.image.split(['/', ':', '@']).any(|part| part == "yavka")
    };
    let mut out: Vec<Suggestion> = all
        .iter()
        .filter(|c| c.enabled().is_none())
        // Without a published port there is nothing to open.
        .filter(|c| !c.ports.is_empty())
        .filter(|c| !is_self(c))
        .filter(|c| !taken_containers.contains(&c.name) && !taken_names.contains(&slug(&c.name)))
        .filter(|c| !c.ports.iter().any(|p| taken_ports.contains(&p.public)))
        .map(|c| {
            let port = pick_port(&c.ports);
            Suggestion {
                name: c.name.clone(),
                image: c.image.clone(),
                state: c.state.clone(),
                ports: c.ports.clone(),
                port: port.map(|p| p.public),
                scheme: port.map_or("http", scheme),
                icon: icons::guess(&c.name, image_base(&c.image)).map(str::to_string),
            }
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Names of the labelled containers, to tell what was added or removed.
pub fn names(part: &DockerPart) -> HashSet<String> {
    part.labelled.iter().map(|l| l.name.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lab::check::Probe;

    fn raw(json: &str) -> Container {
        Container::from_raw(serde_json::from_str(json).unwrap())
    }

    fn labelled(name: &str, ports: &[(u16, u16)], labels: &[(&str, &str)]) -> Labelled {
        Labelled {
            name: name.into(),
            image: format!("example/{name}:latest"),
            ports: ports.iter().map(|&(public, private)| Port { public, private }).collect(),
            labels: labels.iter().map(|(k, v)| (format!("yavka.{k}"), v.to_string())).collect(),
        }
    }

    fn base() -> Dashboard {
        crate::lab::parse(
            "groups:\n  - name: Media\n    services:\n      - name: Plex\n        url: http://media.lan:32400\n",
        )
        .unwrap()
        .0
    }

    #[test]
    fn reads_a_container() {
        let c = raw(r#"{"Id":"0123456789abcdef","Names":["/jellyfin"],"Image":"jellyfin/jellyfin","State":"running",
            "Status":"Up 2 hours (healthy)","Ports":[{"IP":"0.0.0.0","PrivatePort":8096,"PublicPort":8096,"Type":"tcp"},
            {"IP":"::","PrivatePort":8096,"PublicPort":8096,"Type":"tcp"},{"PrivatePort":1900,"PublicPort":1900,"Type":"udp"},
            {"PrivatePort":7359,"Type":"tcp"}],"Labels":{"yavka.enable":"true","com.docker.compose.project":"media"}}"#);
        assert_eq!(c.id, "0123456789ab");
        assert_eq!(c.name, "jellyfin");
        assert_eq!(c.health.as_deref(), Some("healthy"));
        assert_eq!(c.ports, [Port { public: 8096, private: 8096 }], "udp, unpublished and IPv6 twins are left out");
        assert_eq!(c.labels.len(), 1, "only yavka.* labels are kept");
        assert_eq!(c.enabled(), Some(true));
        let c =
            raw(r#"{"Id":"x","Names":["/a"],"Status":"Up 1 minute (unhealthy)","Labels":{"yavka.enable":"False"}}"#);
        assert_eq!(c.health.as_deref(), Some("unhealthy"));
        assert_eq!(c.enabled(), Some(false));
        assert_eq!(raw(r#"{"Id":"x","Status":"Up (health: starting)"}"#).health.as_deref(), Some("starting"));
    }

    #[test]
    fn image_names() {
        assert_eq!(image_base("lscr.io/linuxserver/qbittorrent:latest"), "qbittorrent");
        assert_eq!(image_base("redis@sha256:abc"), "redis");
        assert_eq!(image_base("nginx"), "nginx");
        assert_eq!(
            icons::guess("qbit", image_base("lscr.io/linuxserver/qbittorrent")),
            Some("cloud-download"),
            "not `server` from linuxserver"
        );
    }

    #[test]
    fn picks_the_web_port() {
        let p = |public, private| Port { public, private };
        assert_eq!(pick_port(&[p(1900, 1900), p(8443, 443), p(81, 80)]), Some(p(81, 80)));
        assert_eq!(pick_port(&[p(9999, 1234), p(5555, 4321)]), Some(p(5555, 4321)));
        assert_eq!(pick_port(&[]), None);
    }

    #[test]
    fn labels_make_tiles() {
        let part = DockerPart {
            labelled: vec![
                labelled("jellyfin", &[(8096, 8096)], &[("enable", "true"), ("group", "media"), ("icon", "film")]),
                labelled(
                    "grafana",
                    &[(3000, 3000)],
                    &[("enable", "true"), ("url", "https://grafana.lan"), ("tags", "Metrics, graphs")],
                ),
                labelled("backup", &[], &[("enable", "true"), ("name", "Nightly backup")]),
            ],
            problem: None,
        };
        let (d, problems) = merge(&base(), &part);
        assert!(problems.is_empty(), "{problems:?}");
        let media = &d.groups[0];
        assert_eq!(media.services.len(), 2, "joins the config's group, whatever the case");
        let jf = &media.services[1];
        assert_eq!((jf.id.as_str(), jf.url.as_str(), jf.port), ("media/jellyfin", "", Some(8096)));
        assert_eq!(jf.container.as_deref(), Some("jellyfin"));
        assert_eq!(jf.check.as_ref().unwrap().probe, Probe::Container { name: "jellyfin".into() });
        let c = &d.groups[1];
        assert_eq!((c.name.as_str(), c.icon.as_deref()), ("Containers", Some("container")));
        let gf = c.services.iter().find(|s| s.name == "grafana").unwrap();
        assert_eq!(gf.url, "https://grafana.lan/");
        assert_eq!(gf.tags, ["metrics", "graphs"]);
        assert!(matches!(gf.check.as_ref().unwrap().probe, Probe::Http { .. }));
        let backup = c.services.iter().find(|s| s.name == "Nightly backup").unwrap();
        assert_eq!((backup.url.as_str(), backup.port), ("", None));
    }

    #[test]
    fn docker_host_makes_full_links() {
        let mut b = base();
        b.docker.host = Some("nas.lan".into());
        let part = DockerPart {
            labelled: vec![labelled("pihole", &[(8443, 443), (53, 53)], &[("enable", "true"), ("check", "false")])],
            problem: None,
        };
        let (d, _) = merge(&b, &part);
        let s = &d.groups[1].services[0];
        assert_eq!(
            (s.url.as_str(), s.host.as_str(), s.port, s.checked),
            ("https://nas.lan:8443/", "nas.lan:8443", None, false)
        );
    }

    #[test]
    fn bad_labels_are_warnings() {
        let part = DockerPart {
            labelled: vec![
                labelled("a", &[], &[("enable", "true"), ("url", "javascript:alert(1)")]),
                labelled("b", &[], &[("enable", "true"), ("port", "http")]),
                labelled("c", &[], &[("enable", "true"), ("icon", "flim")]),
                labelled("plex", &[], &[("enable", "true"), ("group", "Media")]),
                labelled("e", &[], &[("enable", "true"), ("check", "tcp://nas.lan")]),
            ],
            problem: Some("Cannot connect to Docker.".into()),
        };
        let (d, problems) = merge(&base(), &part);
        let text: Vec<String> = problems.iter().map(|p| p.to_string()).collect();
        assert!(text.iter().any(|t| t.starts_with("Docker: Cannot connect")), "{text:?}");
        assert!(text.iter().any(|t| t.starts_with("Docker: a: yavka.url") && t.contains("http://")), "{text:?}");
        assert!(text.iter().any(|t| t.starts_with("Docker: b: yavka.port")), "{text:?}");
        assert!(text.iter().any(|t| t.starts_with("Docker: c:") && t.contains("`film`")), "{text:?}");
        assert!(text.iter().any(|t| t.starts_with("Docker: plex:") && t.contains("already")), "{text:?}");
        assert!(text.iter().any(|t| t.starts_with("Docker: e: yavka.check")), "{text:?}");
        assert!(problems.iter().all(|p| p.severity == crate::lab::Severity::Warning));
        let names: Vec<&str> = d.groups.iter().flat_map(|g| g.services.iter().map(|s| s.name.as_str())).collect();
        assert_eq!(names, ["Plex", "c"], "c still gets a tile, with a guessed icon");
    }

    #[test]
    fn suggests_containers_without_a_tile() {
        let c = |json: &str| raw(json);
        let all = vec![
            c(
                r#"{"Id":"aaaaaaaaaaaa1","Names":["/sonarr"],"Image":"linuxserver/sonarr","State":"running","Ports":[{"PrivatePort":8989,"PublicPort":8989,"Type":"tcp"}]}"#,
            ),
            c(
                r#"{"Id":"bbbbbbbbbbbb1","Names":["/plex"],"Image":"plexinc/pms-docker","State":"running","Ports":[{"PrivatePort":32400,"PublicPort":32401,"Type":"tcp"}]}"#,
            ),
            c(r#"{"Id":"abababababab1","Names":["/postgres"],"Image":"postgres:16"}"#),
            c(
                r#"{"Id":"cccccccccccc1","Names":["/pms"],"Image":"x","Ports":[{"PrivatePort":32400,"PublicPort":32400,"Type":"tcp"}]}"#,
            ),
            c(r#"{"Id":"dddddddddddd1","Names":["/redis"],"Image":"redis","Labels":{"yavka.enable":"false"}}"#),
            c(r#"{"Id":"eeeeeeeeeeee1","Names":["/dash"],"Image":"ghcr.io/someone/yavka:latest"}"#),
            c(r#"{"Id":"ffffffffffff1","Names":["/me"],"Image":"local/thing"}"#),
            c(
                r#"{"Id":"000000000000","Names":["/adminer"],"Image":"adminer","State":"exited","Ports":[{"PrivatePort":8080,"PublicPort":8081,"Type":"tcp"}]}"#,
            ),
        ];
        let s = suggestions(&all, &base(), Some("ffffffffffff"));
        let names: Vec<&str> = s.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            ["adminer", "sonarr"],
            "plex by name, pms by port, redis by label, postgres has no port, yavka and me are left out"
        );
        assert_eq!((s[0].port, s[0].scheme, s[0].state.as_str()), (Some(8081), "http", "exited"));
    }
}
