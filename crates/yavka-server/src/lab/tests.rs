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
    let e = errs("groups:\n  - name: A\n  - name: a\n");
    assert!(e[0].message.contains("two groups"), "{e:?}");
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
    let store = store::LabStore::open(path.clone());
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
    assert!(s.errors[0].message.contains("missing"), "{:?}", s.errors);
    assert_eq!(s.dashboard.title, "Lab 2");
}

#[test]
fn store_does_not_overwrite_an_existing_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    std::fs::write(&path, LAB).unwrap();
    let store = store::LabStore::open(path.clone());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), LAB);
    assert_eq!(store.snapshot().dashboard.title, "Home lab");
}
