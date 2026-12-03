//! Yavka's log: one line per event, easy to read in `docker logs` and easy to
//! search.
//!
//! ```text
//! 2026-12-03T08:31:54.123Z  INFO server  Yavka 0.1.2 starting  commit=1a2b3c4d5e6f built=2026-12-03 arch=aarch64
//! 2026-12-03T08:32:10.004Z  WARN checks  Nextcloud is down  service=apps/nextcloud detail="no answer within 5 s"
//! 2026-12-03T08:33:41.870Z  WARN audit   sign-in failed  user="asha" ip=192.168.1.40
//! ```
//!
//! Each line has the time (UTC), the level, a short tag for the part of
//! Yavka it comes from, the message, and then `key=value` fields.
//! `YAVKA_LOG_FORMAT=json` writes the same as one JSON object per line, for
//! Loki, Dozzle and the like.
//!
//! How much: `YAVKA_LOG` (error, warn, info, debug or trace; default info).
//! `RUST_LOG`, when set, wins, for finer control such as
//! `yavka=info,yavka::checks=debug`.
//!
//! Never log a secret: no passwords, keys, tokens, cookies or setup codes
//! (the generated setup code is the one exception, by design).

use std::fmt::Write as _;
use std::io::{IsTerminal, Write as _};

use serde_json::Value;
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Text,
    Json,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Text => "text",
            Format::Json => "json",
        }
    }
}

/// What the log was set up with, for the startup lines.
pub struct Setup {
    pub format: Format,
    pub filter: String,
    /// A setting that was not understood, to report once logging works.
    pub problem: Option<String>,
}

/// The filter for a `YAVKA_LOG` level. Libraries stay at warn: their info
/// lines are noise for someone running Yavka.
fn filter_for(level: &str) -> Option<String> {
    let l = level.trim().to_ascii_lowercase();
    matches!(l.as_str(), "error" | "warn" | "info" | "debug" | "trace").then(|| format!("yavka={l},warn"))
}

/// Decides the format and filter from the environment (through `get`).
pub fn choose(get: impl Fn(&str) -> Option<String>) -> Setup {
    let mut problem = None;
    let format = match get("YAVKA_LOG_FORMAT").map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "text") => Format::Text,
        Some("json") => Format::Json,
        Some(other) => {
            problem = Some(format!("YAVKA_LOG_FORMAT is {other:?}; it can be text or json. Using text."));
            Format::Text
        }
    };
    let filter = match (get("RUST_LOG").filter(|v| !v.trim().is_empty()), get("YAVKA_LOG")) {
        (Some(rust_log), _) => rust_log,
        (None, Some(level)) if !level.trim().is_empty() => filter_for(&level).unwrap_or_else(|| {
            problem.get_or_insert(format!(
                "YAVKA_LOG is {level:?}; it can be error, warn, info, debug or trace. Using info."
            ));
            filter_for("info").unwrap_or_default()
        }),
        _ => filter_for("info").unwrap_or_default(),
    };
    Setup { format, filter, problem }
}

/// Sets up the log for the server. Call once, first thing.
pub fn init() -> Setup {
    let mut setup = choose(|k| std::env::var(k).ok());
    let filter = EnvFilter::try_new(&setup.filter).unwrap_or_else(|e| {
        setup.problem =
            Some(format!("RUST_LOG {:?} is not a filter Yavka understands ({e}). Using info.", setup.filter));
        setup.filter = filter_for("info").unwrap_or_default();
        EnvFilter::new(&setup.filter)
    });
    let colour = setup.format == Format::Text && std::io::stdout().is_terminal();
    tracing_subscriber::registry().with(filter).with(Lines { format: setup.format, colour }).init();
    if let Some(p) = &setup.problem {
        tracing::warn!("{p}");
    }
    setup
}

