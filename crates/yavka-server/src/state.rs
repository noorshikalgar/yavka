//! Shared state for every request.

use std::ops::Deref;
use std::sync::{Arc, Mutex};

use sqlx::SqlitePool;

use crate::config::Config;
use crate::limiter::{Limiter, Policy};

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

pub struct Inner {
    pub db: SqlitePool,
    pub cfg: Config,
    pub limiter: Limiter,
    /// The first-run setup code (normalised), while no admin exists.
    setup_code: Mutex<Option<String>>,
}

impl AppState {
    pub fn new(db: SqlitePool, cfg: Config, setup_code: Option<String>) -> Self {
        Self(Arc::new(Inner {
            db,
            cfg,
            limiter: Limiter::new(Policy::default()),
            setup_code: Mutex::new(setup_code.map(|c| crate::config::normalize_code(&c))),
        }))
    }

    pub fn setup_code(&self) -> Option<String> {
        self.setup_code.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Called once the admin exists: the code can never be used again.
    pub fn clear_setup_code(&self) {
        *self.setup_code.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}
