//! Uptime Kuma: the monitors on one status page, from its public
//! heartbeat feed (Uptime Kuma has no API key for this; the page is public).

use serde_json::Value;

use super::{Ctx, Field, Tone, count, pct};

pub async fn read(ctx: &Ctx<'_>) -> Result<Vec<Field>, String> {
    let slug = ctx.spec.slug.as_deref().unwrap_or_default();
    let path = format!("/api/status-page/heartbeat/{slug}");
    let r = ctx.call(ctx.request(reqwest::Method::GET, &path), &path).await?;
    if r.status == 404 {
        return Err(format!(
            "Uptime Kuma has no status page \"{slug}\". `slug` is the end of the page's address: /status/<slug>."
        ));
    }
    let v = ctx.ok(r, &path)?;
    if !v["heartbeatList"].is_object() {
        return Err("Uptime Kuma's answer has no heartbeats. Is `url` the Uptime Kuma address?".into());
    }
    Ok(fields(&v))
}

pub fn fields(v: &Value) -> Vec<Field> {
    let (mut up, mut down, mut pending, mut maint) = (0u64, 0u64, 0u64, 0u64);
    if let Some(list) = v["heartbeatList"].as_object() {
        for beats in list.values() {
            // Oldest first; the last beat is the monitor's state now.
            match beats.as_array().and_then(|b| b.last()).and_then(|b| b["status"].as_u64()) {
                Some(1) => up += 1,
                Some(0) => down += 1,
                Some(3) => maint += 1,
                _ => pending += 1,
            }
        }
    }
    let ratios: Vec<f64> = v["uptimeList"]
        .as_object()
        .map(|m| m.iter().filter(|(k, _)| k.ends_with("_24")).filter_map(|(_, r)| r.as_f64()).collect())
        .unwrap_or_default();
    let mut out = vec![
        Field::new("Up", count(up)).tone((up > 0 && down == 0).then_some(Tone::Good)),
        Field::new("Down", count(down)).tone((down > 0).then_some(Tone::Bad)),
    ];
    let label = match (pending, maint) {
        (0, 0) => None,
        (_, 0) => Some("Pending"),
        (0, _) => Some("Maint."),
        _ => Some("Other"),
    };
    if let Some(l) = label {
        out.push(Field::new(l, count(pending + maint)).tone(Some(Tone::Warn)));
    }
    if !ratios.is_empty() {
        let avg = ratios.iter().sum::<f64>() / ratios.len() as f64 * 100.0;
        out.push(Field::new("Up, 24 h", pct(avg)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_last_beat_counts() {
        let b = |s: u64| json!([{ "status": 1 }, { "status": s }]);
        let v = json!({
            "heartbeatList": { "1": b(1), "2": b(1), "3": b(0), "4": b(3), "5": [] },
            "uptimeList": { "1_24": 1.0, "2_24": 0.9, "3_24": 0.8, "1_720": 0.1 }
        });
        let f = fields(&v);
        let got: Vec<(&str, &str)> = f.iter().map(|f| (f.label.as_str(), f.value.as_str())).collect();
        assert_eq!(got, [("Up", "2"), ("Down", "1"), ("Other", "2"), ("Up, 24 h", "90%")]);
        assert_eq!((f[0].tone, f[1].tone), (None, Some(Tone::Bad)));
        let ok = fields(&json!({ "heartbeatList": { "1": b(1) } }));
        assert_eq!(ok.len(), 2);
        assert_eq!(ok[0].tone, Some(Tone::Good));
    }
}
