use super::*;

fn ok(yaml: &str) -> (Dashboard, Vec<Problem>) {
    parse(yaml).unwrap_or_else(|e| panic!("expected to load, got {e:?}"))
}

fn errs(yaml: &str) -> Vec<Problem> {
    parse(yaml).expect_err("expected problems")
}

const LAB: &str = "
title: Home lab
groups:
  - name: Infrastructure
    icon: server
    services:
      - name: Proxmox VE
        url: https://pve.lan:8006
        description: Hypervisor
      - name: Pi-hole
        url: http://dns.lan/admin
        tags: [DNS, adblock]
  - name: Media
    services:
      - name: Jellyfin
        url: http://media.lan:8096
        icon: film
bookmarks:
  - name: Router
    url: http://192.168.1.1
    icon: router
";

#[test]
fn a_normal_file_loads() {
    let (d, warnings) = ok(LAB);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(d.title, "Home lab");
    assert_eq!(d.groups.len(), 2);
    assert_eq!(d.service_count(), 3);
    let pve = &d.groups[0].services[0];
    assert_eq!(pve.id, "infrastructure/proxmox-ve");
    assert_eq!(pve.host, "pve.lan:8006");
    assert_eq!(pve.url, "https://pve.lan:8006/");
    assert_eq!(pve.icon.as_deref(), Some("server"), "guessed from the name");
    let pihole = &d.groups[0].services[1];
    assert_eq!(pihole.tags, vec!["dns", "adblock"]);
    assert_eq!(pihole.icon.as_deref(), Some("shield"));
    assert_eq!(d.bookmarks[0].host, "192.168.1.1");
}

#[test]
fn empty_and_starter_files_are_valid() {
    assert_eq!(ok("").0.service_count(), 0);
    assert_eq!(ok("# just a comment\n").0.title, "Your lab");
    let (d, w) = ok(STARTER);
    assert_eq!(d.title, "My lab");
    assert!(d.groups.is_empty() && d.bookmarks.is_empty() && w.is_empty());
}

#[test]
fn uncommenting_the_starter_examples_just_works() {
    let uncommented: String = STARTER
        .lines()
        .map(|l| if l.starts_with("#  ") || l == "#" { &l[1..] } else { l })
        .collect::<Vec<_>>()
        .join("\n");
    let (d, w) = ok(&uncommented);
    assert_eq!(d.service_count(), 3, "{uncommented}");
    assert_eq!(d.bookmarks.len(), 1);
    assert!(w.is_empty(), "{w:?}");
}

#[test]
fn yaml_mistakes_say_where_and_what() {
    let e = errs("groups:\n  - name: A\n    servces: []\n");
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].line, Some(3), "{e:?}");
    assert!(e[0].message.contains("servces"), "{}", e[0].message);
    assert!(e[0].message.contains("Did you mean `services`?"), "{}", e[0].message);

    let e = errs("groups:\n  - name: A\n    services:\n      - name: B\n        url: http://b\n      iconn: x\n");
    assert!(e[0].line.is_some(), "{e:?}");

    let e = errs("title: [unclosed\n");
    assert!(e[0].line.is_some(), "{e:?}");
}

#[test]
fn bad_addresses_are_refused_with_the_line() {
    let e = errs("groups:\n  - name: A\n    services:\n      - name: Evil\n        url: javascript:alert(1)\n");
    assert_eq!(e[0].line, Some(5));
    assert!(e[0].message.contains("http:// or https://"), "{}", e[0].message);

    for bare in ["pve.lan:8006", "pve.lan", "10.0.0.5:8080/admin", "localhost:3000"] {
        let e = errs(&format!("bookmarks:\n  - name: Bare\n    url: '{bare}'\n"));
        assert!(e[0].message.contains(&format!("e.g. http://{bare}")), "{bare}: {}", e[0].message);
    }
    let e = errs("bookmarks:\n  - {name: J, url: 'javascript:alert(1)'}\n");
    assert!(e[0].message.contains("not javascript:"), "{}", e[0].message);
    let e = errs("groups:\n  - name: A\n    services:\n      - name: Bare\n        url: pve.lan:8006\n");
    assert!(e[0].message.contains("http://pve.lan:8006") || e[0].message.contains("http://"), "{}", e[0].message);

    let e =
        errs("groups:\n  - name: A\n    services:\n      - name: Creds\n        url: http://admin:hunter2@nas.lan\n");
    assert!(e[0].message.contains("password"), "{}", e[0].message);
    assert!(!e[0].message.contains("hunter2"), "never echoes the secret");

    for bad in ["file:///etc/passwd", "ftp://x.lan", "data:text/html,hi", "http://"] {
        let y = format!("bookmarks:\n  - name: X\n    url: \"{bad}\"\n");
        assert!(parse(&y).is_err(), "{bad} must be refused");
    }
}

