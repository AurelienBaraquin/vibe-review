//! Vibe Review desktop app: tray icon, global hotkeys, floating pill and the review pipeline.

mod audio;
mod browser;
mod capture;
mod clock;
mod history;
mod live;
mod models;
mod mouse;
mod note;
mod overlay;
mod pill;
mod preview;
mod replay;
mod selftest;
mod session;
mod settings;
mod skill;
mod transcribe;
mod transport;

use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, Submenu},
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

/// Feeds samples to the live transcriber as a microphone would (10 ms blocks,
/// in real time), then stops. Returns the words and how long the stop waited.
pub fn live_from_samples(
    model: &std::path::Path,
    samples: &[f32],
    rate: u32,
    prompt: Option<&str>,
) -> Result<(Vec<vr_core::Word>, f64), String> {
    let live = live::Live::start(live::Options {
        model: model.to_path_buf(),
        input_rate: rate,
        language: None,
        prompt: prompt.map(str::to_string),
    });
    let tx = live.sender();
    let block = rate as usize / 100;
    let start = std::time::Instant::now();
    for (i, chunk) in samples.chunks(block).enumerate() {
        let due = std::time::Duration::from_secs_f64((i * block) as f64 / rate as f64);
        if let Some(wait) = due.checked_sub(start.elapsed()) {
            std::thread::sleep(wait);
        }
        let _ = tx.send(chunk.to_vec());
    }
    drop(tx);
    let stop = std::time::Instant::now();
    let transcript = live.finish()?;
    Ok((transcript.words, stop.elapsed().as_secs_f64()))
}

/// Phrase-by-phrase transcription (as during a live review), for examples and benchmarks.
pub fn transcribe_by_phrase(
    model: &std::path::Path,
    audio: &[f32],
    language: Option<&str>,
    prompt: Option<&str>,
    dtw: bool,
) -> Result<(Vec<vr_core::Word>, Option<String>), String> {
    transcribe::local_by_phrase(model, audio, language, prompt, dtw).map(|t| (t.words, t.language))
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

fn tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let s = app
        .state::<session::State>()
        .settings
        .lock()
        .unwrap()
        .clone();
    let active = s.active_project_name().map(str::to_string);
    let mut items = vec![CheckMenuItem::with_id(
        app,
        "project:none",
        "No project",
        true,
        active.is_none(),
        None::<&str>,
    )?];
    for (i, p) in s.projects.iter().enumerate() {
        items.push(CheckMenuItem::with_id(
            app,
            format!("project:{i}"),
            &p.name,
            true,
            active.as_deref() == Some(p.name.as_str()),
            None::<&str>,
        )?);
    }
    let refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = items
        .iter()
        .map(|i| i as &dyn tauri::menu::IsMenuItem<tauri::Wry>)
        .collect();
    let project = Submenu::with_items(app, "Project", true, &refs)?;
    let remote = CheckMenuItem::with_id(
        app,
        "remote",
        "Agent runs elsewhere",
        true,
        s.remote,
        None::<&str>,
    )?;
    let close_link = MenuItem::with_id(
        app,
        "close_link",
        "Close the private link",
        transport::tunnel::is_open(),
        None::<&str>,
    )?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Vibe Review", true, None::<&str>)?;
    Menu::with_items(app, &[&project, &remote, &close_link, &settings, &quit])
}

/// Rebuilds the tray menu (projects list or active project changed).
pub(crate) fn refresh_tray(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), tray_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

fn pick_project(app: &AppHandle, id: &str) {
    let state = app.state::<session::State>();
    let saved = {
        let mut s = state.settings.lock().unwrap();
        s.active_project = id
            .parse::<usize>()
            .ok()
            .and_then(|i| s.projects.get(i))
            .map(|p| p.name.clone());
        log(
            app,
            format!("Project: {}", s.active_project.as_deref().unwrap_or("none")),
        );
        s.clone()
    };
    let _ = settings::save(app, &saved);
    refresh_tray(app);
    let _ = app.emit("vr://settings-changed", ());
}

