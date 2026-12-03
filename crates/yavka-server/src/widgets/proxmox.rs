//! Proxmox VE: VMs and containers running, and the nodes' CPU and memory,
//! from one call to /cluster/resources with an API token.

use serde_json::Value;

use super::{Ctx, Field, Tone, pct};

pub async fn read(ctx: &Ctx<'_>) -> Result<Vec<Field>, String> {
    let key = ctx.key()?;
    if !(key.contains('!') && key.contains('=')) {
        return Err(
            "A Proxmox `key` is an API token written as user@realm!tokenid=secret, like root@pam!yavka=1234-abcd."
                .into(),
        );
    }
    let auth = format!("PVEAPIToken={key}");
    let v = ctx.get("/api2/json/cluster/resources", &[("Authorization", auth.as_str())]).await?;
    let data = v["data"]
        .as_array()
        .ok_or("Proxmox answered without a resource list. Is `url` the Proxmox address (port 8006)?")?;
    if data.is_empty() {
        return Err(
            "Proxmox lists nothing for this token. Give it the PVEAuditor role on / (Datacenter, Permissions).".into(),
        );
    }
    Ok(fields(data))
}

pub fn fields(data: &[Value]) -> Vec<Field> {
    let of = |t: &'static str| data.iter().filter(move |r| r["type"] == t && r["template"].as_u64() != Some(1));
    let running = |t: &'static str, on: &str| (of(t).filter(|r| r["status"] == on).count(), of(t).count());
    let (nodes_on, nodes) = running("node", "online");
    let (vms_on, vms) = running("qemu", "running");
    let (cts_on, cts) = running("lxc", "running");
    let mut out = vec![];
    if nodes > 1 || nodes_on < nodes {
        out.push(Field::new("Nodes", format!("{nodes_on}/{nodes}")).tone((nodes_on < nodes).then_some(Tone::Bad)));
    }
    if vms > 0 {
        out.push(Field::new("VMs", format!("{vms_on}/{vms}")));
    }
    if cts > 0 {
        out.push(Field::new("LXC", format!("{cts_on}/{cts}")));
    }
    // Across online nodes, weighted by their size.
    let online: Vec<&Value> = of("node").filter(|n| n["status"] == "online").collect();
    let cores: f64 = online.iter().filter_map(|n| n["maxcpu"].as_f64()).sum();
    if cores > 0.0 {
        let busy: f64 = online.iter().filter_map(|n| Some(n["cpu"].as_f64()? * n["maxcpu"].as_f64()?)).sum();
        out.push(Field::new("CPU", pct(busy / cores * 100.0)).tone(load(busy / cores)));
    }
    let max: f64 = online.iter().filter_map(|n| n["maxmem"].as_f64()).sum();
    if max > 0.0 {
        let used: f64 = online.iter().filter_map(|n| n["mem"].as_f64()).sum();
        out.push(Field::new("Memory", pct(used / max * 100.0)).tone(load(used / max)));
    }
    out
}

fn load(share: f64) -> Option<Tone> {
    if share >= 0.9 {
        Some(Tone::Bad)
    } else if share >= 0.75 {
        Some(Tone::Warn)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn guests_and_load() {
        let g = 1u64 << 30;
        let mut data = vec![
            json!({ "type": "node", "status": "online", "cpu": 0.1, "maxcpu": 16, "mem": 40 * g, "maxmem": 64 * g }),
            json!({ "type": "node", "status": "online", "cpu": 0.4, "maxcpu": 8, "mem": 20 * g, "maxmem": 32 * g }),
            json!({ "type": "qemu", "status": "running" }),
            json!({ "type": "qemu", "status": "stopped" }),
            json!({ "type": "qemu", "status": "stopped", "template": 1 }),
            json!({ "type": "storage", "status": "available" }),
        ];
        let vals = |d: &[Value]| fields(d).into_iter().map(|f| (f.label, f.value, f.tone)).collect::<Vec<_>>();
        let s = |a: &str, b: &str| (a.to_string(), b.to_string(), None);
        assert_eq!(vals(&data), [s("Nodes", "2/2"), s("VMs", "1/2"), s("CPU", "20%"), s("Memory", "62.5%")]);
        data[1]["status"] = json!("offline");
        let v = vals(&data);
        assert_eq!(v[0], ("Nodes".into(), "1/2".into(), Some(Tone::Bad)));
        assert_eq!(v[3], ("Memory".into(), "62.5%".into(), None), "only online nodes count");
        let one = [json!({ "type": "node", "status": "online", "cpu": 0.95, "maxcpu": 4, "mem": 1, "maxmem": 2 })];
        assert_eq!(vals(&one), [("CPU".into(), "95%".into(), Some(Tone::Bad)), s("Memory", "50%")]);
    }
}