/// The short tag for where an event comes from: `yavka::checks::run` is
/// `checks`. An event may also name its tag outright (`target: "audit"`).
pub fn tag(target: &str) -> &str {
    let Some(rest) = target.strip_prefix("yavka") else {
        // Libraries: tower_http is the web server, the rest go by their crate.
        if target.starts_with("tower_http") || target.starts_with("hyper") || target.starts_with("axum") {
            return "http";
        }
        return target.split("::").next().unwrap_or(target);
    };
    let module = rest.strip_prefix("::").map(|r| r.split("::").next().unwrap_or(r)).unwrap_or("");
    match module {
        "" | "main" | "state" | "settings" => "server",
        "lab" => "config",
        "app" | "guard" | "error" => "http",
        "limiter" => "auth",
        other => other,
    }
}

/// Collects an event's message and fields.
#[derive(Default)]
struct Fields {
    message: String,
    rest: Vec<(&'static str, Value)>,
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_string();
        } else {
            self.rest.push((field.name(), Value::String(value.to_string())));
        }
    }
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let text = format!("{value:?}");
        if field.name() == "message" {
            self.message = text;
        } else {
            // Debug of a string has quotes; keep the plain text.
            let text = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).map(str::to_string).unwrap_or(text);
            self.rest.push((field.name(), Value::String(text)));
        }
    }
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.rest.push((field.name(), value.into()));
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.rest.push((field.name(), value.into()));
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.rest.push((field.name(), value.into()));
    }
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.rest.push((field.name(), value.into()));
    }
}

struct Lines {
    format: Format,
    colour: bool,
}

impl<S: Subscriber> Layer<S> for Lines {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        let mut fields = Fields::default();
        event.record(&mut fields);
        let line = match self.format {
            Format::Text => text_line(&timestamp(), *meta.level(), tag(meta.target()), &fields, self.colour),
            Format::Json => json_line(&timestamp(), *meta.level(), tag(meta.target()), &fields),
        };
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(line.as_bytes());
        let _ = out.flush();
    }
}

/// `2026-12-03T08:31:54.123Z`, always UTC so lines from anywhere compare.
fn timestamp() -> String {
    let t = time::OffsetDateTime::now_utc();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
        t.millisecond()
    )
}

fn level_word(level: Level) -> &'static str {
    match level {
        Level::ERROR => "ERROR",
        Level::WARN => "WARN",
        Level::INFO => "INFO",
        Level::DEBUG => "DEBUG",
        Level::TRACE => "TRACE",
    }
}

/// A field's value for a text line: bare when it is one plain word, quoted
/// otherwise, so lines split cleanly on spaces.
fn text_value(v: &Value) -> String {
    match v {
        Value::String(s) => {
            let plain = !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:@,+[]%*".contains(c));
            if plain { s.clone() } else { format!("{:?}", s) }
        }
        other => other.to_string(),
    }
}

fn text_line(ts: &str, level: Level, tag: &str, f: &Fields, colour: bool) -> String {
    let mut line = String::with_capacity(120);
    let word = level_word(level);
    if colour {
        let c = match level {
            Level::ERROR => "31",
            Level::WARN => "33",
            Level::INFO => "32",
            _ => "2",
        };
        let _ = write!(line, "\x1b[2m{ts}\x1b[0m \x1b[{c}m{word:>5}\x1b[0m \x1b[36m{tag:<7}\x1b[0m {}", f.message);
    } else {
        let _ = write!(line, "{ts} {word:>5} {tag:<7} {}", f.message);
    }
    for (i, (k, v)) in f.rest.iter().enumerate() {
        line.push_str(if i == 0 { "  " } else { " " });
        let _ = write!(line, "{k}={}", text_value(v));
    }
    line.push('\n');
    line
}