fn toggle_remote(app: &AppHandle) {
    let saved = {
        let state = app.state::<session::State>();
        let mut s = state.settings.lock().unwrap();
        s.remote = !s.remote;
        log(
            app,
            format!(
                "Agent runs elsewhere: {}",
                if s.remote { "on" } else { "off" }
            ),
        );
        s.clone()
    };
    let _ = settings::save(app, &saved);
    refresh_tray(app);
    let _ = app.emit("vr://settings-changed", ());
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().cloned().expect("app icon"))
        .tooltip("Vibe Review")
        .menu(&tray_menu(app)?)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "settings" => show_settings(app),
            "quit" => {
                transport::tunnel::close();
                app.exit(0)
            }
            "remote" => toggle_remote(app),
            "close_link" => {
                if transport::tunnel::close() {
                    log(app, "Private link closed");
                }
                refresh_tray(app);
            }
            id => {
                if let Some(project) = id.strip_prefix("project:") {
                    pick_project(app, project);
                }
            }
        })
        .build(app)?;
    Ok(())
}

/// Small borderless, transparent, always-on-top window that never takes focus
/// (clicks only over its content, see `pill.rs`), centred at the top of the primary screen.
fn build_pill(app: &AppHandle) -> tauri::Result<()> {
    const W: f64 = pill::WIDTH;
    let h = pill::initial_height(app);
    let window = WebviewWindowBuilder::new(app, "pill", WebviewUrl::App("pill.html".into()))
        .title("Vibe Review")
        .inner_size(W, h)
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

/// True on key press. Also stops Windows from treating the hotkey's modifiers
/// as a shortcut of their own: the hotkey's letter never reaches Windows, so on
/// release it sees a bare Alt+Shift (switch keyboard language) or a bare Alt
/// (open the menu bar). A dummy unassigned key (0xE8, as AutoHotkey does) in
/// between breaks that.
fn pressed(event: &tauri_plugin_global_shortcut::ShortcutEvent) -> bool {
    let down = event.state() == ShortcutState::Pressed;
    if down {
        mask_modifiers();
    }
    down
}

#[cfg(windows)]
fn mask_modifiers() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    };
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0xE8,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [key(0), key(KEYEVENTF_KEYUP)];
    // SAFETY: two well-formed keyboard inputs.
    unsafe {
        SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(not(windows))]
fn mask_modifiers() {}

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

    mouse::configure(app, s.mouse_x1, s.mouse_x2);
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    gs.on_shortcut(record, |app, _, event| {
        if pressed(&event) {
            session::toggle(app);
        }
    })
    .map_err(|e| format!("Hotkey {}: {e}", s.hotkey_record))?;
    gs.on_shortcut(capture, |app, _, event| {
        if pressed(&event) {
            session::take_capture(app);
        }
    })
    .map_err(|e| format!("Hotkey {}: {e}", s.hotkey_capture))?;
    let push_to_talk = s.push_to_talk;
    gs.on_shortcut(pause, move |app, _, event| {
        let _ = pressed(&event); // mask the modifiers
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
        if pressed(&event) {
            overlay::start(app, overlay::FreezeMode::Draw);
        }
    })
    .map_err(|e| format!("Hotkey {}: {e}", s.hotkey_freeze))?;
    gs.on_shortcut(region, |app, _, event| {
        if pressed(&event) {
            overlay::start(app, overlay::FreezeMode::Region);
        }
    })
    .map_err(|e| format!("Hotkey {}: {e}", s.hotkey_region))?;
    gs.on_shortcut(replay_key, |app, _, event| {
        if pressed(&event) {
            replay::save(app);
        }
    })
    .map_err(|e| format!("Hotkey {}: {e}", s.hotkey_replay))?;
    gs.on_shortcut(note_key, |app, _, event| {
        if pressed(&event) {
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
    settings::save(&app, &new)?;
    refresh_tray(&app);
    Ok(())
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
            note::cancel_note,
            preview::preview_load,
            preview::preview_image,
            preview::preview_send,
            preview::preview_discard,
            pill::pill_info,
            pill::set_pill_expanded,
            pill::pill_hit_box,
            history::list_reviews,
            history::resend_review,
            history::open_review_folder,
            history::export_review,
            history::delete_review,
            history::import_review,
            skill::install_skill
        ])
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(session::State::default())
        .setup(|app| {
            let handle = app.handle();
            *app.state::<session::State>().settings.lock().unwrap() = settings::load(handle);
            build_tray(handle)?;
            build_pill(handle)?;
            pill::watch_mouse(handle);
            if let Err(e) = register_hotkeys(handle) {
                log(handle, e);
                show_settings(handle);
            }
            log(handle, "Vibe Review started");
            transport::start_cleanup(handle);
            if overlay::selftest_enabled() {
                selftest::run(handle.clone());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the settings only hides them: the app lives in the tray.
            // Other windows (preview, overlay, note) really close.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "settings" {
                    api.prevent_close();
                    let _ = window.hide();
                }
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
