//! Local Whisper models: downloaded once from the official whisper.cpp
//! repository on Hugging Face into the app data folder.

use std::{
    io::{Read, Write},
    path::PathBuf,
};

use tauri::{AppHandle, Manager};

/// Default model, chosen by the phase 0 benchmark (docs/decisions/0004).
pub const DEFAULT_MODEL: &str = "ggml-small-q5_1.bin";

/// Models offered in the settings: (file name, label).
pub const MODELS: &[(&str, &str)] = &[
    ("ggml-small-q5_1.bin", "Small — fast, ~190 MB (default)"),
    ("ggml-medium-q5_0.bin", "Medium — ~540 MB, 3x slower"),
    (
        "ggml-large-v3-turbo-q5_0.bin",
        "Large v3 turbo — best quality, ~575 MB, 5x slower",
    ),
];

const BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

pub fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("models"))
}

/// Returns the model path, downloading it first if needed.
/// `progress` receives a percentage while downloading.
pub fn ensure(
    app: &AppHandle,
    name: &str,
    mut progress: impl FnMut(u8),
) -> Result<PathBuf, String> {
    if !MODELS.iter().any(|(n, _)| *n == name) {
        return Err(format!("Unknown model '{name}'"));
    }
    let dir = dir(app)?;
    let path = dir.join(name);
    if path.exists() {
        return Ok(path);
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let part = dir.join(format!("{name}.part"));
    let mut response = reqwest::blocking::Client::builder()
        .timeout(None)
        .build()
        .map_err(|e| e.to_string())?
        .get(format!("{BASE_URL}/{name}"))
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Downloading model: {e}"))?;
    let total = response.content_length().unwrap_or(0);
    let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 1 << 20];
    let (mut done, mut last_pct) = (0u64, u8::MAX);
    loop {
        let n = response
            .read(&mut buf)
            .map_err(|e| format!("Downloading model: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        if let Some(pct) = (done * 100).checked_div(total) {
            let pct = pct.min(100) as u8;
            if pct != last_pct {
                last_pct = pct;
                progress(pct);
            }
        }
    }
    file.flush().map_err(|e| e.to_string())?;
    drop(file);
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    Ok(path)
}