/// One JSON object, keys in a fixed order: ts, level, tag, msg, then the
/// fields as they were logged. Written by hand because a JSON map would sort
/// the keys and scatter those four through the line.
fn json_line(ts: &str, level: Level, tag: &str, f: &Fields) -> String {
    let q = |s: &str| Value::from(s).to_string();
    let mut s = format!(
        "{{\"ts\":{},\"level\":{},\"tag\":{},\"msg\":{}",
        q(ts),
        q(&level_word(level).to_ascii_lowercase()),
        q(tag),
        q(&f.message)
    );
    for (k, v) in &f.rest {
        // A field never overwrites the four above.
        let key = if matches!(*k, "ts" | "level" | "tag" | "msg") { format!("field_{k}") } else { (*k).to_string() };
        s.push_str(&format!(",{}:{v}", q(&key)));
    }
    s.push_str("}\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn tags_come_from_the_module() {
        assert_eq!(tag("yavka"), "server");
        assert_eq!(tag("yavka::checks"), "checks");
        assert_eq!(tag("yavka::checks::engine"), "checks");
        assert_eq!(tag("yavka::lab::store"), "config");
        assert_eq!(tag("yavka::guard"), "http");
        assert_eq!(tag("yavka::limiter"), "auth");
        assert_eq!(tag("audit"), "audit");
        assert_eq!(tag("tower_http::trace::on_response"), "http");
        assert_eq!(tag("sqlx::query"), "sqlx");
    }

    #[test]
    fn level_and_format_from_the_environment() {
        let s = choose(env(&[]));
        assert_eq!((s.format, s.filter.as_str(), s.problem.is_none()), (Format::Text, "yavka=info,warn", true));
        let s = choose(env(&[("YAVKA_LOG", "Debug"), ("YAVKA_LOG_FORMAT", "JSON")]));
        assert_eq!((s.format, s.filter.as_str()), (Format::Json, "yavka=debug,warn"));
        let s = choose(env(&[("YAVKA_LOG", "debug"), ("RUST_LOG", "yavka::checks=trace")]));
        assert_eq!(s.filter, "yavka::checks=trace", "RUST_LOG wins");
        let s = choose(env(&[("YAVKA_LOG", "loud"), ("YAVKA_LOG_FORMAT", "xml")]));
        assert_eq!((s.format, s.filter.as_str()), (Format::Text, "yavka=info,warn"));
        assert!(s.problem.unwrap().contains("YAVKA_LOG_FORMAT"), "the first problem is kept");
    }

    fn fields(msg: &str, rest: &[(&'static str, Value)]) -> Fields {
        Fields { message: msg.into(), rest: rest.to_vec() }
    }

    #[test]
    fn a_text_line() {
        let f = fields(
            "Nextcloud is down",
            &[("service", "apps/nextcloud".into()), ("detail", "no answer within 5 s".into()), ("ms", 5000.into())],
        );
        assert_eq!(
            text_line("2026-12-03T08:32:10.004Z", Level::WARN, "checks", &f, false),
            "2026-12-03T08:32:10.004Z  WARN checks  Nextcloud is down  service=apps/nextcloud detail=\"no answer within 5 s\" ms=5000\n"
        );
        let plain = text_line("T", Level::INFO, "server", &fields("ready", &[]), false);
        assert_eq!(plain, "T  INFO server  ready\n");
    }

    #[test]
    fn a_json_line() {
        let f = fields("signed in", &[("user", "asha".into()), ("msg", "x".into())]);
        let v: Value = serde_json::from_str(&json_line("T", Level::INFO, "audit", &f)).unwrap();
        assert_eq!(v["level"], "info");
        assert_eq!(v["tag"], "audit");
        assert_eq!(v["msg"], "signed in");
        assert_eq!(v["user"], "asha");
        assert_eq!(v["field_msg"], "x", "a field cannot replace the message");
        let line = json_line("T", Level::WARN, "checks", &fields("a \"b\"", &[("ms", 5.into())]));
        assert_eq!(line, "{\"ts\":\"T\",\"level\":\"warn\",\"tag\":\"checks\",\"msg\":\"a \\\"b\\\"\",\"ms\":5}\n");
    }

    #[test]
    fn timestamps_are_utc_with_milliseconds() {
        let t = timestamp();
        assert_eq!(t.len(), 24, "{t}");
        assert!(t.ends_with('Z') && t.as_bytes()[10] == b'T', "{t}");
    }
}
