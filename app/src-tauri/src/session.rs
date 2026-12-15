//! A review session: Idle → Recording → Processing → back to Idle.
//!
//! One `Instant` (the session clock) stamps every event; the transcript's word
//! timings use the same origin because the WAV starts at the same moment.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;
use vr_core::bundle::{capture_id, write_bundle, CaptureKind, Event, Meta, BUNDLE_VERSION};

use crate::{
    audio::{Level, Recorder},
    capture, log,
    settings::Settings,
    transcribe,
};

pub struct Active {
    id: String,
    dir: PathBuf,
    created: String,
    started: Instant,
    recorder: Recorder,
    /// Filled by capture threads, which may finish after the session stopped.
    events: Arc<Mutex<Vec<Event>>>,
    pending: Arc<AtomicUsize>,
    captures: usize,
}

#[derive(Default)]
pub struct State {
    active: Mutex<Option<Active>>,
    processing: Mutex<bool>,
    pub level: Level,
    pub settings: Mutex<Settings>,
}

/// What the pill shows.
#[derive(Clone, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PillState {
    Recording {
        elapsed: f64,
        captures: usize,
        level: f32,
    },
    Captured {
        captures: usize,
    },
    Processing {
        message: String,
    },
    Ready {
        message: String,
    },
    Error {
        message: String,
    },
    Hidden,
}

pub fn pill(app: &AppHandle, state: PillState) {
    set_pill_visible(app, !matches!(state, PillState::Hidden));
    let _ = app.emit("vr://pill", state);
}

/// Shows or hides the pill **without ever taking focus** from the app under review.
pub fn set_pill_visible(app: &AppHandle, visible: bool) {
    let Some(w) = app.get_webview_window("pill") else {
        return;
    };
    if w.is_visible().unwrap_or(false) == visible {
        return;
    }
    if !visible {
        let _ = w.hide();
        return;
    }
    #[cfg(windows)]
    if let Ok(hwnd) = w.hwnd() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
        // SAFETY: valid window handle owned by this process.
        unsafe { ShowWindow(hwnd.0 as _, SW_SHOWNOACTIVATE) };
        return;
    }
    let _ = w.show();
}

fn reviews_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let base = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    Ok(base.join("reviews"))
}

/// Start/stop hotkey.
pub fn toggle(app: &AppHandle) {
    let state = app.state::<State>();
    if *state.processing.lock().unwrap() {
        log(app, "Still processing the previous review");
        return;
    }
    let active = state.active.lock().unwrap().take();
    match active {
        None => {
            if let Err(e) = start(app) {
                log(app, format!("Could not start: {e}"));
                pill(app, PillState::Error { message: e });
            }
        }
        Some(active) => {
            *state.processing.lock().unwrap() = true;
            let app = app.clone();
            std::thread::spawn(move || {
                let result = finish(&app, active);
                *app.state::<State>().processing.lock().unwrap() = false;
                match result {
                    Ok(command) => {
                        log(&app, format!("Review ready: {command}"));
                        pill(
                            &app,
                            PillState::Ready {
                                message: "Review ready — paste it in your agent".into(),
                            },
                        );
                        std::thread::sleep(Duration::from_secs(4));
                        if app.state::<State>().active.lock().unwrap().is_none() {
                            pill(&app, PillState::Hidden);
                        }
                    }
                    Err(e) => {
                        log(&app, format!("Review failed: {e}"));
                        pill(&app, PillState::Error { message: e });
                    }
                }
            });
        }
    }
}

