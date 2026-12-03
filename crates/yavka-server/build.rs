//! Bakes the commit and build date into the binary, for `yavka --version`,
//! the startup log and /api/health.
//!
//! The Docker build has no .git folder, so the release workflow passes them
//! in as YAVKA_COMMIT and YAVKA_BUILD_DATE (build arguments). A local build
//! asks git, and falls back to "unknown".

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=YAVKA_COMMIT");
    println!("cargo:rerun-if-env-changed=YAVKA_BUILD_DATE");
    // A new commit or checkout moves .git/logs/HEAD.
    for p in ["../../.git/HEAD", "../../.git/logs/HEAD"] {
        if std::path::Path::new(p).exists() {
            println!("cargo:rerun-if-changed={p}");
        }
    }

    let commit = std::env::var("YAVKA_COMMIT")
        .ok()
        .map(|c| c.trim().chars().take(12).collect::<String>())
        .filter(|c| !c.is_empty())
        .or_else(|| git(&["rev-parse", "--short=12", "HEAD"]))
        .unwrap_or_else(|| "unknown".into());
    let date = std::env::var("YAVKA_BUILD_DATE")
        .ok()
        .map(|d| d.trim().chars().take(10).collect::<String>())
        .filter(|d| d.len() == 10)
        .or_else(|| git(&["log", "-1", "--format=%cs"]))
        .unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=YAVKA_COMMIT={commit}");
    println!("cargo:rustc-env=YAVKA_BUILD_DATE={date}");
}

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !s.is_empty()).then_some(s)
}
