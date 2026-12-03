//! Talking to an app's API: JSON only, a size limit, and failures in words.

use std::collections::HashMap;
use std::sync::Mutex;

use reqwest::{Method, RequestBuilder};
use serde_json::Value;

use super::secret;
use crate::lab::widget::{Kind, WidgetSpec};

/// No app's answer that a widget reads is bigger than this.
const MAX_BODY: usize = 2 * 1024 * 1024;

pub struct Ctx<'a> {
    pub client: &'a reqwest::Client,
    pub spec: &'a WidgetSpec,
    pub id: &'a str,
    pub(super) sessions: &'a Mutex<HashMap<String, String>>,
}

/// An answer: the status and the JSON (Null when there was none).
pub struct Reply {
    pub status: u16,
    pub body: Value,
}

impl Ctx<'_> {
    pub fn app(&self) -> &'static str {
        self.spec.kind.title()
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.spec.url)
    }

    pub fn key(&self) -> Result<String, String> {
        let s = self.spec.key.as_ref().ok_or_else(|| format!("The {} widget has no `key`.", self.app()))?;
        secret::resolve(s)
    }

    #[expect(dead_code, reason = "for Pi-hole and AdGuard Home")]
    pub fn password(&self) -> Result<Option<String>, String> {
        self.spec.password.as_ref().map(secret::resolve).transpose()
    }

    /// A login the app handed out earlier (Pi-hole's session id).
    #[expect(dead_code, reason = "for Pi-hole")]
    pub fn session(&self) -> Option<String> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).get(self.id).cloned()
    }

    #[expect(dead_code, reason = "for Pi-hole")]
    pub fn set_session(&self, sid: Option<String>) {
        let mut s = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        match sid {
            Some(v) => s.insert(self.id.to_string(), v),
            None => s.remove(self.id),
        };
    }

    pub fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.client.request(method, self.url(path)).header("accept", "application/json")
    }

    /// Sends and reads the answer, whatever its status. Fails only when no
    /// answer came, or it was not JSON.
    pub async fn call(&self, req: RequestBuilder, path: &str) -> Result<Reply, String> {
        let url = self.url(path);
        let mut res = req.send().await.map_err(|e| crate::checks::probe::http_words(&e, &url))?;
        let status = res.status().as_u16();
        let mut bytes = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(|e| crate::checks::probe::http_words(&e, &url))? {
            bytes.extend_from_slice(&chunk);
            if bytes.len() > MAX_BODY {
                return Err(format!("{} sent more than {} MB for {path}.", self.app(), MAX_BODY / (1024 * 1024)));
            }
        }
        let body = if bytes.iter().all(u8::is_ascii_whitespace) {
            Value::Null
        } else {
            match serde_json::from_slice(&bytes) {
                Ok(v) => v,
                // An error page is often HTML; say what the status says.
                Err(_) if !(200..300).contains(&status) => Value::Null,
                Err(_) => {
                    return Err(format!(
                        "{} answered {path}, but not with JSON. Is `url` the address of {} itself?",
                        self.app(),
                        self.app()
                    ));
                }
            }
        };
        Ok(Reply { status, body })
    }

    /// The JSON of a successful answer, or the failure in words.
    pub async fn json(&self, req: RequestBuilder, path: &str) -> Result<Value, String> {
        let r = self.call(req, path).await?;
        self.ok(r, path)
    }

    pub fn ok(&self, r: Reply, path: &str) -> Result<Value, String> {
        if (200..300).contains(&r.status) {
            return Ok(r.body);
        }
        Err(self.status_words(r.status, path))
    }

    pub fn status_words(&self, status: u16, path: &str) -> String {
        let app = self.app();
        let what = match self.spec.kind {
            Kind::Pihole | Kind::Adguard => "password",
            _ => "key",
        };
        match status {
            401 | 403 => format!("{app} refused the {what} (HTTP {status}). Check `{what}`."),
            404 => format!("{app} has no {path} (HTTP 404). Is `url` the address of {app}, and is it new enough?"),
            500..=599 => format!("{app} had an error answering {path} (HTTP {status})."),
            _ => format!("{app} answered HTTP {status} for {path}."),
        }
    }

    pub async fn get(&self, path: &str, headers: &[(&str, &str)]) -> Result<Value, String> {
        let mut req = self.request(Method::GET, path);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        self.json(req, path).await
    }

    /// Like `get`, but a 404 is None: for parts an older version lacks.
    pub async fn get_opt(&self, path: &str, headers: &[(&str, &str)]) -> Result<Option<Value>, String> {
        let mut req = self.request(Method::GET, path);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let r = self.call(req, path).await?;
        if r.status == 404 { Ok(None) } else { self.ok(r, path).map(Some) }
    }
}

/// A number from JSON, whether the app wrote it as a number or a string.
#[expect(dead_code, reason = "for the apps that send numbers as text")]
pub fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}
