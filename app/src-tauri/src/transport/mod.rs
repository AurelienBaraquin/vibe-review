//! How the agent gets the review (SPEC EXP-03..05, §7).
//!
//! - Agent on this computer: the command holds the review folder path.
//! - Agent elsewhere ("remote" setting): the review is sealed (`vr_core::seal`)
//!   and offered through a temporary branch of the project's repo (cloud agents
//!   reach their repo even with network restrictions) and a one-shot Cloudflare
//!   tunnel (SSH, containers, any machine with internet). The command lists
//!   every source; the skill's fetch script uses the first that works.

pub mod cloudflared;
pub mod git;
pub mod tunnel;

use std::path::Path;

use tauri::{AppHandle, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::{
    log,
    session::{pill, PillState, State},
};

/// Raw URL of the fetch script, for agents without the skill (AGT-04).
pub const FETCH_URL: &str =
    "https://raw.githubusercontent.com/AurelienBaraquin/vibe-review/main/skill/vibe-review/scripts/fetch.sh";

/// Sources of one review, in the order the fetch script tries them.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Sources {
    pub local: String,
    pub branch: Option<String>,
    pub url: Option<String>,
    /// Key and SHA-256 of the sealed review.
    pub seal: Option<(String, String)>,
}

impl Sources {
    fn parts(&self) -> Vec<String> {
        let mut parts = vec![self.local.clone()];
        parts.extend(self.branch.iter().map(|b| format!("git:{b}")));
        parts.extend(self.url.iter().cloned());
        if let Some((key, sum)) = &self.seal {
            parts.push(format!("k={key}"));
            parts.push(format!("h={sum}"));
        }
        parts
    }

    fn remote(&self) -> bool {
        self.branch.is_some() || self.url.is_some()
    }

    /// The text copied to the clipboard.
    pub fn command(&self, fallback: bool) -> String {
        let mut out = format!("/vibe-review {}", self.parts().join(" "));
        if fallback && self.remote() {
            let quoted: Vec<String> = self.parts().iter().map(|p| quote(p)).collect();
            out.push_str(&format!(
                "\n(No vibe-review skill? Run: curl -fsSL {FETCH_URL} | sh -s -- {} — then read the review.md it prints and open the images it lists.)",
                quoted.join(" ")
            ));
        }
        out
    }
}

/// Single-quotes for POSIX sh.
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Makes the review reachable by the agent, copies the command and returns it.
pub fn deliver(app: &AppHandle, dir: &Path) -> Result<String, String> {
    let (remote, tunnel_on, fallback, repo) = {
        let state = app.state::<State>();
        let s = state.settings.lock().unwrap();
        let repo = s
            .active_project()
            .map(|p| p.repo.trim().to_string())
            .filter(|r| !r.is_empty());
        (s.remote, s.tunnel, s.skill_fallback, repo)
    };
    let mut sources = Sources {
        local: dir.display().to_string(),
        ..Default::default()
    };
    if remote {
        offer_remotely(app, dir, &mut sources, repo.as_deref(), tunnel_on)?;
    }
    let command = sources.command(fallback);
    let _ = tauri::Emitter::emit(app, "vr://reviews-changed", ());
    app.clipboard()
        .write_text(command.clone())
        .map_err(|e| format!("Clipboard: {e}"))?;
    Ok(command)
}

fn offer_remotely(
    app: &AppHandle,
    dir: &Path,
    sources: &mut Sources,
    repo: Option<&str>,
    tunnel_on: bool,
) -> Result<(), String> {
    let id = dir
        .file_name()
        .ok_or("Review folder has no name")?
        .to_string_lossy()
        .into_owned();
    let sealed = vr_core::seal::seal_dir(dir, &id).map_err(|e| format!("Sealing: {e}"))?;
    let mut errors = Vec::new();
    if let Some(repo) = repo {
        pill(
            app,
            PillState::Processing {
                message: "Pushing the encrypted review…".into(),
            },
        );
        let branch = format!("vibe-review/{id}");
        match git::push(app, repo, &branch, &sealed.bytes) {
            Ok(()) => {
                log(app, format!("Review pushed to {repo} ({branch})"));
                sources.branch = Some(branch);
            }
            Err(e) => errors.push(format!("git: {e}")),
        }
    }
    if tunnel_on {
        pill(
            app,
            PillState::Processing {
                message: "Opening a private link…".into(),
            },
        );
        match tunnel::open(app, sealed.bytes.clone()) {
            Ok(url) => {
                log(
                    app,
                    format!("Review served at {url} until downloaded (15 min max)"),
                );
                sources.url = Some(url);
            }
            Err(e) => errors.push(format!("link: {e}")),
        }
    }
    for e in &errors {
        log(app, format!("Remote delivery failed — {e}"));
    }
    if !sources.remote() {
        return Err(if errors.is_empty() {
            "Agent runs elsewhere, but no project repo and the private link is off".into()
        } else {
            errors.join("; ")
        });
    }
    sources.seal = Some((sealed.key, sealed.sha256));
    Ok(())
}

/// Background cleanup at startup: expired review branches.
pub fn start_cleanup(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || git::cleanup(&app));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_only_command_is_unchanged() {
        let s = Sources {
            local: r"C:\Users\me\reviews\2026_ab".into(),
            ..Default::default()
        };
        assert_eq!(s.command(true), r"/vibe-review C:\Users\me\reviews\2026_ab");
    }

    #[test]
    fn remote_command_lists_sources_then_key_and_fallback() {
        let s = Sources {
            local: r"C:\Users\it's me\r\id".into(),
            branch: Some("vibe-review/id".into()),
            url: Some("https://a-b.trycloudflare.com/tok".into()),
            seal: Some(("KEY".into(), "abc".into())),
        };
        let c = s.command(true);
        let mut lines = c.lines();
        assert_eq!(
            lines.next().unwrap(),
            r"/vibe-review C:\Users\it's me\r\id git:vibe-review/id https://a-b.trycloudflare.com/tok k=KEY h=abc"
        );
        let fallback = lines.next().unwrap();
        assert!(fallback.contains(&format!("curl -fsSL {FETCH_URL} | sh -s -- ")));
        assert!(fallback.contains(r"'C:\Users\it'\''s me\r\id' 'git:vibe-review/id'"));
        assert!(!s.command(false).contains('\n'));
    }
}