#[test]
fn duplicates_and_bad_names_are_errors() {
    // Two groups with the same name are one group (that is how includes add to a group).
    let (d, _) = ok(
        "groups:\n  - name: A\n    services: [{name: X, url: 'http://x'}]\n  - name: a\n    services: [{name: Y, url: 'http://y'}]\n",
    );
    assert_eq!(d.groups.len(), 1);
    assert_eq!(d.groups[0].services.len(), 2);
    let e = errs(
        "groups:\n  - name: A\n    services:\n      - {name: X, url: 'http://x'}\n      - {name: x, url: 'http://y'}\n",
    );
    assert!(e[0].message.contains("two services"), "{e:?}");
    let e = errs("groups:\n  - name: '   '\n");
    assert!(e[0].message.contains("needs a name"), "{e:?}");
    let long = "x".repeat(61);
    assert!(parse(&format!("groups:\n  - name: {long}\n")).is_err());
    let e = errs("bookmarks:\n  - {name: R, url: 'http://a'}\n  - {name: r, url: 'http://b'}\n");
    assert!(e[0].message.contains("two bookmarks"), "{e:?}");
}

#[test]
fn every_error_is_reported_not_just_the_first() {
    let e = errs(
        "groups:\n  - name: A\n    services:\n      - {name: X, url: 'ftp://x'}\n      - {name: Y, url: 'nope'}\n",
    );
    assert_eq!(e.len(), 2, "{e:?}");
    assert!(e[0].line < e[1].line, "sorted by line");
}

#[test]
fn unknown_icons_are_warnings_with_a_hint() {
    let (d, w) = ok("groups:\n  - name: A\n    services:\n      - {name: Thing, url: 'http://t', icon: sever}\n");
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].severity, Severity::Warning);
    assert!(w[0].message.contains("Did you mean `server`?"), "{}", w[0].message);
    assert_eq!(d.groups[0].services[0].icon, None, "falls back to no icon (a letter)");
}

#[test]
fn same_slug_gets_a_unique_id() {
    let (d, _) = ok(
        "groups:\n  - name: A\n    services:\n      - {name: 'Web UI', url: 'http://a'}\n      - {name: 'Web-UI', url: 'http://b'}\n",
    );
    let ids: Vec<_> = d.groups[0].services.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["a/web-ui", "a/web-ui-2"]);
}

#[test]
fn oversized_files_and_alias_bombs_are_refused() {
    let big = format!("title: x\n# {}\n", "a".repeat(MAX_FILE_BYTES));
    assert!(parse(&big).is_err());
    let bomb = "a: &a [x,x,x,x,x,x,x,x,x,x]\nb: &b [*a,*a,*a,*a,*a,*a,*a,*a,*a,*a]\nc: &c [*b,*b,*b,*b,*b,*b,*b,*b,*b,*b]\nd: &d [*c,*c,*c,*c,*c,*c,*c,*c,*c,*c]\ne: &e [*d,*d,*d,*d,*d,*d,*d,*d,*d,*d]\nf: &f [*e,*e,*e,*e,*e,*e,*e,*e,*e,*e]\ng: &g [*f,*f,*f,*f,*f,*f,*f,*f,*f,*f]\n";
    assert!(parse(bomb).is_err(), "unknown fields at least; never expands forever");
}

