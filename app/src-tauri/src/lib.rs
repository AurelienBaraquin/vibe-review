//! Vibe Review desktop app: tray icon, global hotkeys, floating pill and the review pipeline.

mod audio;
mod capture;
mod models;
mod session;
mod settings;
mod transcribe;

use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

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
    log(
        app,
        format!(
            "Hotkeys: {} start/stop, {} screenshot",
            s.hotkey_record, s.hotkey_capture
        ),
    );
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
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
