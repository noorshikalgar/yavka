//! Reading the host from Linux's /proc and /sys. The roots are folders, so
//! a container can read the host's (mounted at /host/proc) and tests can
//! read fake ones. Every parser takes text and never panics on odd input.

use std::path::{Path, PathBuf};

/// CPU time counters from the first line of /proc/stat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CpuTicks {
    pub busy: u64,
    pub total: u64,
}

pub fn parse_cpu(stat: &str) -> Option<CpuTicks> {
    let line = stat.lines().find(|l| l.starts_with("cpu "))?;
    let v: Vec<u64> = line.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
    if v.len() < 4 {
        return None;
    }
    // user nice system idle iowait irq softirq steal (guest is inside user)
    let idle = v[3] + v.get(4).copied().unwrap_or(0);
    let total: u64 = v.iter().take(8).sum();
    Some(CpuTicks { busy: total.saturating_sub(idle), total })
}

pub fn cores(stat: &str) -> usize {
    stat.lines().filter(|l| l.starts_with("cpu") && l.as_bytes().get(3).is_some_and(u8::is_ascii_digit)).count()
}

/// Busy share between two samples, 0 to 100.
pub fn cpu_pct(prev: CpuTicks, now: CpuTicks) -> Option<f64> {
    let total = now.total.checked_sub(prev.total)?;
    let busy = now.busy.checked_sub(prev.busy)?;
    (total > 0).then(|| (100.0 * busy as f64 / total as f64).clamp(0.0, 100.0))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
}

/// Bytes, from /proc/meminfo (which counts in kB).
pub fn parse_meminfo(text: &str) -> Option<Memory> {
    let get = |key: &str| {
        text.lines()
            .find(|l| l.starts_with(key) && l[key.len()..].starts_with(':'))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|n| n.parse::<u64>().ok())
            .map(|kb| kb * 1024)
    };
    let total = get("MemTotal")?;
    // Old kernels have no MemAvailable: free + caches is close enough.
    let available = get("MemAvailable")
        .or_else(|| Some(get("MemFree")? + get("Cached").unwrap_or(0) + get("Buffers").unwrap_or(0)))?;
    Some(Memory { total, available: available.min(total) })
}

pub fn parse_loadavg(text: &str) -> Option<[f64; 3]> {
    let v: Vec<f64> = text.split_whitespace().take(3).filter_map(|x| x.parse().ok()).collect();
    (v.len() == 3).then(|| [v[0], v[1], v[2]])
}

pub fn parse_uptime(text: &str) -> Option<u64> {
    text.split_whitespace().next()?.parse::<f64>().ok().map(|s| s as u64)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetCounters {
    pub iface: String,
    pub rx: u64,
    pub tx: u64,
}

/// Every interface's byte counters from /proc/net/dev.
pub fn parse_net_dev(text: &str) -> Vec<NetCounters> {
    text.lines()
        .skip(2)
        .filter_map(|l| {
            let (name, rest) = l.split_once(':')?;
            let v: Vec<u64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            (v.len() >= 9).then(|| NetCounters { iface: name.trim().to_string(), rx: v[0], tx: v[8] })
        })
        .collect()
}

/// Virtual interfaces that are not "the network" of the machine.
pub fn is_virtual(iface: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "lo",
        "docker",
        "br-",
        "veth",
        "virbr",
        "vnet",
        "tap",
        "tun",
        "fwbr",
        "fwpr",
        "fwln",
        "cni",
        "flannel",
        "cali",
        "kube",
        "zt",
        "tailscale",
        "wg",
    ];
    PREFIXES.iter().any(|p| iface.starts_with(p))
}

/// The interface to show: the one asked for, else the busiest real one.
pub fn pick_iface<'a>(all: &'a [NetCounters], wanted: Option<&str>) -> Option<&'a NetCounters> {
    if let Some(w) = wanted {
        return all.iter().find(|n| n.iface == w);
    }
    all.iter()
        .filter(|n| !is_virtual(&n.iface))
        .max_by_key(|n| n.rx + n.tx)
        .or_else(|| all.iter().find(|n| n.iface != "lo"))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Temp {
    pub label: String,
    pub celsius: f64,
}

