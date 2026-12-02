//! Shared state for every request.

use std::ops::Deref;
use std::sync::{Arc, Mutex};

use sqlx::SqlitePool;

use crate::checks::Engine;
use crate::docker::Discovery;
use crate::host::Host;
use crate::lab::store::LabStore;
use crate::limiter::{Limiter, Policy};
use crate::settings::Settings;

#[derive(Clone)]
pub struct AppState(Arc<Inner>);

pub struct Inner {
    pub db: SqlitePool,
    pub cfg: Settings,
    pub limiter: Limiter,
    /// The lab, from config.yml.
    pub lab: Arc<LabStore>,
    /// Health checks, their history and the live stream.
    pub checks: Arc<Engine>,
    /// The machine's CPU, memory, disks and network.
    pub host: Arc<Host>,
    /// Containers, from Docker.
    pub docker: Arc<Discovery>,
    /// The first-run setup code (normalised), while no admin exists.
    setup_code: Mutex<Option<String>>,
}

impl AppState {
    pub fn new(
        db: SqlitePool,
        cfg: Settings,
        lab: Arc<LabStore>,
        checks: Arc<Engine>,
        host: Arc<Host>,
        docker: Arc<Discovery>,
        setup_code: Option<String>,
    ) -> Self {
        Self(Arc::new(Inner {
            db,
            cfg,
            limiter: Limiter::new(Policy::default()),
            lab,
            checks,
            host,
            docker,
            setup_code: Mutex::new(setup_code.map(|c| crate::settings::normalize_code(&c))),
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
