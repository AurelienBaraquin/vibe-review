//! Speech to words with timestamps. Engines are added in P0.6 / P1.7 / P1.8.

use tauri::AppHandle;
use vr_core::Word;

use crate::{audio::Recording, settings::Settings};

pub struct Transcript {
    pub words: Vec<Word>,
    pub language: Option<String>,
    pub engine: String,
}

pub fn run(_app: &AppHandle, _rec: &Recording, _settings: &Settings) -> Result<Transcript, String> {
    Ok(Transcript {
        words: Vec::new(),
        language: None,
        engine: "none (transcription not implemented yet)".into(),
    })
}
