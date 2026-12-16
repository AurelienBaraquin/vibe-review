//! User settings, stored as JSON in the app config folder.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::capture::CaptureMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    /// whisper.cpp on this computer.
    #[default]
    Local,
    /// Groq Whisper API with the user's own key.
    Groq,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hotkey_record: String,
    pub hotkey_capture: String,
    /// Pause/resume; in push-to-talk mode, hold it to talk.
    pub hotkey_pause: String,
    /// The session starts paused and records only while `hotkey_pause` is held.
    pub push_to_talk: bool,
    /// Freeze the screen and draw on it.
    pub hotkey_freeze: String,
    /// Freeze the screen and drag a rectangle to capture.
    pub hotkey_region: String,
    /// Save the last seconds as keyframes.
    pub hotkey_replay: String,
    /// Type a note instead of talking.
    pub hotkey_note: String,
    /// Mouse side buttons ("back" and "forward").
    pub mouse_x1: crate::mouse::MouseAction,
    pub mouse_x2: crate::mouse::MouseAction,
    /// Keep a few seconds of screen samples in memory during a review.
    pub replay: bool,
    pub capture_mode: CaptureMode,
    /// `None` = auto-detect. Otherwise an ISO code such as "fr" or "en".
    pub language: Option<String>,
    pub engine: Engine,
    /// Local Whisper model file name (see `models.rs`).
    pub model: String,
    pub groq_api_key: Option<String>,
    /// Keep `audio.wav` in the review folder (off by default: audio stays private).
    pub keep_audio: bool,
    /// Show the review before copying the command (edit text, remove captures).
    pub preview: bool,
    /// Show the shortcut list under the pill during a review.
    pub pill_shortcuts: bool,
    /// Names and terms Whisper should recognise (product, component, game names).
    /// Passed as the initial prompt.
    pub vocabulary: String,
    /// Per-project glossaries (SPEC TRX-05); the active one is added to `vocabulary`.
    pub projects: Vec<Project>,
    /// Name of the active project, picked in the settings or the tray menu.
    pub active_project: Option<String>,
    /// The agent runs on another machine: seal the review and send it (EXP-03).
    pub remote: bool,
    /// When remote: offer a one-shot tunnel link (EXP-04).
    pub tunnel: bool,
    /// When remote: add a second line usable without the skill (AGT-04).
    pub skill_fallback: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub name: String,
    /// Git repo of the project (`owner/name` or URL), for cloud agents.
    pub repo: String,
    /// Words to recognise for this project, comma separated.
    pub words: String,
}

impl Settings {
    pub fn active_project(&self) -> Option<&Project> {
        let name = self.active_project.as_deref()?;
        self.projects.iter().find(|p| p.name == name)
    }

    pub fn active_project_name(&self) -> Option<&str> {
        self.active_project().map(|p| p.name.as_str())
    }

    /// Initial prompt for Whisper: global words, then the active project's.
    pub fn prompt(&self) -> Option<String> {
        let parts: Vec<&str> = [
            Some(self.vocabulary.trim()),
            self.active_project().map(|p| p.words.trim()),
        ]
        .into_iter()
        .flatten()
        .map(|s| s.trim_end_matches(['.', ',']))
        .filter(|s| !s.is_empty())
        .collect();
        (!parts.is_empty()).then(|| format!("{}.", parts.join(", ")))
    }
}

pub const DEFAULT_VOCABULARY: &str =
    "Claude Code, Codex, Cursor, Vibe Review, GitHub, frontend, backend, bug, commit.";

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey_record: "Alt+Shift+V".into(),
            hotkey_capture: "Alt+Shift+S".into(),
            hotkey_pause: "Alt+Shift+P".into(),
            push_to_talk: false,
            hotkey_freeze: "Alt+Shift+D".into(),
            hotkey_region: "Alt+Shift+A".into(),
            hotkey_replay: "Alt+Shift+X".into(),
            hotkey_note: "Alt+Shift+N".into(),
            mouse_x1: Default::default(),
            mouse_x2: Default::default(),
            replay: true,
            capture_mode: CaptureMode::ActiveWindow,
            language: None,
            engine: Engine::Local,
            model: crate::models::DEFAULT_MODEL.into(),
            groq_api_key: None,
            keep_audio: false,
            preview: false,
            pill_shortcuts: true,
            vocabulary: DEFAULT_VOCABULARY.into(),
            projects: Vec::new(),
            active_project: None,
            remote: false,
            tunnel: true,
            skill_fallback: true,
        }
    }
}

fn path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|d| d.join("settings.json"))
}

pub fn load(app: &AppHandle) -> Settings {
    path(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let p = path(app).ok_or("No config folder")?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(p, json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_project() -> Settings {
        Settings {
            vocabulary: "Claude Code, Codex.".into(),
            projects: vec![Project {
                name: "Slasher".into(),
                repo: String::new(),
                words: "Tauri, SettingsPanel, Gobelin".into(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn prompt_adds_the_active_project_words() {
        let mut s = with_project();
        assert_eq!(s.prompt().as_deref(), Some("Claude Code, Codex."));
        s.active_project = Some("Slasher".into());
        assert_eq!(
            s.prompt().as_deref(),
            Some("Claude Code, Codex, Tauri, SettingsPanel, Gobelin.")
        );
        assert_eq!(s.active_project_name(), Some("Slasher"));
    }

    #[test]
    fn unknown_or_empty_gives_nothing_extra() {
        let mut s = with_project();
        s.active_project = Some("Deleted project".into());
        assert_eq!(s.active_project_name(), None);
        s.vocabulary.clear();
        assert_eq!(s.prompt(), None);
    }

    #[test]
    fn old_settings_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{"hotkey_record":"Alt+Shift+V"}"#).unwrap();
        assert!(s.projects.is_empty());
        assert_eq!(s.hotkey_capture, "Alt+Shift+S");
    }
}
