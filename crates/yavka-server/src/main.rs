//! Yavka server.

mod app;
mod auth;
mod backup;
mod checks;
mod db;
mod docker;
mod error;
mod guard;
mod host;
mod lab;
mod limiter;
mod settings;
mod state;
#[cfg(test)]
mod tests;
mod widgets;

use std::net::SocketAddr;

use tracing_subscriber::EnvFilter;

use crate::settings::Settings;
use crate::state::AppState;

/// `yavka healthcheck`: asks the running server for /api/health and exits 0
/// or 1. Lets the container check itself without curl in the image.
fn healthcheck() -> std::process::ExitCode {
    if server_answers() { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
}

/// Whether a Yavka server answers on this machine's port.
fn server_answers() -> bool {
    use std::io::{Read, Write};
    use std::time::Duration;
    let port = Settings::from_env().map(|c| c.bind.port()).unwrap_or(settings::DEFAULT_PORT);
    (|| -> std::io::Result<bool> {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let mut stream = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.write_all(b"GET /api/health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
        let mut reply = String::new();
        stream.take(4096).read_to_string(&mut reply)?;
        Ok(reply.starts_with("HTTP/1.1 200"))
    })()
    .unwrap_or(false)
}

fn main() -> anyhow::Result<std::process::ExitCode> {
    match std::env::args().nth(1).as_deref() {
        Some("healthcheck") => return Ok(healthcheck()),
        Some("--version" | "version") => {
            println!("yavka {}", app::VERSION);
            return Ok(std::process::ExitCode::SUCCESS);
        }
        Some("reset-password") => {
            let user = std::env::args().nth(2);
            return tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(reset_password(user));
        }
        Some(cmd @ ("backup" | "restore")) => {
            let arg = std::env::args().nth(2).map(std::path::PathBuf::from);
            let restore = cmd == "restore";
            return tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(backup_or_restore(restore, arg));
        }
        Some("help" | "--help" | "-h") => {
            println!(
                "yavka {}\n\n\
                 yavka                          run the server\n\
                 yavka reset-password [USER]    set a new random password and sign USER out everywhere\n\
                 yavka backup [FOLDER]          copy the database and config into FOLDER (default: DATA/backups)\n\
                 yavka restore BACKUP           put a backup back (stop the server first)\n\
                 yavka healthcheck              exit 0 if the local server answers (for Docker)\n\
                 yavka --version                print the version",
                app::VERSION
            );
            return Ok(std::process::ExitCode::SUCCESS);
        }
        _ => {}
    }
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(serve())?;
    Ok(std::process::ExitCode::SUCCESS)
}

/// `yavka reset-password [USER]`: for when the password is forgotten.
/// Needs access to the data folder, e.g. `docker exec yavka /yavka reset-password asha`.
async fn reset_password(user: Option<String>) -> anyhow::Result<std::process::ExitCode> {
    let cfg = Settings::from_env()?;
    let db = db::open(&cfg.data_dir).await?;
    match auth::reset_password(&db, user.as_deref()).await {
        Ok((username, password)) => {
            println!("New password for {username}: {password}");
            println!("All of {username}'s sessions were signed out. Change this password after signing in.");
            Ok(std::process::ExitCode::SUCCESS)
        }
        Err(e) => {
            eprintln!("{e}");
            Ok(std::process::ExitCode::FAILURE)
        }
    }
}

/// `yavka backup [FOLDER]` and `yavka restore BACKUP`.
async fn backup_or_restore(restore: bool, arg: Option<std::path::PathBuf>) -> anyhow::Result<std::process::ExitCode> {
    let cfg = Settings::from_env()?;
    let result = if restore {
        let Some(from) = arg else {
            eprintln!("Which backup? For example: yavka restore /data/backups/yavka-20261203-071500");
            return Ok(std::process::ExitCode::FAILURE);
        };
        if server_answers() {
            eprintln!(
                "Yavka is running. Stop it first, then restore from a one-off container:\n  \
                 docker stop yavka\n  \
                 docker run --rm --volumes-from yavka --entrypoint /yavka <image> restore {}\n  \
                 docker start yavka",
                from.display()
            );
            return Ok(std::process::ExitCode::FAILURE);
        }
        backup::restore(&cfg.data_dir, &cfg.config_dir, &from).await.map(|safety| {
            println!("Restored {}.", from.display());
            println!("What was there before is in {}.", safety.display());
        })
    } else {
        let into = arg.unwrap_or_else(|| backup::default_dir(&cfg.data_dir));
        backup::backup(&cfg.data_dir, &cfg.config_dir, &into)
            .await
            .map(|dest| println!("Backed up to {}", dest.display()))
    };
    match result {
        Ok(()) => Ok(std::process::ExitCode::SUCCESS),
        Err(e) => {
            eprintln!("{e:#}");
            Ok(std::process::ExitCode::FAILURE)
        }
    }
}

async fn serve() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "yavka=info,tower_http=warn".into()))
        .init();

    let cfg = Settings::from_env()?;
    let db = db::open(&cfg.data_dir).await?;

    // Until the admin exists, setting Yavka up needs a code from this log,
    // so whoever reaches the page first cannot take over the lab.
    let setup_code = if auth::needs_setup(&db).await? {
        let code = cfg.setup_code.clone().unwrap_or_else(auth::generate_setup_code);
        if cfg.setup_code.is_some() {
            tracing::warn!("Yavka is not set up yet. Open it in a browser and use the code from YAVKA_SETUP_CODE.");
        } else {
            tracing::warn!("Yavka is not set up yet. Open it in a browser and enter this setup code: {code}");
        }
        Some(code)
    } else {
        None
    };
    let lab = std::sync::Arc::new(lab::store::LabStore::open(cfg.config_dir.clone()));
    lab.clone().watch(std::time::Duration::from_secs(2));
    let docker = docker::Discovery::new(cfg.docker.clone(), lab.clone());
    docker.start();
    let checks = checks::Engine::new(db.clone(), lab.clone(), docker.clone())?;
    checks.start();
    let roots = host::read::Roots { proc: cfg.host_proc.clone(), sys: cfg.host_sys.clone() };
    let host = host::Host::new(roots, cfg.data_dir.clone(), lab.clone());
    host.start(checks.clone());
    let widgets = widgets::Widgets::new(lab.clone(), checks.clone())?;
    widgets.start();
    let state = AppState::new(db, cfg.clone(), lab, checks, host, docker, widgets, setup_code);

    match &cfg.web_dir {
        Some(dir) if !dir.join("index.html").is_file() => {
            tracing::warn!("YAVKA_WEB_DIR is {} but it has no index.html", dir.display())
        }
        None => tracing::info!("YAVKA_WEB_DIR is not set: serving the API only"),
        _ => {}
    }

    let listener = tokio::net::TcpListener::bind(cfg.bind)
        .await
        .map_err(|e| anyhow::anyhow!("cannot listen on {}: {e}", cfg.bind))?;
    tracing::info!("Yavka {} listening on http://{}", app::VERSION, cfg.bind);
    axum::serve(listener, app::router(state).into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    tracing::info!("Yavka stopped");
    Ok(())
}

/// Ctrl-C everywhere, and SIGTERM on Unix so `docker stop` is quick and clean.
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
}
