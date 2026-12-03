//! Sonarr and Radarr (API v3): the download queue, what is missing, and
//! the app's own health warnings.

use serde_json::Value;

use super::{Ctx, Field, Tone, count};

pub async fn read(ctx: &Ctx<'_>) -> Result<Vec<Field>, String> {
    let key = ctx.key()?;
    let h = [("X-Api-Key", key.as_str())];
    let queue = ctx.get("/api/v3/queue/status", &h).await?;
    // Radarr before v5 has no wanted/missing.
    let missing = ctx.get_opt("/api/v3/wanted/missing?page=1&pageSize=1&monitored=true", &h).await?;
    let health = ctx.get("/api/v3/health", &h).await?;
    Ok(fields(&queue, missing.as_ref(), &health))
}

pub fn fields(queue: &Value, missing: Option<&Value>, health: &Value) -> Vec<Field> {
    let queued = queue["totalCount"].as_u64().or_else(|| queue["count"].as_u64()).unwrap_or(0);
    let tone = if queue["errors"] == true {
        Some(Tone::Bad)
    } else if queue["warnings"] == true {
        Some(Tone::Warn)
    } else {
        None
    };
    let mut out = vec![Field::new("Queued", count(queued)).tone(tone)];
    if let Some(m) = missing.and_then(|m| m["totalRecords"].as_u64()) {
        out.push(Field::new("Missing", count(m)));
    }
    let issues = health.as_array().map(Vec::as_slice).unwrap_or_default();
    let errors = issues.iter().filter(|i| i["type"] == "error").count();
    let warnings = issues.iter().filter(|i| i["type"] == "warning").count();
    // Short values: a tile has room for about six characters a number.
    out.push(match (errors, warnings) {
        (0, 0) => Field::new("Health", "OK").tone(Some(Tone::Good)),
        (0, w) => Field::new("Warnings", w.to_string()).tone(Some(Tone::Warn)),
        (e, _) => Field::new("Errors", e.to_string()).tone(Some(Tone::Bad)),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn queue_missing_and_health() {
        let f = fields(
            &json!({ "totalCount": 3, "count": 3, "errors": false, "warnings": true }),
            Some(&json!({ "page": 1, "pageSize": 1, "totalRecords": 12450, "records": [] })),
            &json!([{ "type": "warning", "message": "Indexer down" }, { "type": "notice" }]),
        );
        assert_eq!(
            f.iter().map(|f| (f.label.as_str(), f.value.as_str(), f.tone)).collect::<Vec<_>>(),
            [("Queued", "3", Some(Tone::Warn)), ("Missing", "12.4k", None), ("Warnings", "1", Some(Tone::Warn))]
        );
        let f = fields(&json!({ "totalCount": 0 }), None, &json!([{ "type": "error" }]));
        assert_eq!(f.len(), 2, "no Missing on an old Radarr");
        assert_eq!((f[1].label.as_str(), f[1].value.as_str(), f[1].tone), ("Errors", "1", Some(Tone::Bad)));
        assert_eq!(fields(&json!({}), None, &json!([]))[1].value, "OK");
    }
}
