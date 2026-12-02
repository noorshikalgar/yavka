//! Password hashing with Argon2id, and the rules for new passwords.

use std::sync::OnceLock;

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use rand_core::OsRng;

pub const MIN_LEN: usize = 10;
pub const MAX_LEN: usize = 256;

/// Hashes a password. Slow on purpose (~50 ms): call it from `spawn_blocking`.
pub fn hash(password: &str) -> anyhow::Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| anyhow::anyhow!("{e}"))
}

pub fn verify(password: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
}

/// Checks a password against a throwaway hash, so a sign-in for an unknown
/// user takes as long as one for a real user and does not give away which
/// usernames exist.
pub fn verify_dummy(password: &str) {
    static DUMMY: OnceLock<String> = OnceLock::new();
    let h = DUMMY.get_or_init(|| hash("not-a-real-password-for-timing").unwrap_or_default());
    let _ = verify(password, h);
}

/// `Err(message)` when the password is not good enough.
pub fn check_new(password: &str, username: &str) -> Result<(), String> {
    let len = password.chars().count();
    if len < MIN_LEN {
        return Err(format!("Use at least {MIN_LEN} characters for the password."));
    }
    if len > MAX_LEN {
        return Err(format!("Use at most {MAX_LEN} characters for the password."));
    }
    let lower = password.to_lowercase();
    if lower.contains(&username.to_lowercase()) && !username.is_empty() {
        return Err("The password must not contain the username.".into());
    }
    let first = lower.chars().next();
    if lower.chars().all(|c| Some(c) == first) {
        return Err("The password must not be one character repeated.".into());
    }
    const COMMON: &[&str] =
        &["password", "1234567890", "0123456789", "qwertyuiop", "letmein123", "admin12345", "yavka", "homelab"];
    if COMMON.iter().any(|c| lower.starts_with(c)) {
        return Err("That password is too easy to guess.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_and_verify() {
        let h = hash("correct horse battery").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify("correct horse battery", &h));
        assert!(!verify("correct horse batterY", &h));
        assert!(!verify("anything", "not a hash"));
    }

    #[test]
    fn rules_for_new_passwords() {
        assert!(check_new("short", "asha").is_err());
        assert!(check_new(&"x".repeat(257), "asha").is_err());
        assert!(check_new("aaaaaaaaaaaa", "asha").is_err());
        assert!(check_new("my-asha-password", "asha").is_err());
        assert!(check_new("Password-for-me", "asha").is_err());
        assert!(check_new("Yavkayavka!", "asha").is_err());
        assert!(check_new("blue tram at dusk", "asha").is_ok());
    }
}
