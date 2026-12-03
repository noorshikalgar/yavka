//! `config.yml`: what is in your lab. Parsing, validation with line numbers,
//! splitting into several files (`include`), the starter file, the JSON
//! Schema for editors, and hot reload (`store`).

pub mod check;
pub mod edit;
pub mod icons;
pub mod include;
pub mod store;
pub mod widget;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_saphyr::{MessageFormatter, Spanned, UserMessageFormatter};

pub const FILE_NAME: &str = "config.yml";
/// Also accepted, for those who prefer the long extension.
pub const ALT_FILE_NAME: &str = "config.yaml";
pub const SCHEMA_NAME: &str = "config.schema.json";
pub const STARTER: &str = include_str!("starter.yaml");
/// Bigger than any real lab's config; keeps a bad file from eating memory.
pub const MAX_FILE_BYTES: usize = 512 * 1024;
const MAX_GROUPS: usize = 50;
const MAX_SERVICES: usize = 500;
const MAX_BOOKMARKS: usize = 200;

// ---------- the file, as written ----------

/// Yavka's configuration: groups of services, and bookmarks.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "Yavka configuration")]
pub struct FileDef {
    /// Shown at the top of the dashboard and in the browser tab. Default: "Your lab".
    #[serde(default)]
    pub title: Option<String>,
    /// Groups of services, shown in this order.
    #[serde(default, deserialize_with = "or_empty")]
    #[schemars(with = "Option<Vec<GroupDef>>")]
    pub groups: Vec<GroupDef>,
    /// Plain links without health checks.
    #[serde(default, deserialize_with = "or_empty")]
    #[schemars(with = "Option<Vec<LinkDef>>")]
    pub bookmarks: Vec<LinkDef>,
    /// More files to read, relative to this one: paths or globs such as
    /// `lab/*.yaml`. They hold `groups`, `bookmarks` and more `include`s.
    /// Groups with the same name in several files are merged.
    #[serde(default, deserialize_with = "or_empty")]
    #[schemars(with = "Option<Vec<String>>")]
    pub include: Vec<Spanned<String>>,
    /// The host panel: this machine's name, disks and network.
    #[serde(default)]
    pub host: Option<HostDef>,
    /// Tiles from Docker labels (needs YAVKA_DOCKER): where they go and how
    /// their links are made.
    #[serde(default)]
    pub docker: Option<DockerDef>,
}

/// Settings for services found through Docker labels.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DockerDef {
    /// The group for containers whose labels name none. Default: "Containers".
    #[serde(default)]
    pub group: Option<String>,
    /// The host name for links to published ports, e.g. nas.lan. Default: the
    /// name you opened Yavka with.
    #[serde(default)]
    pub host: Option<String>,
    /// `false` stops Yavka from suggesting containers that have no tile yet.
    #[serde(default)]
    pub suggest: Option<bool>,
}

/// The validated Docker settings.
#[derive(Debug, Clone, PartialEq)]
pub struct DockerSpec {
    pub group: String,
    pub host: Option<String>,
    pub suggest: bool,
}

impl Default for DockerSpec {
    fn default() -> Self {
        Self { group: "Containers".into(), host: None, suggest: true }
    }
}

fn docker_spec(def: Option<&DockerDef>, errors: &mut Vec<Problem>) -> DockerSpec {
    let Some(d) = def else { return DockerSpec::default() };
    let mut spec = DockerSpec { suggest: d.suggest.unwrap_or(true), ..DockerSpec::default() };
    if let Some(g) = d.group.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
        match name_problem(g, "group") {
            Some(p) => errors.push(Problem::error(format!("`docker.group`: {p}"), None)),
            None => spec.group = g.to_string(),
        }
    }
    if let Some(h) = d.host.as_deref().map(str::trim).filter(|h| !h.is_empty()) {
        let ok = h.len() <= 253
            && h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '[' | ']' | ':'))
            && url::Url::parse(&format!("http://{h}/")).is_ok_and(|u| u.port().is_none());
        if ok {
            spec.host = Some(h.to_ascii_lowercase());
        } else {
            errors.push(Problem::error(
                format!("`docker.host: {h}` must be a bare host name like nas.lan, without http:// or a port."),
                None,
            ));
        }
    }
    spec
}