#[test]
fn helpers() {
    assert_eq!(slug("Media Server!"), "media-server");
    assert_eq!(slug("!!!"), "item");
    assert_eq!(distance("servces", "services"), 1);
    assert_eq!(field_hint("unknown field `iconn`, expected one of `name`, `icon`, `url`").as_deref(), Some("icon"));
}

#[test]
fn schema_has_the_fields_and_icons() {
    let s = schema_json();
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    assert!(s.contains("\"groups\"") && s.contains("\"bookmarks\"") && s.contains("\"services\""));
    assert!(s.contains("\"server\"") && s.contains("\"film\""), "icon names are offered");
    assert_eq!(v["$defs"]["ServiceDef"]["additionalProperties"], false, "unknown keys are flagged in the editor");
}

// ---------- the store ----------

#[test]
fn store_writes_a_starter_and_reloads_on_change() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let store = store::LabStore::open(dir.path().to_path_buf());
    assert!(path.exists(), "starter written");
    assert!(dir.path().join(SCHEMA_NAME).exists(), "schema written");
    let s = store.snapshot();
    assert_eq!(s.revision, 1);
    assert!(s.errors.is_empty());
    assert!(!store.reload(), "nothing changed");

    std::fs::write(&path, LAB).unwrap();
    assert!(store.reload());
    let s = store.snapshot();
    assert_eq!(s.revision, 2);
    assert_eq!(s.dashboard.service_count(), 3);

    // A broken save keeps the last good dashboard and reports the problem.
    std::fs::write(&path, "groups:\n  - name: A\n    servces: []\n").unwrap();
    assert!(store.reload());
    let s = store.snapshot();
    assert_eq!(s.dashboard.service_count(), 3, "last good version kept");
    assert_eq!(s.errors.len(), 1);
    assert_eq!(s.errors[0].line, Some(3));

    // Fixed again: errors clear.
    std::fs::write(&path, LAB.replace("Home lab", "Lab 2")).unwrap();
    assert!(store.reload());
    let s = store.snapshot();
    assert!(s.errors.is_empty());
    assert_eq!(s.dashboard.title, "Lab 2");

    // Deleted: an error, the dashboard stays.
    std::fs::remove_file(&path).unwrap();
    store.reload();
    let s = store.snapshot();
    assert!(s.errors[0].message.starts_with("There is no config.yml"), "{:?}", s.errors);
    assert_eq!(s.dashboard.title, "Lab 2");
}

#[test]
fn store_does_not_overwrite_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    std::fs::write(&path, LAB).unwrap();
    let store = store::LabStore::open(dir.path().to_path_buf());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), LAB);
    assert_eq!(store.snapshot().dashboard.title, "Home lab");
}

// ---------- several files (include) ----------

/// Writes files into a temp folder: [(relative path, content)].
fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (rel, text) in files {
        let p = dir.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir
}

fn load_dir(dir: &tempfile::TempDir) -> Outcome {
    load(&dir.path().join(FILE_NAME)).outcome
}

#[test]
fn includes_merge_groups_in_order() {
    let dir = folder(&[
        (
            FILE_NAME,
            "title: Lab\ninclude:\n  - lab/infra.yaml\n  - lab/media/*.yaml\ngroups:\n  - name: Home\n    services: [{name: HA, url: 'http://ha.lan'}]\n",
        ),
        (
            "lab/infra.yaml",
            "groups:\n  - name: Infrastructure\n    services: [{name: PVE, url: 'https://pve.lan'}]\nbookmarks:\n  - {name: Router, url: 'http://192.168.1.1'}\n",
        ),
        (
            "lab/media/b-arr.yaml",
            "groups:\n  - name: Media\n    services: [{name: Sonarr, url: 'http://sonarr.lan'}]\n",
        ),
        (
            "lab/media/a-jellyfin.yaml",
            "groups:\n  - name: Media\n    icon: film\n    services: [{name: Jellyfin, url: 'http://jf.lan'}]\n",
        ),
        ("lab/media/notes.txt", "not yaml, ignored"),
    ]);
    let (d, w) = load_dir(&dir).unwrap();
    assert!(w.is_empty(), "{w:?}");
    let names: Vec<_> = d.groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names, ["Home", "Infrastructure", "Media"], "own groups first, then includes in order");
    let media: Vec<_> = d.groups[2].services.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(media, ["Jellyfin", "Sonarr"], "glob matches are read in name order and merged");
    assert_eq!(d.groups[2].icon.as_deref(), Some("film"));
    assert_eq!(d.bookmarks.len(), 1);
    assert_eq!(d.title, "Lab");
}

