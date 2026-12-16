//! Preview before sending (SPEC EXP-06): check the transcript, fix a word,
//! remove a capture, then copy the command. Off by default (one-paste flow).

use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use tauri::{ipc::Response, AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use vr_core::bundle::{
    remove_events, remove_markers, render_review_md_with, render_transcript, Event, Meta,
};

use crate::{
    log,
    session::{pill, PillState, State},
};

const LABEL: &str = "preview";

/// Opens the preview of a written bundle.
pub fn open(app: &AppHandle, dir: PathBuf) {
    *app.state::<State>().preview.lock().unwrap() = Some(dir);
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let built = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("preview.html".into()))
            .title("Vibe Review — Preview")
            .inner_size(1040.0, 720.0)
            .center()
            .build()
            .and_then(|w| w.set_focus());
        if let Err(e) = built {
            log(&app, format!("Preview window: {e}"));
        }
    });
}

fn current_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.state::<State>()
        .preview
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "No review to preview".to_string())
}

fn read_meta(dir: &Path) -> Result<Meta, String> {
    let json = std::fs::read_to_string(dir.join("meta.json")).map_err(|e| e.to_string())?;
    serde_json::from_str(&json).map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct Item {
    id: String,
    /// Image shown as thumbnail.
    file: String,
    label: String,
}

#[derive(Serialize)]
pub struct PreviewData {
    pub(crate) transcript: String,
    items: Vec<Item>,
}

#[tauri::command]
pub fn preview_load(app: AppHandle) -> Result<PreviewData, String> {
    let meta = read_meta(&current_dir(&app)?)?;
    let items = meta
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Capture { id, file, t, .. } => Some(Item {
                id: id.clone(),
                file: file.clone(),
                label: format!("{id} · {t:.1}s"),
            }),
            Event::Replay { id, frames, t, .. } => Some(Item {
                id: id.clone(),
                file: frames.last()?.clone(),
                label: format!("{id} · {t:.1}s · {} frames", frames.len()),
            }),
            _ => None,
        })
        .collect();
    Ok(PreviewData {
        transcript: render_transcript(&meta),
        items,
    })
}

/// A relative file inside the bundle, never outside it.
fn bundle_file(dir: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel = Path::new(rel);
    if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err("Invalid path".into());
    }
    Ok(dir.join(rel))
}

#[tauri::command]
pub fn preview_image(app: AppHandle, file: String) -> Result<Response, String> {
    let path = bundle_file(&current_dir(&app)?, &file)?;
    std::fs::read(path)
        .map(Response::new)
        .map_err(|e| e.to_string())
}

fn close(app: &AppHandle) {
    *app.state::<State>().preview.lock().unwrap() = None;
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
}

#[tauri::command]
pub async fn preview_send(
    app: AppHandle,
    transcript: String,
    removed: Vec<String>,
) -> Result<(), String> {
    let dir = current_dir(&app)?;
    let mut meta = read_meta(&dir)?;
    let original = render_transcript(&meta);
    let ids: Vec<&str> = removed.iter().map(String::as_str).collect();
    for file in remove_events(&mut meta, &ids) {
        let _ = std::fs::remove_file(bundle_file(&dir, &file)?);
    }
    let transcript = remove_markers(&transcript, &ids);
    meta.edited = !ids.is_empty() || transcript.trim() != original.trim();
    std::fs::write(
        dir.join("review.md"),
        render_review_md_with(&meta, &transcript),
    )
    .map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("meta.json"), json).map_err(|e| e.to_string())?;
    let command = crate::transport::deliver(&app, &dir)?;
    crate::refresh_tray(&app);
    close(&app);
    log(&app, format!("Review ready: {command}"));
    pill(
        &app,
        PillState::Ready {
            message: "Review ready — paste it in your agent".into(),
        },
    );
    crate::session::hide_pill_later(&app);
    Ok(())
}

#[tauri::command]
pub async fn preview_discard(app: AppHandle) -> Result<(), String> {
    let dir = current_dir(&app)?;
    close(&app);
    crate::transport::tunnel::close();
    std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    log(&app, format!("Review discarded: {}", dir.display()));
    Ok(())
}
