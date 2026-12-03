//! Secrets for widgets: written in the config, or `${NAME}` read from the
//! environment variable NAME, or from the file named in NAME_FILE (how
//! Docker and Compose hand out secrets). Read each time a widget is read,
//! so a rotated secret file is picked up without a restart.

use crate::lab::widget::Secret;

/// A secret file is a few lines at most.
const MAX_FILE: u64 = 64 * 1024;

pub fn resolve(s: &Secret) -> Result<String, String> {
    resolve_with(s, |k| std::env::var(k).ok())
}

pub fn resolve_with(s: &Secret, env: impl Fn(&str) -> Option<String>) -> Result<String, String> {
    let name = match s {
        Secret::Literal(v) => return Ok(v.clone()),
        Secret::Env(n) => n,
    };
    if let Some(v) = env(name).filter(|v| !v.trim().is_empty()) {
        return Ok(v.trim().to_string());
    }
    let file_var = format!("{name}_FILE");
    if let Some(path) = env(&file_var).filter(|p| !p.trim().is_empty()) {
        use std::io::Read;
        let mut text = String::new();
        std::fs::File::open(path.trim())
            .and_then(|f| f.take(MAX_FILE).read_to_string(&mut text))
            .map_err(|e| format!("Cannot read {} (named in {file_var}): {e}.", path.trim()))?;
        let v = text.trim();
        if v.is_empty() {
            return Err(format!("{} (named in {file_var}) is empty.", path.trim()));
        }
        return Ok(v.to_string());
    }
    Err(format!(
        "The environment variable {name} is not set (nor {file_var}). Set it where Yavka runs, then restart it."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_the_environment_or_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("key");
        std::fs::write(&f, "from-file\n").unwrap();
        let path = f.to_string_lossy().to_string();
        let env = |k: &str| match k {
            "A" => Some("from-env".to_string()),
            "B_FILE" => Some(path.clone()),
            "C_FILE" => Some("/nowhere/at/all".to_string()),
            _ => None,
        };
        assert_eq!(resolve_with(&Secret::Literal("x".into()), env).unwrap(), "x");
        assert_eq!(resolve_with(&Secret::Env("A".into()), env).unwrap(), "from-env");
        assert_eq!(resolve_with(&Secret::Env("B".into()), env).unwrap(), "from-file");
        assert!(resolve_with(&Secret::Env("C".into()), env).unwrap_err().contains("C_FILE"));
        assert!(resolve_with(&Secret::Env("D".into()), env).unwrap_err().contains("D is not set"));
    }
}
