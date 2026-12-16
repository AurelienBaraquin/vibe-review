//! Temporary review branches for cloud agents (ADR 0010).
//!
//! The sealed review is committed alone (`review.vr`) in a throwaway repo and
//! pushed to `vibe-review/<id>` of the project's repo with the system `git`
//! and the user's own credentials. Branches are deleted 24 h later.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::log;

/// Age after which a pushed review branch is deleted.
const KEEP: u64 = 24 * 3600;
/// Give up deleting a branch after this (repo gone, no access).
const GIVE_UP: u64 = 7 * 24 * 3600;
const TIMEOUT: Duration = Duration::from_secs(120);

/// `owner/name`, `github.com/owner/name` or any git URL → URL for `git push`.
pub fn remote_url(repo: &str) -> String {
    let repo = repo.trim().trim_end_matches('/');
    if repo.contains("://") || repo.starts_with("git@") {
        return repo.to_string();
    }
    let path = repo.strip_suffix(".git").unwrap_or(repo);
    if path.matches('/').count() == 1 {
        format!("https://github.com/{path}.git")
    } else {
        format!("https://{path}.git")
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn work_dir(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("git")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// Runs git in `dir`, no console window, no terminal prompt, with a timeout.
fn git(dir: &Path, args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args([
            "-c",
            "user.name=Vibe Review",
            "-c",
            "user.email=vibe-review@localhost",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "git is not installed (needed for the project repo)".into(),
        _ => format!("git: {e}"),
    })?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if status.success() {
                return Ok(());
            }
            let mut err = String::new();
            if let Some(mut s) = child.stderr.take() {
                use std::io::Read;
                let _ = s.read_to_string(&mut err);
            }
            let last = err
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("");
            return Err(format!("git {} failed: {}", args[0], last.trim()));
        }
        if start.elapsed() > TIMEOUT {
            let _ = child.kill();
            return Err(format!("git {} took too long", args[0]));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Pushes the sealed review alone to `branch` of `repo`.
pub fn push(app: &AppHandle, repo: &str, branch: &str, sealed: &[u8]) -> Result<(), String> {
    let dir = work_dir(app, "push")?;
    let result = (|| {
        git(&dir, &["init", "-q"])?;
        std::fs::write(dir.join("review.vr"), sealed).map_err(|e| e.to_string())?;
        git(&dir, &["add", "review.vr"])?;
        git(
            &dir,
            &["commit", "-q", "-m", "Vibe Review (encrypted, temporary)"],
        )?;
        let url = remote_url(repo);
        let target = format!("HEAD:refs/heads/{branch}");
        git(&dir, &["push", "-q", &url, &target])
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result?;
    let mut pending = load(app);
    pending.push(Pushed {
        repo: repo.to_string(),
        branch: branch.to_string(),
        at: now(),
    });
    save(app, &pending);
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pushed {
    repo: String,
    branch: String,
    /// Unix seconds.
    at: u64,
}

fn store(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_local_data_dir()
        .ok()
        .map(|d| d.join("pushed-branches.json"))
}

fn load(app: &AppHandle) -> Vec<Pushed> {
    store(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(app: &AppHandle, list: &[Pushed]) {
    if let (Some(p), Ok(json)) = (store(app), serde_json::to_string_pretty(list)) {
        let _ = std::fs::write(p, json);
    }
}

/// Deletes review branches older than a day (kept and retried on failure).
pub fn cleanup(app: &AppHandle) {
    let pending = load(app);
    if pending.is_empty() {
        return;
    }
    let t = now();
    let mut keep = Vec::new();
    for p in pending {
        let age = t.saturating_sub(p.at);
        if age < KEEP {
            keep.push(p);
            continue;
        }
        let deleted = work_dir(app, "delete").and_then(|dir| {
            git(&dir, &["init", "-q"])?;
            let target = format!("refs/heads/{}", p.branch);
            let r = git(
                &dir,
                &["push", "-q", &remote_url(&p.repo), "--delete", &target],
            );
            let _ = std::fs::remove_dir_all(&dir);
            r
        });
        match deleted {
            Ok(()) => log(
                app,
                format!("Deleted old review branch {} ({})", p.branch, p.repo),
            ),
            Err(e) if age < GIVE_UP => {
                log(app, format!("Could not delete {} yet: {e}", p.branch));
                keep.push(p);
            }
            Err(e) => log(app, format!("Gave up deleting {}: {e}", p.branch)),
        }
    }
    save(app, &keep);
}

#[cfg(test)]
mod tests {
    use super::remote_url;

    #[test]
    fn repo_forms() {
        assert_eq!(remote_url("me/app"), "https://github.com/me/app.git");
        assert_eq!(
            remote_url("github.com/me/app"),
            "https://github.com/me/app.git"
        );
        assert_eq!(
            remote_url("gitlab.com/me/app.git/"),
            "https://gitlab.com/me/app.git"
        );
        assert_eq!(
            remote_url("git@github.com:me/app.git"),
            "git@github.com:me/app.git"
        );
        assert_eq!(
            remote_url("https://github.com/me/app"),
            "https://github.com/me/app"
        );
    }
}