/// The machine Yavka runs on, for the host panel.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HostDef {
    /// The name on the panel, e.g. pve-alpha. Default: "This server".
    #[serde(default)]
    pub name: Option<String>,
    /// Disks to show, as folders Yavka can see (in Docker, mount them
    /// read-only first). Default: the disk of Yavka's data folder.
    #[serde(default, deserialize_with = "or_empty")]
    #[schemars(with = "Option<Vec<DiskDef>>")]
    pub disks: Vec<DiskDef>,
    /// The network interface to show, e.g. eno1. Default: the busiest real one.
    #[serde(default)]
    pub network: Option<String>,
    /// `false` hides the host panel.
    #[serde(default)]
    pub show: Option<bool>,
}

/// A disk: a folder on it, or a name and a folder.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum DiskDef {
    Path(String),
    Named { name: String, path: String },
}

/// The validated host settings.
#[derive(Debug, Clone, PartialEq)]
pub struct HostSpec {
    pub name: String,
    pub disks: Vec<(String, PathBuf)>,
    pub network: Option<String>,
    pub show: bool,
}

impl Default for HostSpec {
    fn default() -> Self {
        Self { name: "This server".into(), disks: vec![], network: None, show: true }
    }
}

fn host_spec(def: Option<&HostDef>, errors: &mut Vec<Problem>) -> HostSpec {
    let Some(d) = def else { return HostSpec::default() };
    let mut spec = HostSpec::default();
    if let Some(n) = d.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        if n.chars().count() > 40 {
            errors.push(Problem::error("`host.name` is over 40 characters.", None));
        }
        spec.name = n.to_string();
    }
    if d.disks.len() > 8 {
        errors.push(Problem::error("`host.disks` lists more than 8 disks.", None));
    }
    for disk in &d.disks {
        let (name, path) = match disk {
            DiskDef::Path(p) => {
                let p = p.trim();
                let base = Path::new(p).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                (if base.is_empty() { "Root".to_string() } else { base }, p.to_string())
            }
            DiskDef::Named { name, path } => (name.trim().to_string(), path.trim().to_string()),
        };
        if !(path.starts_with('/') || Path::new(&path).is_absolute()) {
            errors.push(Problem::error(format!("The disk `{path}` must be a full path, like /mnt/tank."), None));
            continue;
        }
        if name.is_empty() || name.chars().count() > 24 {
            errors.push(Problem::error(format!("The disk name for `{path}` must be 1 to 24 characters."), None));
            continue;
        }
        spec.disks.push((name, PathBuf::from(path)));
    }
    if let Some(n) = d.network.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        if n.len() > 32 || !n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '@' | ':')) {
            errors.push(Problem::error(format!("`host.network: {n}` is not an interface name like eno1."), None));
        } else {
            spec.network = Some(n.to_string());
        }
    }
    spec.show = d.show.unwrap_or(true);
    spec
}

/// A group of services, such as "Media" or "Infrastructure".
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupDef {
    #[schemars(with = "String", length(min = 1, max = 60))]
    pub name: Spanned<String>,
    /// A Lucide icon name, e.g. `server`. See icons.txt for the full list.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub icon: Option<Spanned<String>>,
    #[serde(default, deserialize_with = "or_empty")]
    #[schemars(with = "Option<Vec<ServiceDef>>")]
    pub services: Vec<ServiceDef>,
}

