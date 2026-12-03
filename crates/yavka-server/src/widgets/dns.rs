//! DNS blockers: Pi-hole (v6, or the v5 API) and AdGuard Home.

use reqwest::Method;
use serde_json::{Value, json};

use super::{Ctx, Field, Tone, count, pct};

// ---------- Pi-hole ----------

enum Fail {
    /// The address answers, but not with the v6 API: try v5.
    NotV6,
    Words(String),
}

impl From<String> for Fail {
    fn from(s: String) -> Self {
        Fail::Words(s)
    }
}

pub async fn pihole(ctx: &Ctx<'_>) -> Result<Vec<Field>, String> {
    let pw = ctx.password()?;
    match pihole6(ctx, pw.as_deref()).await {
        Ok(f) => Ok(f),
        Err(Fail::Words(e)) => Err(e),
        Err(Fail::NotV6) => pihole5(ctx, pw.as_deref()).await,
    }
}

/// Pi-hole v6 hands out a session id for a password; it is kept and used
/// until it runs out, so Yavka holds one session, not one per read.
async fn pihole6(ctx: &Ctx<'_>, pw: Option<&str>) -> Result<Vec<Field>, Fail> {
    for attempt in 0..2 {
        let sid = match ctx.session() {
            Some(s) => s,
            None => login(ctx, pw).await?,
        };
        let with = |path: &str| {
            let r = ctx.request(Method::GET, path);
            if sid.is_empty() { r } else { r.header("X-FTL-SID", &sid) }
        };
        let path = "/api/stats/summary";
        let r = ctx.call(with(path), path).await?;
        if r.status == 401 && attempt == 0 {
            // The session ran out: log in again, once.
            ctx.set_session(None);
            continue;
        }
        if r.status == 404 && attempt == 0 && sid.is_empty() {
            return Err(Fail::NotV6);
        }
        let summary = ctx.ok(r, path)?;
        let path = "/api/dns/blocking";
        let blocking = ctx.call(with(path), path).await.ok().filter(|r| r.status == 200).map(|r| r.body);
        return Ok(pihole6_fields(&summary, blocking.as_ref()));
    }
    Err(Fail::Words("Pi-hole keeps refusing the session it just gave out.".into()))
}

/// Logs in; returns the session id, or "" when Pi-hole has no password.
async fn login(ctx: &Ctx<'_>, pw: Option<&str>) -> Result<String, Fail> {
    let path = "/api/auth";
    let req = ctx
        .request(Method::POST, path)
        .header("content-type", "application/json")
        .body(json!({ "password": pw.unwrap_or("") }).to_string());
    let r = ctx.call(req, path).await?;
    match r.status {
        200 => {
            let sid = r.body["session"]["sid"].as_str().unwrap_or("").to_string();
            ctx.set_session(Some(sid.clone()));
            Ok(sid)
        }
        // lighttpd's 404 page, or a v5 Pi-hole: no v6 API here.
        404 | 405 => Err(Fail::NotV6),
        401 if pw.is_none() => Err(Fail::Words("Pi-hole has a password. Give it as `password` (an app password works too).".into())),
        401 => Err(Fail::Words("Pi-hole refused the password (HTTP 401). Check `password`.".into())),
        429 => Err(Fail::Words(
            "Pi-hole has no free API sessions (HTTP 429). Raise webserver.api.max_sessions, or wait for old ones to end.".into(),
        )),
        s => Err(Fail::Words(ctx.status_words(s, path))),
    }
}

pub fn pihole6_fields(summary: &Value, blocking: Option<&Value>) -> Vec<Field> {
    let q = &summary["queries"];
    let mut out = vec![
        Field::new("Queries", count(q["total"].as_u64().unwrap_or(0))),
        Field::new("Blocked", count(q["blocked"].as_u64().unwrap_or(0))),
        Field::new("Blocked %", pct(q["percent_blocked"].as_f64().unwrap_or(0.0))),
    ];
    match blocking.and_then(|b| b["blocking"].as_str()) {
        Some(b) if b != "enabled" => out.push(Field::new("Blocking", "Off").tone(Some(Tone::Bad))),
        _ => out.push(Field::new("Clients", count(summary["clients"]["active"].as_u64().unwrap_or(0)))),
    }
    out
}

