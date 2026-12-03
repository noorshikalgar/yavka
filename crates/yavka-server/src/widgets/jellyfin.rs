//! Jellyfin: who is watching now, and the size of the library.

use serde_json::Value;

use super::{Ctx, Field, Tone, count};

pub async fn read(ctx: &Ctx<'_>) -> Result<Vec<Field>, String> {
    let key = ctx.key()?;
    let auth = format!("MediaBrowser Token=\"{key}\"");
    let h = [("Authorization", auth.as_str()), ("X-Emby-Token", key.as_str())];
    let sessions = ctx.get("/Sessions?activeWithinSeconds=900", &h).await?;
    let counts = ctx.get("/Items/Counts", &h).await?;
    Ok(fields(&sessions, &counts))
}

pub fn fields(sessions: &Value, counts: &Value) -> Vec<Field> {
    let playing =
        sessions.as_array().map(|s| s.iter().filter(|x| x["NowPlayingItem"].is_object()).count()).unwrap_or(0);
    let mut out = vec![Field::new("Playing", playing.to_string()).tone((playing > 0).then_some(Tone::Good))];
    for (key, label) in
        [("MovieCount", "Movies"), ("SeriesCount", "Series"), ("EpisodeCount", "Episodes"), ("SongCount", "Songs")]
    {
        match counts[key].as_u64() {
            Some(n) if n > 0 => out.push(Field::new(label, count(n))),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn playing_and_the_library() {
        let f = fields(
            &json!([{ "NowPlayingItem": { "Name": "Stalker" } }, { "UserName": "ravi" }, { "NowPlayingItem": null }]),
            &json!({ "MovieCount": 1204, "SeriesCount": 87, "EpisodeCount": 4310, "SongCount": 0 }),
        );
        let got: Vec<(&str, &str)> = f.iter().map(|f| (f.label.as_str(), f.value.as_str())).collect();
        assert_eq!(got, [("Playing", "1"), ("Movies", "1,204"), ("Series", "87"), ("Episodes", "4,310")]);
        assert_eq!(f[0].tone, Some(Tone::Good));
        let music = fields(&json!([]), &json!({ "MovieCount": 0, "SongCount": 12000 }));
        assert_eq!(music.iter().map(|f| f.value.as_str()).collect::<Vec<_>>(), ["0", "12k"]);
        assert_eq!(music[0].tone, None);
    }
}