#[test]
fn nested_includes_are_relative_to_their_file() {
    let dir = folder(&[
        (FILE_NAME, "include: [lab/all.yaml]\n"),
        ("lab/all.yaml", "include: [media.yaml]\n"),
        ("lab/media.yaml", "groups:\n  - name: Media\n    services: [{name: Plex, url: 'http://plex.lan'}]\n"),
    ]);
    assert_eq!(load_dir(&dir).unwrap().0.service_count(), 1);
}

#[test]
fn problems_name_the_file_and_line() {
    let dir = folder(&[
        (FILE_NAME, "include: [lab/media.yaml]\n"),
        ("lab/media.yaml", "groups:\n  - name: Media\n    services:\n      - name: Bad\n        url: ftp://x\n"),
    ]);
    let e = load_dir(&dir).unwrap_err();
    assert_eq!(e[0].file.as_deref(), Some("lab/media.yaml"));
    assert_eq!(e[0].line, Some(5));
    assert!(e[0].to_string().starts_with("lab/media.yaml: line 5"), "{}", e[0]);

    let dir =
        folder(&[(FILE_NAME, "include: [lab/x.yaml]\n"), ("lab/x.yaml", "groups:\n  - name: A\n    servces: []\n")]);
    let e = load_dir(&dir).unwrap_err();
    assert_eq!((e[0].file.as_deref(), e[0].line), (Some("lab/x.yaml"), Some(3)), "{e:?}");
}

#[test]
fn a_missing_include_is_an_error_at_its_line() {
    let dir = folder(&[(FILE_NAME, "title: x\ninclude:\n  - lab/nope.yaml\n")]);
    let e = load_dir(&dir).unwrap_err();
    assert!(e[0].message.contains("does not exist"), "{e:?}");
    assert_eq!((e[0].file.as_deref(), e[0].line), (Some(FILE_NAME), Some(3)));
}

#[test]
fn includes_cannot_leave_the_folder() {
    let outer = folder(&[("secret.yaml", "groups:\n  - name: Leak\n    services: [{name: S, url: 'http://s'}]\n")]);
    let inner = outer.path().join("conf");
    std::fs::create_dir(&inner).unwrap();
    for bad in
        ["../secret.yaml", "lab/../../secret.yaml", "/etc/passwd.yaml", "C:/Windows/x.yaml", r"\\server\share\x.yaml"]
    {
        std::fs::write(inner.join(FILE_NAME), format!("include: ['{bad}']\n")).unwrap();
        let e = load(&inner.join(FILE_NAME)).outcome.unwrap_err();
        assert!(e[0].message.contains("outside the config folder"), "{bad}: {e:?}");
    }
    std::fs::write(inner.join(FILE_NAME), "include: ['../*.yaml']\n").unwrap();
    assert!(load(&inner.join(FILE_NAME)).outcome.is_err(), "globs cannot climb out either");
}

#[cfg(unix)]
#[test]
fn symlinks_cannot_leave_the_folder() {
    let outer = folder(&[("secret.yaml", "groups:\n  - name: Leak\n")]);
    let inner = outer.path().join("conf");
    std::fs::create_dir(&inner).unwrap();
    std::os::unix::fs::symlink(outer.path().join("secret.yaml"), inner.join("link.yaml")).unwrap();
    std::fs::write(inner.join(FILE_NAME), "include: [link.yaml]\n").unwrap();
    let e = load(&inner.join(FILE_NAME)).outcome.unwrap_err();
    assert!(e[0].message.contains("outside the config folder"), "{e:?}");
}

