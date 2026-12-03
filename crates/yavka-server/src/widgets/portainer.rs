//! Portainer: containers and stacks across its environments, from the
//! snapshots Portainer keeps (so Yavka does not ask every Docker host).

use serde_json::Value;

use super::{Ctx, Field, Tone, count};

pub async fn read(ctx: &Ctx<'_>) -> Result<Vec<Field>, String> {
    let key = ctx.key()?;
    let envs = ctx.get("/api/endpoints", &[("X-API-Key", key.as_str())]).await?;
    if !envs.is_array() {
        return Err("Portainer's /api/endpoints did not answer with a list. Is `url` the Portainer address?".into());
    }
    Ok(fields(&envs))
}

pub fn fields(envs: &Value) -> Vec<Field> {
    let list = envs.as_array().map(Vec::as_slice).unwrap_or_default();
    let sum = |k: &str| -> u64 { list.iter().filter_map(|e| e["Snapshots"][0][k].as_u64()).sum() };
    let down = list.iter().filter(|e| e["Status"].as_u64() == Some(2)).count();
    let unhealthy = sum("UnhealthyContainerCount");
    let mut out = vec![
        Field::new("Running", count(sum("RunningContainerCount"))),
        Field::new("Stopped", count(sum("StoppedContainerCount"))),
    ];
    if down > 0 {
        out.push(Field::new("Env. down", format!("{down} of {}", list.len())).tone(Some(Tone::Bad)));
    } else if unhealthy > 0 {
        out.push(Field::new("Unhealthy", count(unhealthy)).tone(Some(Tone::Bad)));
    }
    out.push(Field::new("Stacks", count(sum("StackCount"))));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn env(status: u64, run: u64, stop: u64, bad: u64, stacks: u64) -> Value {
        json!({ "Status": status, "Snapshots": [{ "RunningContainerCount": run, "StoppedContainerCount": stop, "UnhealthyContainerCount": bad, "StackCount": stacks }] })
    }

    #[test]
    fn sums_the_environments() {
        let vals = |f: Vec<Field>| f.into_iter().map(|f| (f.label, f.value)).collect::<Vec<_>>();
        let s = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            vals(fields(&json!([env(1, 18, 2, 0, 6), env(1, 5, 0, 0, 2)]))),
            [s("Running", "23"), s("Stopped", "2"), s("Stacks", "8")]
        );
        assert_eq!(vals(fields(&json!([env(1, 18, 2, 1, 6)])))[2], s("Unhealthy", "1"));
        assert_eq!(vals(fields(&json!([env(1, 1, 0, 1, 0), env(2, 0, 0, 0, 0)])))[2], s("Env. down", "1 of 2"));
        assert_eq!(fields(&json!([{ "Status": 1, "Snapshots": [] }])).len(), 3, "no snapshot yet");
    }
}