/// A service in your lab.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceDef {
    #[schemars(with = "String", length(min = 1, max = 60))]
    pub name: Spanned<String>,
    /// Where the service lives: an http:// or https:// address.
    #[schemars(with = "String", url)]
    pub url: Spanned<String>,
    /// A Lucide icon name, e.g. `film`. When left out, Yavka picks one from the name.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub icon: Option<Spanned<String>>,
    /// One short line about the service.
    #[serde(default)]
    #[schemars(length(max = 140))]
    pub description: Option<String>,
    /// Words to find the service by in search.
    #[serde(default, deserialize_with = "or_empty")]
    #[schemars(with = "Option<Vec<String>>")]
    pub tags: Vec<String>,
    /// How Yavka checks that it is up. Left out: an HTTP check of `url`
    /// every 30 s. `false` turns checks off; an address checks that instead.
    #[serde(default)]
    pub check: Option<check::CheckDef>,
    /// Numbers from the app's own API on the tile: queue, blocked queries,
    /// running VMs. See the README for each app.
    #[serde(default)]
    pub widget: Option<widget::WidgetDef>,
}

/// A bookmark: a link without a health check.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinkDef {
    #[schemars(with = "String", length(min = 1, max = 60))]
    pub name: Spanned<String>,
    #[schemars(with = "String", url)]
    pub url: Spanned<String>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub icon: Option<Spanned<String>>,
}

/// `groups:` with nothing after it means no groups, so uncommenting the
/// examples under an empty key just works.
fn or_empty<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

