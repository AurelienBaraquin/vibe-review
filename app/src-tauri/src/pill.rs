//! The floating pill: shortcut list under it, and mouse handling. The pill never
//! takes focus; it only accepts clicks while the mouse is over it, so the rest of
//! its transparent window never blocks the app under review.

use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, LogicalSize, Manager};

use crate::session::State;

pub const WIDTH: f64 = 300.0;
const HEIGHT: f64 = 44.0;
const EXPANDED_HEIGHT: f64 = 250.0;

#[derive(Serialize)]
pub struct Shortcut {
    keys: String,
    action: &'static str,
}

#[derive(Serialize)]
pub struct PillInfo {
    expanded: bool,
    shortcuts: Vec<Shortcut>,
}

fn height(expanded: bool) -> f64 {
    if expanded {
        EXPANDED_HEIGHT
    } else {
        HEIGHT
    }
}

pub fn initial_height(app: &AppHandle) -> f64 {
    height(app.state::<State>().settings.lock().unwrap().pill_shortcuts)
}

#[tauri::command]
pub fn pill_info(app: AppHandle) -> PillInfo {
    let s = app.state::<State>().settings.lock().unwrap().clone();
    let pause = if s.push_to_talk {
        "Hold to talk"
    } else {
        "Pause / resume"
    };
    let shortcuts = [
        (s.hotkey_record, "Stop the review"),
        (s.hotkey_capture, "Screenshot"),
        (s.hotkey_freeze, "Freeze & draw"),
        (s.hotkey_region, "Screenshot of an area"),
        (s.hotkey_replay, "Replay (last seconds)"),
        (s.hotkey_note, "Typed note"),
        (s.hotkey_pause, pause),
    ]
    .into_iter()
    .map(|(keys, action)| Shortcut { keys, action })
    .collect();
    PillInfo {
        expanded: s.pill_shortcuts,
        shortcuts,
    }
}

/// Shows or hides the shortcut list; remembered in the settings.
#[tauri::command]
pub fn set_pill_expanded(app: AppHandle, expanded: bool) -> Result<(), String> {
    let saved = {
        let state = app.state::<State>();
        let mut s = state.settings.lock().unwrap();
        s.pill_shortcuts = expanded;
        s.clone()
    };
    if let Some(w) = app.get_webview_window("pill") {
        let _ = w.set_size(LogicalSize::new(WIDTH, height(expanded)));
    }
    crate::settings::save(&app, &saved)
}

/// Lets the pill take clicks only while the mouse is over its content box,
/// reported by the page (`pill_hit_box`, logical pixels inside the window).
pub fn watch_mouse(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut accepting = false;
        loop {
            std::thread::sleep(Duration::from_millis(60));
            let Some(w) = app.get_webview_window("pill") else {
                continue;
            };
            let over = w.is_visible().unwrap_or(false)
                && match (
                    crate::capture::cursor_position(),
                    w.inner_position(),
                    w.scale_factor(),
                ) {
                    (Some((x, y)), Ok(pos), Ok(scale)) => {
                        let [bx, by, bw, bh] = *app.state::<State>().pill_box.lock().unwrap();
                        let lx = (x - pos.x) as f64 / scale;
                        let ly = (y - pos.y) as f64 / scale;
                        lx >= bx && lx <= bx + bw && ly >= by && ly <= by + bh
                    }
                    _ => false,
                };
            if over != accepting {
                accepting = over;
                let _ = w.set_ignore_cursor_events(!over);
            }
        }
    });
}

/// The page reports where its visible content is.
#[tauri::command]
pub fn pill_hit_box(app: AppHandle, x: f64, y: f64, w: f64, h: f64) {
    *app.state::<State>().pill_box.lock().unwrap() = [x, y, w, h];
}