#[test]
fn loops_and_odd_entries_are_reported() {
    let dir = folder(&[
        (FILE_NAME, "include: [a.yaml]\n"),
        ("a.yaml", "include: [b.yaml]\n"),
        ("b.yaml", "include: [a.yaml]\n"),
    ]);
    let e = load_dir(&dir).unwrap_err();
    assert!(e[0].message.contains("loop"), "{e:?}");

    let dir = folder(&[(FILE_NAME, "include: [notes.txt, '']\n"), ("notes.txt", "x")]);
    let e = load_dir(&dir).unwrap_err();
    assert!(e.iter().any(|p| p.message.contains("not a .yaml")), "{e:?}");
    assert!(e.iter().any(|p| p.message.contains("empty")), "{e:?}");
}

#[test]
fn soft_problems_with_includes_are_warnings() {
    let dir = folder(&[
        (FILE_NAME, "include: ['lab/*.yaml', lab/a.yaml, 'empty/*.yaml']\n"),
        ("lab/a.yaml", "title: Not here\n"),
    ]);
    let (_, w) = load_dir(&dir).unwrap();
    let all: Vec<String> = w.iter().map(|p| p.to_string()).collect();
    assert!(all.iter().any(|m| m.contains("matches no files")), "{all:?}");
    assert!(all.iter().any(|m| m.contains("more than once")), "{all:?}");
    assert!(all.iter().any(|m| m.contains("Only the main config file sets the title")), "{all:?}");
}

#[test]
fn the_same_service_twice_across_files_is_an_error() {
    let dir = folder(&[
        (FILE_NAME, "include: [a.yaml]\ngroups:\n  - name: Media\n    services: [{name: Plex, url: 'http://a'}]\n"),
        ("a.yaml", "groups:\n  - name: media\n    services: [{name: plex, url: 'http://b'}]\n"),
    ]);
    let e = load_dir(&dir).unwrap_err();
    assert!(e[0].message.contains("two services"), "{e:?}");
    assert_eq!(e[0].file.as_deref(), Some("a.yaml"));
}

#[test]
fn store_reloads_when_an_included_file_changes_or_appears() {
    let dir = folder(&[
        (FILE_NAME, "include: ['lab/*.yaml']\n"),
        ("lab/a.yaml", "groups:\n  - name: A\n    services: [{name: One, url: 'http://1'}]\n"),
    ]);
    let store = store::LabStore::open(dir.path().to_path_buf());
    assert_eq!(store.snapshot().dashboard.service_count(), 1);
    assert_eq!(store.snapshot().files, 2);
    assert!(!store.reload());

    std::fs::write(
        dir.path().join("lab/a.yaml"),
        "groups:\n  - name: A\n    services: [{name: One, url: 'http://1'}, {name: Two, url: 'http://2'}]\n",
    )
    .unwrap();
    assert!(store.reload(), "an edit to an included file reloads");
    assert_eq!(store.snapshot().dashboard.service_count(), 2);

    std::fs::write(
        dir.path().join("lab/b.yaml"),
        "groups:\n  - name: B\n    services: [{name: Three, url: 'http://3'}]\n",
    )
    .unwrap();
    assert!(store.reload(), "a new file matching the glob reloads");
    let s = store.snapshot();
    assert_eq!(s.dashboard.service_count(), 3);
    assert_eq!(s.files, 3);

    std::fs::write(dir.path().join("lab/b.yaml"), "groups: [oops\n").unwrap();
    assert!(store.reload());
    let s = store.snapshot();
    assert_eq!(s.dashboard.service_count(), 3, "last good version kept");
    assert_eq!(s.errors[0].file.as_deref(), Some("lab/b.yaml"));
}

// ---------- file names ----------