// ---------- the validated result, as served ----------

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Dashboard {
    pub title: String,
    pub groups: Vec<Group>,
    pub bookmarks: Vec<Link>,
    /// Host panel settings; read by the host sampler, not sent as is.
    #[serde(skip)]
    pub host: HostSpec,
    /// Docker settings; read when merging services from labels.
    #[serde(skip)]
    pub docker: DockerSpec,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub services: Vec<Service>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Service {
    pub id: String,
    pub name: String,
    /// Empty for a container whose link the browser makes from `port`.
    pub url: String,
    pub host: String,
    pub icon: Option<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    /// Whether Yavka checks this service.
    pub checked: bool,
    #[serde(skip)]
    pub check: Option<check::CheckSpec>,
    /// The container whose labels made this tile.
    pub container: Option<String>,
    /// The published port, when the browser makes the link.
    pub port: Option<u16>,
    /// The app whose numbers the tile shows (see /api/widgets).
    pub widget: Option<widget::Kind>,
    #[serde(skip)]
    pub widget_spec: Option<widget::WidgetSpec>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Link {
    pub id: String,
    pub name: String,
    pub url: String,
    pub host: String,
    pub icon: Option<String>,
}

impl Dashboard {
    pub fn service_count(&self) -> usize {
        self.groups.iter().map(|g| g.services.len()).sum()
    }
}

/// Something wrong (or worth a look) in the file, with where it is.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Problem {
    pub severity: Severity,
    pub message: String,
    /// Which file, relative to the config folder (e.g. `lab/media.yaml`).
    pub file: Option<String>,
    pub line: Option<u64>,
    pub column: Option<u64>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

impl Problem {
    pub(crate) fn error(message: impl Into<String>, at: Option<(u64, u64)>) -> Self {
        Self {
            severity: Severity::Error,
            message: message.into(),
            file: None,
            line: at.map(|a| a.0),
            column: at.map(|a| a.1),
        }
    }
    pub(crate) fn warning(message: impl Into<String>, at: Option<(u64, u64)>) -> Self {
        Self {
            severity: Severity::Warning,
            message: message.into(),
            file: None,
            line: at.map(|a| a.0),
            column: at.map(|a| a.1),
        }
    }
    /// Says which file the problem is in, unless it already says.
    pub(crate) fn in_file(mut self, label: &str) -> Self {
        if self.file.is_none() {
            self.file = Some(label.to_string());
        }
        self
    }
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(file) = &self.file {
            write!(f, "{file}: ")?;
        }
        match (self.line, self.column) {
            (Some(l), Some(c)) => write!(f, "line {l}, column {c}: {}", self.message),
            _ => write!(f, "{}", self.message),
        }
    }
}

fn at<T>(s: &Spanned<T>) -> Option<(u64, u64)> {
    let l = s.referenced;
    (l.line() > 0).then(|| (l.line(), l.column()))
}

// ---------- parsing and validation ----------

pub type Outcome = Result<(Dashboard, Vec<Problem>), Vec<Problem>>;

/// Reads one file's text. An empty file (or only comments) is an empty config.
fn parse_def(text: &str) -> Result<FileDef, Problem> {
    if text.len() > MAX_FILE_BYTES {
        return Err(Problem::error(
            format!("The file is over {} KB. That is too big for a config.", MAX_FILE_BYTES / 1024),
            None,
        ));
    }
    if text.lines().all(|l| l.trim().is_empty() || l.trim_start().starts_with('#')) {
        return Ok(FileDef::default());
    }
    serde_saphyr::from_str(text).map_err(|e| yaml_problem(&e))
}

/// One file on its own, without following includes (used by tests).
#[cfg(test)]
pub fn parse(text: &str) -> Outcome {
    let def = parse_def(text).map_err(|p| vec![p.in_file(FILE_NAME)])?;
    validate(vec![include::Part { label: FILE_NAME.into(), def }])
}

/// The result of loading the config from disk, and what it read.
pub struct Load {
    pub outcome: Outcome,
    pub files: Vec<PathBuf>,
    pub patterns: Vec<String>,
}

/// Reads the main config file and everything it includes, then checks it all.
pub fn load(root: &Path) -> Load {
    load_with(root, None)
}

/// Like `load`, with one file's text given instead of read from disk.
pub fn load_with(root: &Path, over: Option<(PathBuf, String)>) -> Load {
    let tree = include::read_tree_with(root, over);
    let (files, patterns) = (tree.files, tree.patterns);
    let outcome = if tree.errors.is_empty() {
        validate(tree.parts).map(|(d, mut w)| {
            let mut all = tree.warnings;
            all.append(&mut w);
            (d, all)
        })
    } else {
        // Report the file errors, and anything else wrong in the files that did read.
        let mut errors = tree.errors;
        if let Err(mut more) = validate(tree.parts) {
            errors.append(&mut more);
        }
        Err(errors)
    };
    Load { outcome, files, patterns }
}

fn yaml_problem(e: &serde_saphyr::Error) -> Problem {
    let mut message = UserMessageFormatter.format_message(e).into_owned();
    message = message.trim_end().to_string();
    if message.contains("did not match any variant of untagged enum CheckDef") {
        message = "`check` must be false, an address, or a block with type, url, container, expect, keyword, \
                   interval, timeout or verify_tls."
            .to_string();
    }
    if !message.ends_with(['.', '?', '!']) {
        message.push('.');
    }
    if let Some(hint) = field_hint(&message) {
        message.push_str(&format!(" Did you mean `{hint}`?"));
    }
    let loc = e.location().filter(|l| l.line() > 0).map(|l| (l.line(), l.column()));
    Problem::error(message, loc)
}

/// For "unknown field `iconn`, expected one of `name`, `icon`": suggests `icon`.
fn field_hint(message: &str) -> Option<String> {
    let rest = message.split("unknown field").nth(1)?;
    let unknown = rest.split('`').nth(1)?;
    let expected = rest.split("expected").nth(1)?.trim_start_matches(" one of").trim_start_matches(':');
    expected
        .split(',')
        .map(|c| c.trim().trim_matches('`').trim_end_matches('.'))
        .filter(|c| !c.is_empty())
        .map(|cand| (distance(unknown, cand), cand))
        .filter(|(d, _)| *d <= 2)
        .min()
        .map(|(_, c)| c.to_string())
}

/// Levenshtein distance, for "did you mean" hints.
pub fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != *cb)).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// `"Media Server!"` -> `"media-server"`.
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "item".into() } else { out }
}

/// What is wrong with a name, if anything.
pub(crate) fn name_problem(name: &str, what: &str) -> Option<String> {
    if name.is_empty() {
        Some(format!("The {what} needs a name."))
    } else if name.chars().count() > 60 {
        Some(format!("The {what} name \"{name}\" is over 60 characters."))
    } else if name.chars().any(char::is_control) {
        Some(format!("The {what} name has a control character in it."))
    } else {
        None
    }
}

