//! Installs the `/vibe-review` skill on this computer (SPEC AGT-05), from the
//! copy built into the app: no download.

use std::path::PathBuf;

use tauri::{AppHandle, Manager};

use crate::log;

const FILES: [(&str, &str); 2] = [
    (
        "SKILL.md",
        include_str!("../../../skill/vibe-review/SKILL.md"),
    ),
    (
        "scripts/fetch.sh",
        include_str!("../../../skill/vibe-review/scripts/fetch.sh"),
    ),
];

/// Skill folders of the agents found on this computer: Claude Code (also read
/// by Cursor) always, Codex when installed.
fn targets(home: PathBuf) -> Vec<PathBuf> {
    let mut out = vec![home.join(".claude").join("skills")];
    if home.join(".codex").is_dir() {
        out.push(home.join(".codex").join("skills"));
    }
    out
}

/// Writes the skill into each target; returns the folders written.
#[tauri::command]
pub fn install_skill(app: AppHandle) -> Result<Vec<String>, String> {
    let home = app.path().home_dir().map_err(|e| e.to_string())?;
    let mut done = Vec::new();
    for target in targets(home) {
        let dir = target.join("vibe-review");
        for (name, text) in FILES {
            let path = dir.join(name);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        log(&app, format!("Skill installed in {}", dir.display()));
        done.push(dir.display().to_string());
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_copy_is_the_skill() {
        assert!(FILES[0].1.starts_with("---\nname: vibe-review\n"));
        assert!(FILES[1].1.starts_with("#!/bin/sh\n"));
        assert!(
            !FILES[1].1.contains('\r'),
            "fetch.sh must keep LF line endings"
        );
    }

    #[test]
    fn codex_only_when_installed() {
        let home = std::env::temp_dir().join(format!("vr-skill-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        assert_eq!(targets(home.clone()).len(), 1);
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        assert_eq!(targets(home.clone()).len(), 2);
        let _ = std::fs::remove_dir_all(home);
    }
}