#[test]
fn config_yaml_works_too_and_both_names_warn() {
    let dir = folder(&[(ALT_FILE_NAME, "title: Long name\n")]);
    let store = store::LabStore::open(dir.path().to_path_buf());
    assert_eq!(store.snapshot().dashboard.title, "Long name");
    assert!(store.path().ends_with(ALT_FILE_NAME));
    assert!(!dir.path().join(FILE_NAME).exists(), "no starter is written when config.yaml exists");

    std::fs::write(dir.path().join(FILE_NAME), "title: Short name\n").unwrap();
    assert!(store.reload(), "a new config.yml is noticed");
    let s = store.snapshot();
    assert_eq!(s.dashboard.title, "Short name", "config.yml wins");
    assert!(s.warnings[0].message.contains("Both config.yml and config.yaml exist"), "{:?}", s.warnings);
}

#[test]
fn a_missing_main_file_explains_what_to_do() {
    let dir = folder(&[(FILE_NAME, "title: x\n")]);
    let store = store::LabStore::open(dir.path().to_path_buf());
    std::fs::remove_file(dir.path().join(FILE_NAME)).unwrap();
    assert!(store.reload());
    let e = &store.snapshot().errors;
    assert_eq!(e.len(), 1, "{e:?}");
    assert!(e[0].message.starts_with("There is no config.yml in"), "{}", e[0].message);
    assert!(e[0].message.contains("user 10001"), "{}", e[0].message);
}

// ---------- check: in the config ----------

#[test]
fn checks_come_from_the_config() {
    let (d, _) = ok(
        "groups:\n  - name: A\n    services:\n      - {name: Web, url: 'http://web.lan'}\n      - {name: Off, url: 'http://off.lan', check: false}\n      - {name: Db, url: 'http://db.lan', check: {type: tcp, url: 'db.lan:5432'}}\n",
    );
    let s = &d.groups[0].services;
    assert!(s[0].checked && s[0].check.is_some());
    assert!(!s[1].checked && s[1].check.is_none());
    assert_eq!(s[2].check.as_ref().unwrap().probe.target(), "db.lan:5432");
}

#[test]
fn check_mistakes_point_at_the_service() {
    let e = errs(
        "groups:\n  - name: A\n    services:\n      - name: Web\n        url: 'http://web.lan'\n        check: {interval: 1s}\n",
    );
    assert_eq!(e[0].line, Some(4), "{e:?}");
    assert!(e[0].message.contains("The check of \"Web\"") && e[0].message.contains("10s and 1h"), "{}", e[0].message);

    let e = errs(
        "groups:\n  - name: A\n    services:\n      - name: Web\n        url: 'http://web.lan'\n        check: {intervall: 30s}\n",
    );
    assert!(e[0].message.contains("`check` must be false, an address, or a block"), "{}", e[0].message);
}

#[test]
fn docker_section() {
    let (d, _) = ok("docker:\n  group: Apps\n  host: NAS.lan\n  suggest: false\n");
    assert_eq!(d.docker, DockerSpec { group: "Apps".into(), host: Some("nas.lan".into()), suggest: false });
    assert_eq!(ok("title: x\n").0.docker, DockerSpec::default());
    let e = errs("docker:\n  host: http://nas.lan:8080\n");
    assert!(e[0].message.contains("bare host name"), "{e:?}");
    let e = errs(&format!("docker:\n  group: {}\n", "g".repeat(61)));
    assert!(e[0].message.contains("docker.group"), "{e:?}");
}

#[test]
fn container_checks() {
    let svc = |check: &str| {
        format!(
            "groups:\n  - name: A\n    services:\n      - name: B\n        url: http://b.lan\n        check: {check}\n"
        )
    };
    let (d, _) = ok(&svc("{ type: container, container: /b-1 }"));
    let spec = d.groups[0].services[0].check.clone().unwrap();
    assert_eq!(spec.probe, check::Probe::Container { name: "b-1".into() });
    assert_eq!(spec.probe.target(), "container b-1");
    for (bad, says) in [
        ("{ type: container }", "needs `container"),
        ("{ container: b }", "goes with `type: container`"),
        ("{ type: container, container: b, url: http://x.lan }", "takes only"),
        ("{ type: container, container: \"b c\" }", "not a container name"),
    ] {
        let e = errs(&svc(bad));
        assert!(e[0].message.contains(says), "{bad}: {e:?}");
    }
}