fn clean_name(s: &Spanned<String>, what: &str, errors: &mut Vec<Problem>) -> String {
    let name = s.value.trim().to_string();
    if let Some(p) = name_problem(&name, what) {
        errors.push(Problem::error(p, at(s)));
    }
    name
}

fn clean_url(s: &Spanned<String>, owner: &str, errors: &mut Vec<Problem>) -> Option<(String, String)> {
    clean_url_at(&s.value, at(s), owner, errors)
}

/// Checks a URL and returns it with its host, or records why it is not usable.
pub(crate) fn clean_url_at(
    raw: &str,
    loc: Option<(u64, u64)>,
    owner: &str,
    errors: &mut Vec<Problem>,
) -> Option<(String, String)> {
    let raw = raw.trim();
    // "nas.lan", "nas.lan:8080", "10.0.0.5:80/x": a host without http:// in front.
    // (A real scheme such as javascript: has no dot in it and no port after it.)
    let looks_like_host = !raw.contains("://")
        && raw.split(':').next().is_some_and(|first| first.contains('.') || first == "localhost")
        || raw.split_once(':').is_some_and(|(_, rest)| rest.starts_with(|c: char| c.is_ascii_digit()));
    let parsed = match url::Url::parse(raw) {
        Ok(_) | Err(_) if looks_like_host && !raw.contains("://") => {
            errors.push(Problem::error(
                format!("The address of \"{owner}\" needs http:// or https:// in front, e.g. http://{raw}"),
                loc,
            ));
            return None;
        }
        Ok(u) => u,
        Err(_) if !raw.contains("://") => {
            errors.push(Problem::error(
                format!("The address of \"{owner}\" needs http:// or https:// in front, e.g. http://{raw}"),
                loc,
            ));
            return None;
        }
        Err(e) => {
            errors.push(Problem::error(format!("The address of \"{owner}\" is not a valid URL ({e})."), loc));
            return None;
        }
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        errors.push(Problem::error(
            format!("The address of \"{owner}\" must start with http:// or https://, not {}:", parsed.scheme()),
            loc,
        ));
        return None;
    }
    let Some(host) = parsed.host_str().filter(|h| !h.is_empty()) else {
        errors.push(Problem::error(format!("The address of \"{owner}\" has no host name."), loc));
        return None;
    };
    if !parsed.username().is_empty() || parsed.password().is_some() {
        errors.push(Problem::error(
            format!(
                "The address of \"{owner}\" has a user name or password in it. Remove it: the browser would see it. \
                 Keys and passwords for integrations will go in their own settings."
            ),
            loc,
        ));
        return None;
    }
    let host = match parsed.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_string(),
    };
    Some((parsed.to_string(), host))
}

fn clean_icon(icon: Option<&Spanned<String>>, owner: &str, warnings: &mut Vec<Problem>) -> Option<String> {
    let s = icon?;
    clean_icon_at(&s.value, at(s), owner, warnings)
}

pub(crate) fn clean_icon_at(
    raw: &str,
    loc: Option<(u64, u64)>,
    owner: &str,
    warnings: &mut Vec<Problem>,
) -> Option<String> {
    let name = raw.trim().to_lowercase();
    if icons::known(&name) {
        return Some(name);
    }
    let hint = icons::closest(&name).map(|c| format!(" Did you mean `{c}`?")).unwrap_or_default();
    warnings.push(Problem::warning(
        format!("\"{owner}\" asks for the icon `{name}`, which Yavka does not have.{hint} The list is in icons.txt."),
        loc,
    ));
    None
}

/// A group while files are being merged.
struct GroupAcc {
    group: Group,
    names: HashSet<String>,
}