async fn pihole5(ctx: &Ctx<'_>, token: Option<&str>) -> Result<Vec<Field>, String> {
    let path = "/admin/api.php";
    // The token goes in the query: that is how the v5 API takes it. It never
    // appears in a message, which names only the path.
    let query = {
        let mut q = url::form_urlencoded::Serializer::new(String::from("summaryRaw"));
        if let Some(t) = token {
            q.append_pair("auth", t);
        }
        q.finish()
    };
    let url = format!("{}{path}?{query}", ctx.spec.url);
    let v = ctx.json(ctx.client.get(url).header("accept", "application/json"), path).await?;
    if !v.is_object() {
        return Err(if token.is_some() {
            "Pi-hole refused the API token. For Pi-hole 5, `password` is the API token from Settings, API.".into()
        } else {
            "Pi-hole 5 needs its API token as `password` (Settings, API).".into()
        });
    }
    Ok(pihole5_fields(&v))
}

pub fn pihole5_fields(v: &Value) -> Vec<Field> {
    let mut out = vec![
        Field::new("Queries", count(v["dns_queries_today"].as_u64().unwrap_or(0))),
        Field::new("Blocked", count(v["ads_blocked_today"].as_u64().unwrap_or(0))),
        Field::new("Blocked %", pct(v["ads_percentage_today"].as_f64().unwrap_or(0.0))),
    ];
    if v["status"].as_str().is_some_and(|s| s != "enabled") {
        out.push(Field::new("Blocking", "Off").tone(Some(Tone::Bad)));
    }
    out
}

// ---------- AdGuard Home ----------

pub async fn adguard(ctx: &Ctx<'_>) -> Result<Vec<Field>, String> {
    let user = ctx.username()?;
    let pw = ctx.password()?;
    let get = |path: &str| {
        let r = ctx.request(Method::GET, path);
        match (&user, &pw) {
            (Some(u), Some(p)) => r.basic_auth(u, Some(p)),
            _ => r,
        }
    };
    let stats = ctx.json(get("/control/stats"), "/control/stats").await?;
    let status = ctx.json(get("/control/status"), "/control/status").await?;
    Ok(adguard_fields(&stats, &status))
}

pub fn adguard_fields(stats: &Value, status: &Value) -> Vec<Field> {
    let total = stats["num_dns_queries"].as_u64().unwrap_or(0);
    let blocked = stats["num_blocked_filtering"].as_u64().unwrap_or(0);
    let share = if total > 0 { blocked as f64 * 100.0 / total as f64 } else { 0.0 };
    let mut out = vec![
        Field::new("Queries", count(total)),
        Field::new("Blocked", count(blocked)),
        Field::new("Blocked %", pct(share)),
    ];
    if status["protection_enabled"] == false {
        out.push(Field::new("Protection", "Off").tone(Some(Tone::Bad)));
    } else if let Some(s) = stats["avg_processing_time"].as_f64() {
        out.push(Field::new("Answer", format!("{:.0} ms", s * 1000.0)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vals(f: &[Field]) -> Vec<(&str, &str)> {
        f.iter().map(|f| (f.label.as_str(), f.value.as_str())).collect()
    }

    #[test]
    fn pihole_numbers() {
        let s = json!({ "queries": { "total": 48210, "blocked": 6120, "percent_blocked": 12.694 }, "clients": { "active": 14 } });
        assert_eq!(
            vals(&pihole6_fields(&s, Some(&json!({ "blocking": "enabled" })))),
            [("Queries", "48.2k"), ("Blocked", "6,120"), ("Blocked %", "12.7%"), ("Clients", "14")]
        );
        let off = pihole6_fields(&s, Some(&json!({ "blocking": "disabled" })));
        assert_eq!((off[3].value.as_str(), off[3].tone), ("Off", Some(Tone::Bad)));
        let v5 = json!({ "dns_queries_today": 30120, "ads_blocked_today": 4012, "ads_percentage_today": 13.32, "status": "disabled" });
        assert_eq!(vals(&pihole5_fields(&v5))[3], ("Blocking", "Off"));
    }

    #[test]
    fn adguard_numbers() {
        let f = adguard_fields(
            &json!({ "num_dns_queries": 1000, "num_blocked_filtering": 125, "avg_processing_time": 0.0042 }),
            &json!({ "protection_enabled": true }),
        );
        assert_eq!(vals(&f), [("Queries", "1,000"), ("Blocked", "125"), ("Blocked %", "12.5%"), ("Answer", "4 ms")]);
        let off = adguard_fields(&json!({}), &json!({ "protection_enabled": false }));
        assert_eq!(vals(&off), [("Queries", "0"), ("Blocked", "0"), ("Blocked %", "0%"), ("Protection", "Off")]);
    }
}
