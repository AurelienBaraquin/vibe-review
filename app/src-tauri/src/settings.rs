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
    /// Names and terms Whisper should recognise (product, component, game names).
    /// Passed as the initial prompt.
    pub vocabulary: String,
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
            replay: true,
            capture_mode: CaptureMode::ActiveWindow,
            language: None,
            engine: Engine::Local,
            model: crate::models::DEFAULT_MODEL.into(),
            groq_api_key: None,
            keep_audio: false,
            preview: false,
            vocabulary: DEFAULT_VOCABULARY.into(),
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