/// Sensor kinds that mean "the CPU", in order of preference.
const CPU_SENSORS: &[&str] =
    &["coretemp", "k10temp", "zenpower", "cpu_thermal", "x86_pkg_temp", "soc_thermal", "cpu-thermal"];

/// The most telling temperature: the CPU's if there is one, else the hottest.
pub fn read_temp(sys: &Path) -> Option<Temp> {
    let mut found: Vec<(usize, Temp)> = vec![];
    // hwmon: /sys/class/hwmon/hwmon*/{name,temp*_input}
    if let Ok(dirs) = std::fs::read_dir(sys.join("class/hwmon")) {
        for d in dirs.flatten() {
            let dir = d.path();
            let name = std::fs::read_to_string(dir.join("name")).unwrap_or_default().trim().to_string();
            let Ok(files) = std::fs::read_dir(&dir) else { continue };
            for f in files.flatten() {
                let file = f.file_name().to_string_lossy().to_string();
                if file.starts_with("temp")
                    && file.ends_with("_input")
                    && let Some(c) = read_millidegrees(&f.path())
                {
                    found.push((rank(&name), Temp { label: name.clone(), celsius: c }));
                }
            }
        }
    }
    // thermal zones: /sys/class/thermal/thermal_zone*/{type,temp}
    if let Ok(dirs) = std::fs::read_dir(sys.join("class/thermal")) {
        for d in dirs.flatten().filter(|d| d.file_name().to_string_lossy().starts_with("thermal_zone")) {
            let kind = std::fs::read_to_string(d.path().join("type")).unwrap_or_default().trim().to_string();
            if let Some(c) = read_millidegrees(&d.path().join("temp")) {
                found.push((rank(&kind), Temp { label: kind, celsius: c }));
            }
        }
    }
    found.retain(|(_, t)| (-30.0..=130.0).contains(&t.celsius));
    let best_rank = found.iter().map(|(r, _)| *r).min()?;
    found.into_iter().filter(|(r, _)| *r == best_rank).map(|(_, t)| t).max_by(|a, b| a.celsius.total_cmp(&b.celsius))
}

fn rank(name: &str) -> usize {
    CPU_SENSORS.iter().position(|s| name.eq_ignore_ascii_case(s)).unwrap_or(CPU_SENSORS.len())
}

