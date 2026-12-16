//! Past reviews (SPEC EXP-08) and `.vibereview` files (EXP-07), shown in the
//! settings window: copy the command again, open the folder, export, delete,
//! import a review someone sent you.

use std::path::PathBuf;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::log;

#[derive(Serialize)]
pub struct ReviewInfo {
    id: String,
    created: String,
    duration_s: f64,
    project: Option<String>,
    captures: usize,
    replays: usize,
    notes: usize,
    words: usize,
}

impl ReviewInfo {
    pub fn id(&self) -> &str {
        &self.id
    }
}

fn reviews_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("reviews"))
}

/// The folder of review `id`, refusing anything but a plain existing name.
fn review_dir(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || id.contains(['/', '\\', ':']) || id.starts_with('.') {
        return Err("Unknown review".into());
    }
    let dir = reviews_dir(app)?.join(id);
    if !dir.join("meta.json").is_file() {
        return Err("Unknown review".into());
    }
    Ok(dir)
}

fn changed(app: &AppHandle) {
    let _ = app.emit("vr://reviews-changed", ());
}

#[tauri::command]
pub fn list_reviews(app: AppHandle) -> Result<Vec<ReviewInfo>, String> {
    let dir = reviews_dir(&app)?;
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut list: Vec<ReviewInfo> = entries
        .flatten()
        .filter_map(|e| {
            let json = std::fs::read_to_string(e.path().join("meta.json")).ok()?;
            let meta: vr_core::bundle::Meta = serde_json::from_str(&json).ok()?;
            use vr_core::bundle::Event;
            let count = |f: fn(&Event) -> bool| meta.events.iter().filter(|e| f(e)).count();
            Some(ReviewInfo {
                id: e.file_name().to_string_lossy().into_owned(),
                created: meta.created.clone(),
                duration_s: meta.duration_s,
                project: meta.project.clone(),
                captures: count(|e| matches!(e, Event::Capture { .. })),
                replays: count(|e| matches!(e, Event::Replay { .. })),
                notes: count(|e| matches!(e, Event::Note { .. })),
                words: meta.words.len(),
            })
        })
        .collect();
    list.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(list)
}

/// Makes the review reachable again (current transport settings) and copies the command.
#[tauri::command]
pub async fn resend_review(app: AppHandle, id: String) -> Result<String, String> {
    let dir = review_dir(&app, &id)?;
    let command = tauri::async_runtime::spawn_blocking(move || {
        let command = crate::transport::deliver(&app, &dir);
        crate::refresh_tray(&app);
        command
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(command)
}

#[tauri::command]
pub fn open_review_folder(app: AppHandle, id: String) -> Result<(), String> {
    reveal(&review_dir(&app, &id)?, false)
}

/// Shows a folder, or selects a file in its folder, in the file manager.
fn reveal(path: &std::path::Path, select: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("explorer.exe");
        if select {
            cmd.arg(format!("/select,{}", path.display()));
        } else {
            cmd.arg(path);
        }
        cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        let target = if select {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(opener)
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Writes `<id>.vibereview` in the Downloads folder and shows it.
#[tauri::command]
pub async fn export_review(app: AppHandle, id: String) -> Result<String, String> {
    let out = export_to_downloads(&app, id).await?;
    let _ = reveal(&out, true);
    Ok(out.display().to_string())
}

/// Writes `<id>.vibereview` in the Downloads folder.
pub async fn export_to_downloads(app: &AppHandle, id: String) -> Result<PathBuf, String> {
    let dir = review_dir(app, &id)?;
    let out_dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().home_dir())
        .map_err(|e| e.to_string())?;
    let out = out_dir.join(format!("{id}.vibereview"));
    let path = out.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let sealed = vr_core::seal::seal_dir(&dir, &id).map_err(|e| e.to_string())?;
        std::fs::write(&path, vr_core::seal::export_file(&sealed)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    log(app, format!("Exported {}", out.display()));
    Ok(out)
}

#[tauri::command]
pub fn delete_review(app: AppHandle, id: String) -> Result<(), String> {
    let dir = review_dir(&app, &id)?;
    std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    log(&app, format!("Review deleted: {id}"));
    changed(&app);
    Ok(())
}

/// Imports a `.vibereview` file (raw bytes as the request body) into the
/// history and copies its command.
#[tauri::command]
pub async fn import_review(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected the file's bytes".into());
    };
    import_bytes(app, bytes.clone()).await
}

/// Imports a `.vibereview` file's bytes; returns the copied command.
pub async fn import_bytes(app: AppHandle, bytes: Vec<u8>) -> Result<String, String> {
    let reviews = reviews_dir(&app)?;
    let id = tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let tar_gz = vr_core::seal::open_export(&bytes)
            .map_err(|e| format!("Not a valid .vibereview file: {e}"))?;
        let id = vr_core::seal::packed_id(&tar_gz).map_err(|e| e.to_string())?;
        if reviews.join(&id).exists() {
            return Err(format!("Review {id} is already in the history"));
        }
        std::fs::create_dir_all(&reviews).map_err(|e| e.to_string())?;
        vr_core::seal::unpack(&tar_gz, &reviews).map_err(|e| e.to_string())?;
        Ok(id)
    })
    .await
    .map_err(|e| e.to_string())??;
    log(&app, format!("Imported review {id}"));
    changed(&app);
    resend_review(app, id).await
}
