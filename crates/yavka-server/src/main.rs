//! Yavka server.

mod app;
mod config;

use tracing_subscriber::EnvFilter;

use crate::config::Config;

/// `yavka healthcheck`: asks the running server for /api/health and exits 0
/// or 1. Lets the container check itself without curl in the image.
fn healthcheck() -> std::process::ExitCode {
    use std::io::{Read, Write};
    use std::time::Duration;
    let port = Config::from_env().map(|c| c.bind.port()).unwrap_or(config::DEFAULT_PORT);
    let ok = (|| -> std::io::Result<bool> {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let mut stream = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.write_all(b"GET /api/health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
        let mut reply = String::new();
        stream.take(4096).read_to_string(&mut reply)?;
        Ok(reply.starts_with("HTTP/1.1 200"))
    })()
    .unwrap_or(false);
    if ok { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
}

fn main() -> anyhow::Result<std::process::ExitCode> {
    match std::env::args().nth(1).as_deref() {
        Some("healthcheck") => return Ok(healthcheck()),
        Some("--version" | "version") => {
            println!("yavka {}", app::VERSION);
            return Ok(std::process::ExitCode::SUCCESS);
        }
        _ => {}
    }
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(serve())?;
    Ok(std::process::ExitCode::SUCCESS)
}

async fn serve() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "yavka=info,tower_http=warn".into()))
        .init();

    let cfg = Config::from_env()?;
    std::fs::create_dir_all(&cfg.data_dir)
        .map_err(|e| anyhow::anyhow!("cannot create the data folder {}: {e}", cfg.data_dir.display()))?;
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
    axum::serve(listener, app::router(&cfg)).with_graceful_shutdown(shutdown_signal()).await?;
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