fn read_millidegrees(p: &Path) -> Option<f64> {
    let v: f64 = std::fs::read_to_string(p).ok()?.trim().parse().ok()?;
    Some(v / 1000.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskSpace {
    pub total: u64,
    pub used: u64,
}

/// How full the file system holding `path` is.
#[cfg(unix)]
pub fn disk_space(path: &Path) -> Result<DiskSpace, String> {
    let s = rustix::fs::statvfs(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let block = s.f_frsize.max(1);
    // Like df: the size is what is used plus what normal users may still
    // fill, leaving out the blocks kept back for root.
    let used = s.f_blocks.saturating_sub(s.f_bfree).saturating_mul(block);
    let available = s.f_bavail.saturating_mul(block);
    Ok(DiskSpace { total: used.saturating_add(available), used })
}

#[cfg(not(unix))]
pub fn disk_space(path: &Path) -> Result<DiskSpace, String> {
    Err(format!("disk space is read on Linux; this server runs on another system ({})", path.display()))
}

/// The /proc and /sys roots to read.
#[derive(Debug, Clone)]
pub struct Roots {
    pub proc: PathBuf,
    pub sys: PathBuf,
}

impl Roots {
    /// The host's network is in PID 1's namespace when the host's /proc is
    /// mounted; with the container's own /proc, PID 1 is Yavka itself.
    pub fn net_dev(&self) -> PathBuf {
        self.proc.join("1/net/dev")
    }

    /// Whether these look like the host's own /proc (mounted into the
    /// container) rather than the container's.
    pub fn is_host_proc(&self) -> bool {
        self.proc != Path::new("/proc")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &str = "cpu  4705 356 584 3699 23 23 0 0 0 0\ncpu0 1393280 32966 572056 13343292 6130 0 17875 0 23933 0\ncpu1 1 2 3 4 5 6 7 8 9 0\nintr 1462898\n";

    #[test]
    fn cpu() {
        let t = parse_cpu(STAT).unwrap();
        assert_eq!(t.total, 4705 + 356 + 584 + 3699 + 23 + 23);
        assert_eq!(t.busy, t.total - 3699 - 23);
        assert_eq!(cores(STAT), 2);
        let a = CpuTicks { busy: 100, total: 1000 };
        let b = CpuTicks { busy: 350, total: 2000 };
        assert_eq!(cpu_pct(a, b), Some(25.0));
        assert_eq!(cpu_pct(b, a), None, "counters went backwards (a restart): no reading");
        assert_eq!(cpu_pct(a, a), None);
        assert!(parse_cpu("garbage").is_none());
    }

    #[test]
    fn memory() {
        let m = parse_meminfo(
            "MemTotal:       16303428 kB\nMemFree:          891256 kB\nMemAvailable:   10234567 kB\nBuffers: 1 kB\n",
        )
        .unwrap();
        assert_eq!(m.total, 16303428 * 1024);
        assert_eq!(m.available, 10234567 * 1024);
        let old = parse_meminfo("MemTotal: 1000 kB\nMemFree: 100 kB\nCached: 300 kB\nBuffers: 50 kB\n").unwrap();
        assert_eq!(old.available, 450 * 1024);
        assert!(parse_meminfo("").is_none());
    }

    #[test]
    fn load_and_uptime() {
        assert_eq!(parse_loadavg("1.84 1.20 0.98 2/543 12345\n"), Some([1.84, 1.20, 0.98]));
        assert_eq!(parse_uptime("3542401.21 13700000.00\n"), Some(3542401));
        assert_eq!(parse_loadavg("x"), None);
    }

    const NET: &str = "Inter-|   Receive                                                |  Transmit\n face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed\n    lo: 1000 10 0 0 0 0 0 0 1000 10 0 0 0 0 0 0\n  eno1: 987654321 100 0 0 0 0 0 0 123456789 50 0 0 0 0 0 0\ndocker0: 99999999999 1 0 0 0 0 0 0 99999999999 1 0 0 0 0 0 0\n  wlan0: 500 1 0 0 0 0 0 0 600 1 0 0 0 0 0 0\n";

    #[test]
    fn network() {
        let all = parse_net_dev(NET);
        assert_eq!(all.len(), 4);
        assert_eq!(all[1], NetCounters { iface: "eno1".into(), rx: 987654321, tx: 123456789 });
        assert_eq!(pick_iface(&all, None).unwrap().iface, "eno1", "the busiest real interface, not docker0");
        assert_eq!(pick_iface(&all, Some("wlan0")).unwrap().iface, "wlan0");
        assert!(pick_iface(&all, Some("nope")).is_none());
        assert!(is_virtual("veth1a2b") && is_virtual("br-123") && !is_virtual("enp3s0"));
    }

    #[test]
    fn temperatures_prefer_the_cpu() {
        let sys = tempfile::tempdir().unwrap();
        let hw = |n: &str, name: &str, temps: &[i64]| {
            let d = sys.path().join("class/hwmon").join(n);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("name"), format!("{name}\n")).unwrap();
            for (i, t) in temps.iter().enumerate() {
                std::fs::write(d.join(format!("temp{}_input", i + 1)), t.to_string()).unwrap();
            }
        };
        hw("hwmon0", "nvme", &[61000]);
        hw("hwmon1", "coretemp", &[48000, 52000, 50000]);
        hw("hwmon2", "acpitz", &[200000]); // a broken sensor: ignored
        let t = read_temp(sys.path()).unwrap();
        assert_eq!((t.label.as_str(), t.celsius), ("coretemp", 52.0));

        let pi = tempfile::tempdir().unwrap();
        let z = pi.path().join("class/thermal/thermal_zone0");
        std::fs::create_dir_all(&z).unwrap();
        std::fs::write(z.join("type"), "cpu-thermal\n").unwrap();
        std::fs::write(z.join("temp"), "47236\n").unwrap();
        assert_eq!(read_temp(pi.path()).unwrap().celsius, 47.236, "a Raspberry Pi's thermal zone");

        assert!(read_temp(tempfile::tempdir().unwrap().path()).is_none(), "no sensors (e.g. a VM)");
    }
}
