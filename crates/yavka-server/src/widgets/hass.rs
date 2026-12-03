//! Home Assistant: up to four entities you pick (a temperature, a door,
//! a light), or the version when none are picked.

use serde_json::Value;

use super::{Ctx, Field, Tone};

pub async fn read(ctx: &Ctx<'_>) -> Result<Vec<Field>, String> {
    let key = ctx.key()?;
    let auth = format!("Bearer {key}");
    let h = [("Authorization", auth.as_str())];
    if ctx.spec.entities.is_empty() {
        let config = ctx.get("/api/config", &h).await?;
        return Ok(version_fields(&config));
    }
    let mut out = vec![];
    for id in &ctx.spec.entities {
        let path = format!("/api/states/{id}");
        match ctx.get_opt(&path, &h).await? {
            Some(state) => out.push(entity_field(id, &state)),
            None => out.push(Field::new(short(id), "Not found").tone(Some(Tone::Warn))),
        }
    }
    Ok(out)
}

fn version_fields(config: &Value) -> Vec<Field> {
    let mut out = vec![Field::new("Version", config["version"].as_str().unwrap_or("?").to_string())];
    if let Some(name) = config["location_name"].as_str().filter(|n| !n.is_empty()) {
        out.push(Field::new("Home", name.to_string()));
    }
    out
}

/// "sensor.outside_temperature" -> "outside temperature", when there is no friendly name.
fn short(id: &str) -> String {
    id.split_once('.').map_or(id, |(_, n)| n).replace('_', " ")
}

pub fn entity_field(id: &str, v: &Value) -> Field {
    let attrs = &v["attributes"];
    let label: String = attrs["friendly_name"].as_str().map(str::to_string).unwrap_or_else(|| short(id));
    let label: String = label.chars().take(24).collect();
    let state = v["state"].as_str().unwrap_or("");
    match state {
        "unavailable" | "unknown" | "" => return Field::new(label, "Unavailable").tone(Some(Tone::Warn)),
        _ => {}
    }
    let value = match state.parse::<f64>() {
        // 21.456 -> 21.5; whole numbers stay whole.
        Ok(n) if state.contains('.') => {
            let s = format!("{n:.1}");
            s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
        }
        Ok(_) => state.to_string(),
        Err(_) => {
            let mut c = state.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default().replace('_', " ")
        }
    };
    let unit = attrs["unit_of_measurement"].as_str().filter(|u| !u.is_empty());
    let value = match unit {
        Some("%") => format!("{value}%"),
        Some(u) => format!("{value} {u}"),
        None => value,
    };
    Field::new(label, value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn entities_in_words() {
        let f = |id: &str, v: Value| {
            let x = entity_field(id, &v);
            (x.label, x.value, x.tone)
        };
        let s = |a: &str, b: &str| (a.to_string(), b.to_string(), None);
        assert_eq!(
            f(
                "sensor.outside",
                json!({ "state": "6.44", "attributes": { "unit_of_measurement": "°C", "friendly_name": "Outside" } })
            ),
            s("Outside", "6.4 °C")
        );
        assert_eq!(
            f("sensor.hum", json!({ "state": "41", "attributes": { "unit_of_measurement": "%" } })),
            s("hum", "41%")
        );
        assert_eq!(f("binary_sensor.front_door", json!({ "state": "off", "attributes": {} })), s("front door", "Off"));
        assert_eq!(
            f("vacuum.robot", json!({ "state": "returning_home", "attributes": {} })),
            s("robot", "Returning home")
        );
        let gone =
            entity_field("sensor.x", &json!({ "state": "unavailable", "attributes": { "friendly_name": "Garage" } }));
        assert_eq!((gone.value.as_str(), gone.tone), ("Unavailable", Some(Tone::Warn)));
        let v = version_fields(&json!({ "version": "2026.11.3", "location_name": "Home" }));
        assert_eq!(v.iter().map(|f| f.value.as_str()).collect::<Vec<_>>(), ["2026.11.3", "Home"]);
    }
}