pub fn validate(parts: Vec<include::Part>) -> Outcome {
    let mut errors: Vec<Problem> = vec![];
    let mut warnings: Vec<Problem> = vec![];

    // The title comes from the first file (the main config file) only.
    let title = parts
        .first()
        .and_then(|p| p.def.title.as_deref())
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or("Your lab")
        .to_string();
    if title.chars().count() > 60 {
        errors.push(Problem::error("The title is over 60 characters.", None).in_file(FILE_NAME));
    }

    // The host panel is set in the main file only.
    let host = {
        let before = errors.len();
        let spec = host_spec(parts.first().and_then(|p| p.def.host.as_ref()), &mut errors);
        for e in &mut errors[before..] {
            e.file = Some(FILE_NAME.into());
        }
        spec
    };
    for p in parts.iter().skip(1).filter(|p| p.def.host.is_some()) {
        warnings.push(
            Problem::warning("Only the main config file sets `host`; this one is ignored.", None).in_file(&p.label),
        );
    }
    let docker = {
        let before = errors.len();
        let spec = docker_spec(parts.first().and_then(|p| p.def.docker.as_ref()), &mut errors);
        for e in &mut errors[before..] {
            e.file = Some(FILE_NAME.into());
        }
        spec
    };
    for p in parts.iter().skip(1).filter(|p| p.def.docker.is_some()) {
        warnings.push(
            Problem::warning("Only the main config file sets `docker`; this one is ignored.", None).in_file(&p.label),
        );
    }

    let mut ids = HashSet::new();
    let mut groups: Vec<GroupAcc> = vec![];
    let mut by_name: HashMap<String, usize> = HashMap::new();
    let mut bookmarks = vec![];
    let mut bm_names = HashSet::new();

    for part in &parts {
        let (e0, w0) = (errors.len(), warnings.len());
        for g in &part.def.groups {
            let name = clean_name(&g.name, "group", &mut errors);
            let icon = clean_icon(g.icon.as_ref(), &name, &mut warnings);
            let idx = match by_name.get(&name.to_lowercase()) {
                Some(&i) => {
                    // The same group in another place: merged. A second, different icon is ignored.
                    if icon.is_some() && groups[i].group.icon.is_some() && icon != groups[i].group.icon {
                        warnings.push(Problem::warning(
                            format!("The group \"{name}\" already has an icon elsewhere; this one is ignored."),
                            g.icon.as_ref().and_then(at),
                        ));
                    }
                    if groups[i].group.icon.is_none() {
                        groups[i].group.icon = icon;
                    }
                    i
                }
                None => {
                    by_name.insert(name.to_lowercase(), groups.len());
                    groups.push(GroupAcc {
                        group: Group { id: slug(&name), name: name.clone(), icon, services: vec![] },
                        names: HashSet::new(),
                    });
                    groups.len() - 1
                }
            };
            for s in &g.services {
                let gname = groups[idx].group.name.clone();
                let sname = clean_name(&s.name, "service", &mut errors);
                if !sname.is_empty() && !groups[idx].names.insert(sname.to_lowercase()) {
                    errors
                        .push(Problem::error(format!("\"{gname}\" has two services called \"{sname}\"."), at(&s.name)));
                }
                let Some((url, host)) = clean_url(&s.url, &sname, &mut errors) else { continue };
                let description = s.description.as_deref().map(str::trim).filter(|d| !d.is_empty()).map(str::to_string);
                if description.as_ref().is_some_and(|d| d.chars().count() > 140) {
                    warnings.push(Problem::warning(
                        format!("The description of \"{sname}\" is long; it is cut to two lines."),
                        at(&s.name),
                    ));
                }
                let mut tags: Vec<String> =
                    s.tags.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect();
                tags.dedup();
                if tags.len() > 8 || tags.iter().any(|t| t.chars().count() > 24) {
                    warnings.push(Problem::warning(
                        format!(
                            "\"{sname}\" has many or long tags; only the first 8, up to 24 characters each, are kept."
                        ),
                        at(&s.name),
                    ));
                    tags.truncate(8);
                    tags.iter_mut().for_each(|t| *t = t.chars().take(24).collect());
                }
                let icon = clean_icon(s.icon.as_ref(), &sname, &mut warnings)
                    .or_else(|| icons::guess(&sname, &url).map(str::to_string));
                let gid = groups[idx].group.id.clone();
                let mut id = format!("{gid}/{}", slug(&sname));
                let mut n = 2;
                while !ids.insert(id.clone()) {
                    id = format!("{gid}/{}-{n}", slug(&sname));
                    n += 1;
                }
                let check = match check::spec(s.check.as_ref(), &url) {
                    Ok(c) => c,
                    Err(msg) => {
                        errors.push(Problem::error(format!("The check of \"{sname}\": {msg}"), at(&s.name)));
                        None
                    }
                };
                let widget_spec = match s.widget.as_ref().map(|w| widget::spec(w, &url)) {
                    None => None,
                    Some(Ok((w, notes))) => {
                        for n in notes {
                            warnings.push(Problem::warning(format!("\"{sname}\": {n}"), at(&s.name)));
                        }
                        Some(w)
                    }
                    Some(Err(msg)) => {
                        errors.push(Problem::error(format!("The widget of \"{sname}\": {msg}"), at(&s.name)));
                        None
                    }
                };
                groups[idx].group.services.push(Service {
                    id,
                    name: sname,
                    url,
                    host,
                    icon,
                    description,
                    tags,
                    checked: check.is_some(),
                    check,
                    container: None,
                    port: None,
                    widget: widget_spec.as_ref().map(|w| w.kind),
                    widget_spec,
                });
            }
        }
        for b in &part.def.bookmarks {
            let name = clean_name(&b.name, "bookmark", &mut errors);
            if !name.is_empty() && !bm_names.insert(name.to_lowercase()) {
                errors.push(Problem::error(format!("There are two bookmarks called \"{name}\"."), at(&b.name)));
            }
            let Some((url, host)) = clean_url(&b.url, &name, &mut errors) else { continue };
            let icon = clean_icon(b.icon.as_ref(), &name, &mut warnings)
                .or_else(|| icons::guess(&name, &url).map(str::to_string));
            bookmarks.push(Link { id: format!("bookmark/{}", slug(&name)), name, url, host, icon });
        }
        // Problems found in this part are in this file, in line order.
        for p in errors[e0..].iter_mut().chain(warnings[w0..].iter_mut()) {
            if p.file.is_none() {
                p.file = Some(part.label.clone());
            }
        }
        errors[e0..].sort_by_key(|p| (p.line.unwrap_or(0), p.column.unwrap_or(0)));
    }

    let groups: Vec<Group> = groups.into_iter().map(|g| g.group).collect();
    if groups.len() > MAX_GROUPS {
        errors
            .push(Problem::error(format!("There are {} groups; Yavka shows up to {MAX_GROUPS}.", groups.len()), None));
    }
    let total: usize = groups.iter().map(|g| g.services.len()).sum();
    if total > MAX_SERVICES {
        errors.push(Problem::error(format!("There are {total} services; Yavka shows up to {MAX_SERVICES}."), None));
    }
    if bookmarks.len() > MAX_BOOKMARKS {
        errors.push(Problem::error(
            format!("There are {} bookmarks; Yavka shows up to {MAX_BOOKMARKS}.", bookmarks.len()),
            None,
        ));
    }

    if errors.is_empty() { Ok((Dashboard { title, groups, bookmarks, host, docker }, warnings)) } else { Err(errors) }
}

/// The JSON Schema for editors (VS Code's YAML extension reads it).
pub fn schema_json() -> String {
    let schema = schemars::schema_for!(FileDef);
    let mut v = serde_json::to_value(&schema).unwrap_or_default();
    // Offer the icon names as completions.
    let icons: Vec<&str> = icons::names().collect();
    if let Some(defs) = v.get_mut("$defs").and_then(|d| d.as_object_mut()) {
        for def in ["GroupDef", "ServiceDef", "LinkDef"] {
            if let Some(icon) = defs.get_mut(def).and_then(|d| d.pointer_mut("/properties/icon")) {
                *icon = serde_json::json!({
                    "description": "A Lucide icon name. When left out, Yavka picks one from the name.",
                    "type": ["string", "null"],
                    "examples": icons,
                    "anyOf": [{ "enum": icons }, { "type": "null" }]
                });
            }
        }
    }
    serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
}

#[cfg(test)]
mod tests;
