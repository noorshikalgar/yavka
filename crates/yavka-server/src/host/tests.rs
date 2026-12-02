use std::path::Path;
use std::sync::Arc;

use super::read::Roots;
use super::*;

/// A fake /proc and /sys, with counters that can be moved forward.
struct Fake {
    dir: tempfile::TempDir,
}

impl Fake {
    fn new() -> Self {
        let f = Self { dir: tempfile::tempdir().unwrap() };
        let p = f.proc();
        std::fs::create_dir_all(p.join("1/net")).unwrap();
        std::fs::write(p.join("meminfo"), "MemTotal: 16000000 kB\nMemFree: 1000000 kB\nMemAvailable: 6000000 kB\n")
            .unwrap();
        std::fs::write(p.join("loadavg"), "1.84 1.20 0.98 2/543 12345\n").unwrap();
        std::fs::write(p.join("uptime"), "3542401.21 13700000.00\n").unwrap();
        let hw = f.dir.path().join("sys/class/hwmon/hwmon0");
        std::fs::create_dir_all(&hw).unwrap();
        std::fs::write(hw.join("name"), "k10temp\n").unwrap();
        std::fs::write(hw.join("temp1_input"), "52125\n").unwrap();
        f.set(1000, 9000, 1_000_000, 500_000);
        f
    }
    fn proc(&self) -> std::path::PathBuf {
        self.dir.path().join("proc")
    }
    fn roots(&self) -> Roots {
        Roots { proc: self.proc(), sys: self.dir.path().join("sys") }
    }
    /// busy and idle CPU ticks, and eno1's rx/tx byte counters.
    fn set(&self, busy: u64, idle: u64, rx: u64, tx: u64) {
        std::fs::write(
            self.proc().join("stat"),
            format!("cpu  {busy} 0 0 {idle} 0 0 0 0 0 0\ncpu0 1 0 0 1\ncpu1 1 0 0 1\n"),
        )
        .unwrap();
        let dev = format!(
            "Inter-| Receive | Transmit\n face |bytes packets errs drop fifo frame compressed multicast|bytes packets\n    lo: 5 0 0 0 0 0 0 0 5 0 0 0 0 0 0 0\n  eno1: {rx} 0 0 0 0 0 0 0 {tx} 0 0 0 0 0 0 0\n"
        );
        std::fs::write(self.proc().join("1/net/dev"), dev).unwrap();
    }
}

async fn lab_with(yaml: &str) -> (Arc<crate::lab::store::LabStore>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config.yml"), yaml).unwrap();
    (Arc::new(crate::lab::store::LabStore::open(dir.path().to_path_buf())), dir)
}

#[tokio::test]
async fn reads_a_host() {
    let fake = Fake::new();
    let (lab, cfg) = lab_with("host:\n  name: pve-alpha\n").await;
    let host = Host::new(fake.roots(), cfg.path().to_path_buf(), lab);

    let s = host.sample();
    assert!(s.available, "{:?}", s.reason);
    assert_eq!(s.name, "pve-alpha");
    assert_eq!(s.uptime_s, Some(3542401));
    let cpu = s.cpu.as_ref().unwrap();
    assert_eq!((cpu.pct, cpu.cores, cpu.load), (None, 2, Some([1.84, 1.20, 0.98])), "no CPU % from one sample");
    let m = s.memory.as_ref().unwrap();
    assert_eq!(m.total, 16_000_000 * 1024);
    assert_eq!(m.used, 10_000_000 * 1024);
    assert!((m.pct - 62.5).abs() < 0.01);
    assert_eq!(s.temp, Some(Temp { celsius: 52.1, label: "k10temp".into() }));
    let n = s.network.as_ref().unwrap();
    assert_eq!((n.iface.as_str(), n.rx_bps, n.host_view), ("eno1", None, true));
    assert_eq!(s.disks.len(), 1, "the data folder's disk by default");
    assert_eq!(s.disks[0].name, "Data");
    if cfg!(unix) {
        assert!(s.disks[0].total.is_some_and(|t| t > 0), "{:?}", s.disks[0]);
    } else {
        assert!(s.disks[0].error.is_some());
    }

    // Five seconds later, more ticks and bytes.
    fake.set(1000 + 300, 9000 + 700, 1_000_000 + 50_000, 500_000 + 10_000);
    let s = host.sample();
    let pct = s.cpu.as_ref().unwrap().pct.unwrap();
    assert!((pct - 30.0).abs() < 0.01, "300 busy of 1000 ticks: {pct}");
    let n = s.network.as_ref().unwrap();
    assert!(n.rx_bps.unwrap() > 0.0 && n.tx_bps.unwrap() > 0.0);
    assert_eq!(s.history.t.len(), 2);
    assert_eq!(s.history.cpu[1], Some(pct));
}

