//! Brute-force protection for sign-in and setup. Kept in memory: a restart
//! forgets it, which is fine for a homelab and keeps Yavka simple.
//!
//! Each key (an IP address or a username) gets a few free failures in a
//! window. After that it is locked out, and every further failure doubles
//! the lockout, up to a maximum.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy)]
pub struct Policy {
    /// Failures allowed in a window before the first lockout.
    pub free: u32,
    pub window: Duration,
    pub first_lock: Duration,
    pub max_lock: Duration,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            free: 5,
            window: Duration::from_secs(15 * 60),
            first_lock: Duration::from_secs(30),
            max_lock: Duration::from_secs(15 * 60),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    failures: u32,
    window_start: Instant,
    locked_until: Option<Instant>,
}

#[derive(Debug, Default)]
pub struct Limiter {
    policy: Policy,
    entries: Mutex<HashMap<String, Entry>>,
}

/// Above this many keys, old entries are dropped so memory stays bounded.
const MAX_KEYS: usize = 10_000;

impl Limiter {
    pub fn new(policy: Policy) -> Self {
        Self { policy, entries: Mutex::new(HashMap::new()) }
    }

    /// `Err(wait)` when the key is locked out.
    pub fn check(&self, key: &str) -> Result<(), Duration> {
        let now = Instant::now();
        let map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        match map.get(key).and_then(|e| e.locked_until) {
            Some(until) if until > now => Err(until - now),
            _ => Ok(()),
        }
    }

    /// Checks several keys at once and returns the longest wait.
    pub fn check_all(&self, keys: &[&str]) -> Result<(), Duration> {
        let wait = keys.iter().filter_map(|k| self.check(k).err()).max();
        wait.map_or(Ok(()), Err)
    }

    pub fn fail(&self, key: &str) {
        let now = Instant::now();
        let p = self.policy;
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() >= MAX_KEYS {
            map.retain(|_, e| now.duration_since(e.window_start) < p.window || e.locked_until.is_some_and(|u| u > now));
        }
        let e = map.entry(key.to_string()).or_insert(Entry { failures: 0, window_start: now, locked_until: None });
        let locked = e.locked_until.is_some_and(|u| u > now);
        if !locked && now.duration_since(e.window_start) >= p.window {
            *e = Entry { failures: 0, window_start: now, locked_until: None };
        }
        e.failures += 1;
        if e.failures > p.free {
            let doublings = (e.failures - p.free - 1).min(16);
            let lock = p.first_lock.saturating_mul(1 << doublings).min(p.max_lock);
            e.locked_until = Some(now + lock);
            // The key says what was locked: login-ip:192.168.1.40, login-user:asha.
            tracing::warn!(
                key,
                failures = e.failures,
                wait_s = lock.as_secs(),
                "too many failures: locked out for a while"
            );
        }
    }

    pub fn succeed(&self, key: &str) {
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quick() -> Limiter {
        Limiter::new(Policy {
            free: 3,
            window: Duration::from_secs(60),
            first_lock: Duration::from_secs(10),
            max_lock: Duration::from_secs(40),
        })
    }

    #[test]
    fn free_failures_then_lockout() {
        let l = quick();
        for _ in 0..3 {
            assert!(l.check("ip:1").is_ok());
            l.fail("ip:1");
        }
        assert!(l.check("ip:1").is_ok(), "three failures are free");
        l.fail("ip:1");
        let wait = l.check("ip:1").unwrap_err();
        assert!(wait > Duration::from_secs(8) && wait <= Duration::from_secs(10), "{wait:?}");
    }

    #[test]
    fn lockout_doubles_up_to_the_maximum() {
        let l = quick();
        for _ in 0..5 {
            l.fail("k");
        }
        assert!(l.check("k").unwrap_err() > Duration::from_secs(18));
        for _ in 0..10 {
            l.fail("k");
        }
        assert!(l.check("k").unwrap_err() <= Duration::from_secs(40));
    }

    #[test]
    fn success_clears_and_keys_are_separate() {
        let l = quick();
        for _ in 0..4 {
            l.fail("a");
        }
        assert!(l.check("a").is_err());
        assert!(l.check("b").is_ok());
        assert!(l.check_all(&["b", "a"]).is_err());
        l.succeed("a");
        assert!(l.check("a").is_ok());
    }
}
