//! Vibe Review desktop app: tray icon, global hotkeys, floating pill and the review pipeline.

mod audio;
mod capture;
mod clock;
mod models;
mod note;
mod overlay;
mod replay;
mod session;
mod settings;
mod transcribe;

use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// Local Whisper transcription, exposed for the benchmark example.
pub fn transcribe_local(
    model: &std::path::Path,
    audio: &[f32],
    language: Option<&str>,
    prompt: Option<&str>,
) -> Result<(Vec<vr_core::Word>, Option<String>), String> {
    transcribe::local(model, audio, language, prompt).map(|t| (t.words, t.language))
}

/// Sends a line to the development log shown in the settings window.
pub fn log(app: &AppHandle, line: impl Into<String>) {
    let line = line.into();
    println!("[vibe-review] {line}");
    let _ = app.emit("vr://log", line);
}

fn show_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("settings") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Vibe Review", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings, &quit])?;

    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().expect("app icon"))
        .tooltip("Vibe Review")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "settings" => show_settings(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// Small borderless, transparent, always-on-top window that never takes focus
/// or mouse clicks, centred at the top of the primary screen.
fn build_pill(app: &AppHandle) -> tauri::Result<()> {
    const W: f64 = 300.0;
    const H: f64 = 44.0;
    let window = WebviewWindowBuilder::new(app, "pill", WebviewUrl::App("pill.html".into()))
        .title("Vibe Review")
        .inner_size(W, H)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focusable(false)
        .visible(false)
        .build()?;
    let _ = window.set_ignore_cursor_events(true);
    if let Ok(Some(monitor)) = window.primary_monitor() {
        let scale = monitor.scale_factor();
        let size = monitor.size().to_logical::<f64>(scale);
        let pos = monitor.position().to_logical::<f64>(scale);
        let _ = window.set_position(tauri::LogicalPosition::new(
            pos.x + (size.width - W) / 2.0,
            pos.y + 12.0,
        ));
    }
    Ok(())
}

fn register_hotkeys(app: &AppHandle) -> Result<(), String> {
    let s = app
        .state::<session::State>()
        .settings
        .lock()
        .unwrap()
        .clone();
    let record: Shortcut = s
        .hotkey_record
        .parse()
        .map_err(|e| format!("Bad record hotkey '{}': {e}", s.hotkey_record))?;
    let capture: Shortcut = s
        .hotkey_capture
        .parse()
        .map_err(|e| format!("Bad capture hotkey '{}': {e}", s.hotkey_capture))?;
    let pause: Shortcut = s
        .hotkey_pause
        .parse()
        .map_err(|e| format!("Bad pause hotkey '{}': {e}", s.hotkey_pause))?;
    let freeze: Shortcut = s
        .hotkey_freeze
        .parse()
        .map_err(|e| format!("Bad freeze hotkey '{}': {e}", s.hotkey_freeze))?;
    let region: Shortcut = s
        .hotkey_region
        .parse()
        .map_err(|e| format!("Bad region hotkey '{}': {e}", s.hotkey_region))?;
    let note_key: Shortcut = s
        .hotkey_note
        .parse()
        .map_err(|e| format!("Bad note hotkey '{}': {e}", s.hotkey_note))?;
    let replay_key: Shortcut = s
        .hotkey_replay
        .parse()
        .map_err(|e| format!("Bad replay hotkey '{}': {e}", s.hotkey_replay))?;

    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    gs.on_shortcut(record, |app, _, event| {
        if event.state() == ShortcutState::Pressed {
            session::toggle(app);
        }
    })
    .map_err(|e| format!("Hotkey {}: {e}", s.hotkey_record))?;
    gs.on_shortcut(capture, |app, _, event| {
        if event.state() == ShortcutState::Pressed {
            session::take_capture(app);
        }
    })
    .map_err(|e| format!("Hotkey {}: {e}", s.hotkey_capture))?;
    let push_to_talk = s.push_to_talk;
    gs.on_shortcut(pause, move |app, _, event| {
        match (push_to_talk, event.state()) {
            // Push-to-talk: held = talking, released = paused.
            (true, ShortcutState::Pressed) => session::set_paused(app, false),
            (true, ShortcutState::Released) => session::set_paused(app, true),
            (false, ShortcutState::Pressed) => session::toggle_pause(app),
            (false, ShortcutState::Released) => {}
        }
    })
    .map_err(|e| format!("Hotkey {}: {e}", s.hotkey_pause))?;
    gs.on_shortcut(freeze, |app, _, event| {
        if event.state() == ShortcutState::Pressed {
            overlay::start(app, overlay::FreezeMode::Draw);
        }
    })
    .map_err(|e| format!("Hotkey {}: {e}", s.hotkey_freeze))?;
    gs.on_shortcut(region, |app, _, event| {
        if event.state() == ShortcutState::Pressed {
            overlay::start(app, overlay::FreezeMode::Region);
        }
    })
    .map_err(|e| format!("Hotkey {}: {e}", s.hotkey_region))?;
    gs.on_shortcut(replay_key, |app, _, event| {
        if event.state() == ShortcutState::Pressed {
            replay::save(app);
        }
    })
    .map_err(|e| format!("Hotkey {}: {e}", s.hotkey_replay))?;
    gs.on_shortcut(note_key, |app, _, event| {
        if event.state() == ShortcutState::Pressed {
            note::open(app);
        }
    })
    .map_err(|e| format!("Hotkey {}: {e}", s.hotkey_note))?;
    log(
        app,
        format!(
            "Hotkeys: {} start/stop, {} screenshot, {} {}, {} freeze & draw, {} region, {} replay, {} note",
            s.hotkey_record,
            s.hotkey_capture,
            s.hotkey_pause,
            if push_to_talk {
                "hold to talk"
            } else {
                "pause"
            },
            s.hotkey_freeze,
            s.hotkey_region,
            s.hotkey_replay,
            s.hotkey_note
        ),
    );
    Ok(())
}

#[derive(serde::Serialize)]
struct ModelInfo {
    file: &'static str,
    label: &'static str,
    installed: bool,
}

#[tauri::command]
fn get_settings(state: tauri::State<session::State>) -> settings::Settings {
    state.settings.lock().unwrap().clone()
}

/// Saves the settings and re-registers the hotkeys. On a hotkey error the
/// previous settings are restored so the app never ends up without hotkeys.
#[tauri::command]
fn save_settings(app: AppHandle, new: settings::Settings) -> Result<(), String> {
    let state = app.state::<session::State>();
    let previous = std::mem::replace(&mut *state.settings.lock().unwrap(), new.clone());
    if let Err(e) = register_hotkeys(&app) {
        *state.settings.lock().unwrap() = previous;
        let _ = register_hotkeys(&app);
        return Err(e);
    }
    settings::save(&app, &new)
}

#[tauri::command]
fn list_models(app: AppHandle) -> Vec<ModelInfo> {
    let dir = models::dir(&app).ok();
    models::MODELS
        .iter()
        .map(|(file, label)| ModelInfo {
            file,
            label,
            installed: dir.as_ref().is_some_and(|d| d.join(file).exists()),
        })
        .collect()
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            list_models,
            overlay::freeze_info,
            overlay::freeze_pixels,
            overlay::annotation_time,
            overlay::save_freeze_png,
            overlay::finish_freeze,
            overlay::finish_region,
            overlay::cancel_freeze,
            note::save_note,
            note::cancel_note
        ])
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(session::State::default())
        .setup(|app| {
            let handle = app.handle();
            *app.state::<session::State>().settings.lock().unwrap() = settings::load(handle);
            build_tray(handle)?;
            build_pill(handle)?;
            if let Err(e) = register_hotkeys(handle) {
                log(handle, e);
                show_settings(handle);
            }
            log(handle, "Vibe Review started");
            if overlay::selftest_enabled() {
                // Dev only: start a review, freeze & draw by script, stop.
                let app = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    session::toggle(&app);
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    session::take_capture(&app);
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    overlay::start(&app, overlay::FreezeMode::Draw);
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    overlay::start(&app, overlay::FreezeMode::Region);
                    std::thread::sleep(std::time::Duration::from_secs(4));
                    replay::save(&app);
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    note::open(&app);
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    let shown = app.get_webview_window("note").is_some();
                    note::finish(
                        &app,
                        Some(format!("self-test note (window shown: {shown})")),
                    );
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    session::toggle(&app);
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing a window only hides it: the app lives in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Vibe Review")
        .run(|_app, event| {
            // Keep running when no window is visible; only the tray "Quit" exits.
            if let RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}
