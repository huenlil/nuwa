//! Inject NUWA_VERSION at build time so the HUD version badge never
//! lags a commit behind again: $NUWA_VERSION (CI) > git short SHA of
//! HEAD (+ "+dirty" when the tree has uncommitted changes) > "dev".
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn main() {
    println!("cargo:rerun-if-env-changed=NUWA_VERSION");
    println!("cargo:rerun-if-changed=../.git/HEAD");
    println!("cargo:rerun-if-changed=../.git/index");
    let version = std::env::var("NUWA_VERSION")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(|v| {
            let v = v.trim();
            // CI passes the full SHA; badge wants the short form
            if v.len() == 40 && v.chars().all(|c| c.is_ascii_hexdigit()) {
                v[..7].to_string()
            } else {
                v.to_string()
            }
        })
        .or_else(|| {
            // build.rs runs with cwd = core/; repo root is one up.
            let sha = git(&["-C", "..", "rev-parse", "--short=7", "HEAD"])?;
            let dirty = git(&["-C", "..", "status", "--porcelain"])
                .map(|s| !s.is_empty())
                .unwrap_or(false);
            Some(if dirty { format!("{sha}+dirty") } else { sha })
        })
        .unwrap_or_else(|| "dev".to_string());
    println!("cargo:rustc-env=NUWA_VERSION={version}");
}