fn start(app: &AppHandle) -> Result<(), String> {
    let now = chrono::Local::now();
    let id = format!(
        "{}_{:04x}",
        now.format("%Y-%m-%dT%H-%M-%S"),
        now.timestamp_subsec_micros() & 0xffff
    );
    let dir = reviews_dir(app)?.join(&id);
    std::fs::create_dir_all(dir.join("captures")).map_err(|e| e.to_string())?;

    let state = app.state::<State>();
    let started = Instant::now();
    let recorder = Recorder::start(&dir.join("audio.wav"), state.level.clone())?;
    *state.active.lock().unwrap() = Some(Active {
        id: id.clone(),
        dir,
        created: now.format("%Y-%m-%d %H:%M").to_string(),
        started,
        recorder,
        events: Arc::default(),
        pending: Arc::default(),
        captures: 0,
    });
    log(app, format!("Recording review {id}"));

    // Pill ticker while recording.
    let app = app.clone();
    std::thread::spawn(move || loop {
        let state = app.state::<State>();
        let snapshot = state
            .active
            .lock()
            .unwrap()
            .as_ref()
            .filter(|a| a.started == started)
            .map(|a| (a.started.elapsed().as_secs_f64(), a.captures));
        let Some((elapsed, captures)) = snapshot else {
            break;
        };
        pill(
            &app,
            PillState::Recording {
                elapsed,
                captures,
                level: state.level.get(),
            },
        );
        std::thread::sleep(Duration::from_millis(100));
    });
    Ok(())
}

/// Screenshot hotkey.
pub fn take_capture(app: &AppHandle) {
    let state = app.state::<State>();
    let mode = state.settings.lock().unwrap().capture_mode;
    let (n, t, dir, events, pending) = {
        let mut guard = state.active.lock().unwrap();
        let Some(active) = guard.as_mut() else {
            log(app, "Screenshot ignored: no review in progress");
            return;
        };
        active.captures += 1;
        active.pending.fetch_add(1, Ordering::SeqCst);
        (
            active.captures,
            active.started.elapsed().as_secs_f64(),
            active.dir.clone(),
            active.events.clone(),
            active.pending.clone(),
        )
    };
    let id = capture_id(n);
    let file = format!("captures/{id}.png");
    let path = dir.join(&file);
    pill(app, PillState::Captured { captures: n });

    let app = app.clone();
    std::thread::spawn(move || {
        // Keep the pill out of full-screen captures.
        let hide_pill = mode == capture::CaptureMode::FullScreen;
        if hide_pill {
            set_pill_visible(&app, false);
            std::thread::sleep(Duration::from_millis(60));
        }
        let result = capture::capture(mode, &path);
        if hide_pill {
            set_pill_visible(&app, true);
        }
        match result {
            Ok(c) => {
                log(
                    &app,
                    format!(
                        "{id} at {t:.2}s — {} {:?} cursor {:?}",
                        c.context.app.as_deref().unwrap_or("screen"),
                        c.context.size,
                        c.cursor.map(|p| (p.x, p.y))
                    ),
                );
                let event = Event::Capture {
                    id,
                    t,
                    file,
                    raw_file: None,
                    kind: match mode {
                        capture::CaptureMode::ActiveWindow if c.context.app.is_some() => {
                            CaptureKind::Window
                        }
                        _ => CaptureKind::Screen,
                    },
                    cursor: c.cursor,
                    context: c.context,
                };
                events.lock().unwrap().push(event);
            }
            Err(e) => log(&app, format!("{id}: {e}")),
        }
        pending.fetch_sub(1, Ordering::SeqCst);
    });
}

/// Stops recording, transcribes, writes the bundle and copies the command.
fn finish(app: &AppHandle, active: Active) -> Result<String, String> {
    let duration = active.started.elapsed().as_secs_f64();
    let recording = active.recorder.stop()?;
    // Let in-flight captures land.
    let deadline = Instant::now() + Duration::from_secs(5);
    while active.pending.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }

    pill(
        app,
        PillState::Processing {
            message: "Transcribing…".into(),
        },
    );
    let settings = app.state::<State>().settings.lock().unwrap().clone();
    let transcript = transcribe::run(app, &recording, &settings)?;

    let mut events = std::mem::take(&mut *active.events.lock().unwrap());
    events.sort_by(|a, b| a.t().total_cmp(&b.t()));
    let meta = Meta {
        version: BUNDLE_VERSION,
        id: active.id,
        created: active.created,
        duration_s: duration,
        language: transcript.language,
        transcriber: transcript.engine,
        events,
        words: transcript.words,
    };
    write_bundle(&active.dir, &meta).map_err(|e| e.to_string())?;
    if !settings.keep_audio {
        let _ = std::fs::remove_file(&recording.path);
    }

    let command = format!("/vibe-review {}", active.dir.display());
    app.clipboard()
        .write_text(command.clone())
        .map_err(|e| format!("Clipboard: {e}"))?;
    Ok(command)
}
