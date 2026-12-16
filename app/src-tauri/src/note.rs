//! Text note (SPEC CAP-11): type a remark instead of saying it.
//! The note is stamped at the moment the hotkey is pressed, not when it is sent.

use std::sync::{atomic::Ordering, Arc, Mutex};

use tauri::{AppHandle, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder};
use vr_core::bundle::Event;

use crate::{log, session::State};

const LABEL: &str = "note";

pub struct PendingNote {
    t: f64,
    events: Arc<Mutex<Vec<Event>>>,
    pending: Arc<std::sync::atomic::AtomicUsize>,
    /// Window to give the focus back to.
    previous: isize,
}

#[cfg(windows)]
fn foreground() -> isize {
    // SAFETY: no arguments, returns a handle or null.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as isize }
}
#[cfg(not(windows))]
fn foreground() -> isize {
    0
}

#[cfg(windows)]
fn restore_focus(hwnd: isize) {
    if hwnd != 0 {
        // SAFETY: the handle may be stale; SetForegroundWindow then just fails.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow(hwnd as _) };
    }
}
#[cfg(not(windows))]
fn restore_focus(_: isize) {}

/// Note hotkey.
pub fn open(app: &AppHandle) {
    let state = app.state::<State>();
    if app.get_webview_window(LABEL).is_some() {
        return;
    }
    let reserved = state.active.lock().unwrap().as_ref().map(|a| {
        a.pending.fetch_add(1, Ordering::SeqCst);
        (a.clock.elapsed(), a.events.clone(), a.pending.clone())
    });
    let Some((t, events, pending)) = reserved else {
        log(app, "Note ignored: no review in progress");
        return;
    };
    *state.note.lock().unwrap() = Some(PendingNote {
        t,
        events,
        pending,
        previous: foreground(),
    });
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = build(&app) {
            log(&app, format!("Note window: {e}"));
            finish(&app, None);
        }
    });
}

fn build(app: &AppHandle) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("note.html".into()))
        .title("Vibe Review — Note")
        .inner_size(460.0, 64.0)
        .decorations(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .transparent(true)
        .shadow(false)
        .center()
        .build()?;
    let _ = window.set_min_size(Some(LogicalSize::new(460.0, 64.0)));
    window.set_focus()?;
    Ok(())
}

pub(crate) fn finish(app: &AppHandle, text: Option<String>) {
    let note = app.state::<State>().note.lock().unwrap().take();
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
    let Some(note) = note else {
        return;
    };
    if let Some(text) = text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
        log(app, format!("Note at {:.2}s: {text}", note.t));
        note.events
            .lock()
            .unwrap()
            .push(Event::Note { t: note.t, text });
        crate::session::notice(app, "Note saved");
    }
    note.pending.fetch_sub(1, Ordering::SeqCst);
    restore_focus(note.previous);
}

#[tauri::command]
pub async fn save_note(app: AppHandle, text: String) {
    finish(&app, Some(text));
}

#[tauri::command]
pub async fn cancel_note(app: AppHandle) {
    finish(&app, None);
}
