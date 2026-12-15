//! Mouse side buttons as hotkeys (SPEC CAP-12). The global-shortcut plugin has
//! no mouse support, so a low-level mouse hook (`WH_MOUSE_LL`) watches the two
//! side buttons (XBUTTON1 "back", XBUTTON2 "forward"). An assigned button is
//! swallowed (the browser does not go back); an unassigned one passes through.

use std::sync::{
    atomic::{AtomicU8, Ordering},
    OnceLock,
};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::{note, overlay, replay, session};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseAction {
    #[default]
    None,
    Record,
    Screenshot,
    Freeze,
    Region,
    Replay,
    Note,
    /// Pause key: toggle, or hold to talk in push-to-talk mode.
    Pause,
}

impl MouseAction {
    fn to_u8(self) -> u8 {
        self as u8
    }

    fn from_u8(v: u8) -> Self {
        use MouseAction::*;
        [
            None, Record, Screenshot, Freeze, Region, Replay, Note, Pause,
        ]
        .get(v as usize)
        .copied()
        .unwrap_or(None)
    }
}

/// Action of XBUTTON1 and XBUTTON2, read by the hook without locking.
static ACTIONS: [AtomicU8; 2] = [AtomicU8::new(0), AtomicU8::new(0)];
static APP: OnceLock<AppHandle> = OnceLock::new();

/// Runs an action; `pressed` is false on button release (only push-to-talk cares).
pub fn dispatch(app: &AppHandle, action: MouseAction, pressed: bool) {
    let push_to_talk = {
        use tauri::Manager;
        app.state::<session::State>()
            .settings
            .lock()
            .unwrap()
            .push_to_talk
    };
    match (action, pressed) {
        (MouseAction::Pause, _) if push_to_talk => session::set_paused(app, !pressed),
        (_, false) | (MouseAction::None, _) => {}
        (MouseAction::Record, true) => session::toggle(app),
        (MouseAction::Screenshot, true) => session::take_capture(app),
        (MouseAction::Freeze, true) => overlay::start(app, overlay::FreezeMode::Draw),
        (MouseAction::Region, true) => overlay::start(app, overlay::FreezeMode::Region),
        (MouseAction::Replay, true) => replay::save(app),
        (MouseAction::Note, true) => note::open(app),
        (MouseAction::Pause, true) => session::toggle_pause(app),
    }
}

/// Applies the settings; installs the hook the first time a button is assigned.
pub fn configure(app: &AppHandle, x1: MouseAction, x2: MouseAction) {
    ACTIONS[0].store(x1.to_u8(), Ordering::SeqCst);
    ACTIONS[1].store(x2.to_u8(), Ordering::SeqCst);
    if (x1 != MouseAction::None || x2 != MouseAction::None) && APP.set(app.clone()).is_ok() {
        install();
    }
}

#[cfg(windows)]
fn install() {
    use windows_sys::Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
            MSG, MSLLHOOKSTRUCT, WH_MOUSE_LL, WM_XBUTTONDOWN, WM_XBUTTONUP,
        },
    };

    unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let msg = wparam as u32;
        if code >= 0 && (msg == WM_XBUTTONDOWN || msg == WM_XBUTTONUP) {
            // SAFETY: for WH_MOUSE_LL, lparam points to an MSLLHOOKSTRUCT.
            let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
            let button = (info.mouseData >> 16) as usize; // 1 = XBUTTON1, 2 = XBUTTON2
            if let Some(slot) = button.checked_sub(1).and_then(|i| ACTIONS.get(i)) {
                let action = MouseAction::from_u8(slot.load(Ordering::SeqCst));
                if action != MouseAction::None {
                    if let Some(app) = APP.get() {
                        let app = app.clone();
                        let pressed = msg == WM_XBUTTONDOWN;
                        // Low-level hooks must return fast: act on another thread.
                        std::thread::spawn(move || dispatch(&app, action, pressed));
                    }
                    return 1; // swallow: the button is ours now
                }
            }
        }
        // SAFETY: forwarding to the next hook as required.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }

    std::thread::spawn(|| {
        // SAFETY: standard hook installation; the message loop below keeps it alive.
        unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let handle = SetWindowsHookExW(WH_MOUSE_LL, Some(hook), module, 0);
            if handle.is_null() {
                eprintln!("[vibe-review] mouse hook failed");
                return;
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    });
}

#[cfg(not(windows))]
fn install() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_round_trip_through_u8() {
        use MouseAction::*;
        for a in [
            None, Record, Screenshot, Freeze, Region, Replay, Note, Pause,
        ] {
            assert_eq!(MouseAction::from_u8(a.to_u8()), a);
        }
        assert_eq!(MouseAction::from_u8(200), None);
    }
}