#[tokio::test]
async fn counters_that_go_backwards_give_no_reading() {
    let fake = Fake::new();
    let (lab, cfg) = lab_with("").await;
    let host = Host::new(fake.roots(), cfg.path().to_path_buf(), lab);
    host.sample();
    fake.set(10, 10, 10, 10); // e.g. the interface was reset
    let s = host.sample();
    assert_eq!(s.cpu.as_ref().unwrap().pct, None);
    assert_eq!(s.network.as_ref().unwrap().rx_bps, None);
}

#[tokio::test]
async fn history_keeps_fifteen_minutes() {
    let fake = Fake::new();
    let (lab, cfg) = lab_with("").await;
    let host = Host::new(fake.roots(), cfg.path().to_path_buf(), lab);
    for _ in 0..(KEEP + 20) {
        host.sample();
    }
    assert_eq!(host.latest().unwrap().history.t.len(), KEEP);
}

#[tokio::test]
async fn config_picks_disks_interface_and_hides_the_panel() {
    let fake = Fake::new();
    let disk = tempfile::tempdir().unwrap();
    let yaml = format!(
        "host:\n  disks:\n    - {{name: Tank, path: '{}'}}\n    - /does/not/exist\n  network: lo\n",
        disk.path().display().to_string().replace('\\', "/")
    );
    let (lab, cfg) = lab_with(&yaml).await;
    assert!(lab.snapshot().errors.is_empty(), "{:?}", lab.snapshot().errors);
    let host = Host::new(fake.roots(), cfg.path().to_path_buf(), lab.clone());
    let s = host.sample();
    assert_eq!(s.disks.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Tank", "exist"]);
    assert!(s.disks[1].error.is_some(), "a missing disk says so instead of failing the panel");
    assert_eq!(s.network.as_ref().unwrap().iface, "lo", "the interface asked for");

    std::fs::write(cfg.path().join("config.yml"), "host:\n  show: false\n").unwrap();
    lab.reload();
    assert!(!host.sample().show);
}

#[tokio::test]
async fn no_proc_means_a_clear_reason() {
    let (lab, cfg) = lab_with("").await;
    let host = Host::new(
        Roots { proc: Path::new("/definitely/not/proc").into(), sys: "/nope".into() },
        cfg.path().to_path_buf(),
        lab,
    );
    let s = host.sample();
    assert!(!s.available);
    let why = s.reason.clone().unwrap();
    assert!(why.contains("/proc") || why.contains("Cannot read"), "{why}");
}

#[test]
fn the_container_view_is_told_apart() {
    assert!(!Roots { proc: "/proc".into(), sys: "/sys".into() }.is_host_proc());
    assert!(Roots { proc: "/host/proc".into(), sys: "/sys".into() }.is_host_proc());
}

#[test]
fn host_config_mistakes() {
    for (yaml, what) in [
        ("host:\n  disks: [relative/path]\n", "full path"),
        ("host:\n  network: 'eth0; rm -rf'\n", "interface name"),
        ("host:\n  colour: red\n", "colour"),
    ] {
        let e = crate::lab::parse(yaml).expect_err(yaml);
        assert!(e[0].message.contains(what), "{yaml}: {}", e[0].message);
    }
    let (d, _) = crate::lab::parse("host:\n  name: nas\n  disks: [/, {name: Media, path: /mnt/media}]\n").unwrap();
    assert_eq!(d.host.name, "nas");
    assert_eq!(d.host.disks[0].0, "Root");
    assert_eq!(d.host.disks[1].0, "Media");
}
