//! TrueNAS (SCALE and CORE, REST API v2.0): pool health, open alerts,
//! uptime and version.

use serde_json::Value;

use super::{Ctx, Field, Tone};

pub async fn read(ctx: &Ctx<'_>) -> Result<Vec<Field>, String> {
    let key = ctx.key()?;
    let auth = format!("Bearer {key}");
    let h = [("Authorization", auth.as_str())];
    let pools = ctx.get("/api/v2.0/pool", &h).await?;
    let alerts = ctx.get("/api/v2.0/alert/list", &h).await?;
    let info = ctx.get("/api/v2.0/system/info", &h).await?;
    Ok(fields(&pools, &alerts, &info))
}

pub fn fields(pools: &Value, alerts: &Value, info: &Value) -> Vec<Field> {
    let pools = pools.as_array().map(Vec::as_slice).unwrap_or_default();
    let healthy = pools.iter().filter(|p| p["healthy"] == true).count();
    let mut out = vec![];
    if !pools.is_empty() {
        let tone = if healthy == pools.len() { Tone::Good } else { Tone::Bad };
        out.push(Field::new("Pools OK", format!("{healthy}/{}", pools.len())).tone(Some(tone)));
    }
    let open: Vec<&str> = alerts
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|a| a["dismissed"] != true)
        .filter_map(|a| a["level"].as_str())
        .filter(|l| !matches!(*l, "INFO" | "NOTICE"))
        .collect();
    let tone = if open.iter().any(|l| matches!(*l, "ERROR" | "CRITICAL" | "ALERT" | "EMERGENCY")) {
        Some(Tone::Bad)
    } else if open.is_empty() {
        None
    } else {
        Some(Tone::Warn)
    };
    out.push(Field::new("Alerts", open.len().to_string()).tone(tone));
    if let Some(s) = info["uptime_seconds"].as_f64() {
        out.push(Field::new("Up for", short_time(s as u64)));
    }
    if let Some(v) = info["version"].as_str() {
        // "TrueNAS-SCALE-25.04.1" -> "25.04.1"
        let v = v.rsplit('-').next().unwrap_or(v);
        out.push(Field::new("Version", v.to_string()));
    }
    out
}

/// 45 min, 6 h, 12 d.
fn short_time(s: u64) -> String {
    match s {
        0..3600 => format!("{} min", s / 60),
        3600..86_400 => format!("{} h", s / 3600),
        _ => format!("{} d", s / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pools_alerts_and_uptime() {
        let f = fields(
            &json!([{ "name": "tank", "healthy": true }, { "name": "backup", "healthy": false, "status": "DEGRADED" }]),
            &json!([
                { "level": "WARNING", "dismissed": false },
                { "level": "INFO", "dismissed": false },
                { "level": "CRITICAL", "dismissed": true }
            ]),
            &json!({ "version": "TrueNAS-SCALE-25.04.1", "uptime_seconds": 864_123.5 }),
        );
        let got: Vec<(&str, &str, Option<Tone>)> =
            f.iter().map(|f| (f.label.as_str(), f.value.as_str(), f.tone)).collect();
        assert_eq!(
            got,
            [
                ("Pools OK", "1/2", Some(Tone::Bad)),
                ("Alerts", "1", Some(Tone::Warn)),
                ("Up for", "10 d", None),
                ("Version", "25.04.1", None)
            ]
        );
        let calm = fields(&json!([{ "healthy": true }]), &json!([]), &json!({ "uptime_seconds": 300 }));
        assert_eq!(calm.iter().map(|f| f.value.as_str()).collect::<Vec<_>>(), ["1/1", "0", "5 min"]);
        assert_eq!(fields(&json!([]), &json!([{ "level": "CRITICAL" }]), &json!({}))[0].tone, Some(Tone::Bad));
    }
}
