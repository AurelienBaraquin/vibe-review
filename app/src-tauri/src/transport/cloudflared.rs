//! `cloudflared`, for free Cloudflare Quick Tunnels (no account).
//!
//! Uses the one on PATH if any; otherwise downloads a pinned release from
//! Cloudflare's GitHub once, checked against its published SHA-256.

use std::{
    io::Read,
    path::PathBuf,
    process::{Command, Stdio},
};

use tauri::{AppHandle, Manager};

use crate::log;

const VERSION: &str = "2026.12.0";

#[cfg(all(windows, target_arch = "x86_64"))]
const ASSET: Option<(&str, &str)> = Some((
    "cloudflared-windows-amd64.exe",
    "d0e5ea55d46d0d28e5b55029f5a960b08751594634eb75e43652aeeb0082bcba",
));
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const ASSET: Option<(&str, &str)> = Some((
    "cloudflared-linux-amd64",
    "55a73f40dfac9bee4a3bde83d8e8ff9364ba35816c4921adca949dc4fb9ba3ef",
));
#[cfg(not(any(
    all(windows, target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "x86_64")
)))]
const ASSET: Option<(&str, &str)> = None;

fn on_path() -> bool {
    let mut cmd = Command::new("cloudflared");
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

/// Path (or name) of a usable `cloudflared`, downloading it if needed.
pub fn ensure(app: &AppHandle) -> Result<PathBuf, String> {
    if on_path() {
        return Ok(PathBuf::from("cloudflared"));
    }
    let Some((asset, sha256)) = ASSET else {
        return Err("install cloudflared to use private links on this system".into());
    };
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("bin");
    let name = if cfg!(windows) {
        format!("cloudflared-{VERSION}.exe")
    } else {
        format!("cloudflared-{VERSION}")
    };
    let path = dir.join(name);
    if path.exists() {
        return Ok(path);
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    log(
        app,
        format!("Downloading cloudflared {VERSION} (~55 MB, once)…"),
    );
    let url =
        format!("https://github.com/cloudflare/cloudflared/releases/download/{VERSION}/{asset}");
    let mut bytes = Vec::new();
    reqwest::blocking::Client::builder()
        .timeout(None)
        .build()
        .map_err(|e| e.to_string())?
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("downloading cloudflared: {e}"))?
        .read_to_end(&mut bytes)
        .map_err(|e| format!("downloading cloudflared: {e}"))?;
    if vr_core::seal::sha256_hex(&bytes) != sha256 {
        return Err("downloaded cloudflared does not match its published SHA-256".into());
    }
    let part = path.with_extension("part");
    std::fs::write(&part, &bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755));
    }
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    Ok(path)
}
