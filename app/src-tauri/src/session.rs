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
    capture,
    clock::SessionClock,
    log,
    settings::Settings,
    transcribe,
};

pub struct Active {
    id: String,
    pub(crate) dir: PathBuf,
    created: String,
    pub(crate) clock: SessionClock,
    recorder: Recorder,
    /// Transcribes phrase by phrase during the review (local engine).
    live: Option<crate::live::Live>,
    /// Filled by capture threads, which may finish after the session stopped.
    pub(crate) events: Arc<Mutex<Vec<Event>>>,
    /// Captures still being written; `finish` waits for them.
    pub(crate) pending: Arc<AtomicUsize>,
    /// Number of captures so far (shared: a freeze may finish after stop).
    pub(crate) captures: Arc<AtomicUsize>,
    pub(crate) replays: Arc<AtomicUsize>,
    /// Recent screen samples for the replay hotkey (`None` when turned off).
    pub(crate) replay_buffer: Option<crate::replay::Buffer>,
}

#[derive(Default)]
pub struct State {
    pub(crate) active: Mutex<Option<Active>>,
    processing: Mutex<bool>,
    pub level: Level,
    pub settings: Mutex<Settings>,
    /// The frozen screen being drawn on, if any (freeze & draw / region).
    pub(crate) freeze: Mutex<Option<crate::overlay::Freeze>>,
    /// True from the freeze hotkey until the overlay closes: keeps the pill hidden.
    pub(crate) freezing: std::sync::atomic::AtomicBool,
    /// Screenshots being taken: the pill ticker must not show the pill meanwhile.
    capturing: AtomicUsize,
    /// Note being typed, stamped at the hotkey press.
    pub(crate) note: Mutex<Option<crate::note::PendingNote>>,
    /// Review shown in the preview window, waiting for "Send".
    pub(crate) preview: Mutex<Option<PathBuf>>,
    /// Visible part of the pill window (x, y, w, h, logical px), for clicks.
    pub(crate) pill_box: Mutex<[f64; 4]>,
}

/// What the pill shows.
#[derive(Clone, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PillState {
    Recording {
        elapsed: f64,
        captures: usize,
        level: f32,
        paused: bool,
        push_to_talk: bool,
    },
    Captured {
        captures: usize,
    },
    /// Short confirmation shown for a moment over the timer ("Replay saved").
    Notice {
        message: String,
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

/// Shows a short confirmation in the pill, during a review only.
pub fn notice(app: &AppHandle, message: impl Into<String>) {
    if app.state::<State>().active.lock().unwrap().is_some() {
        pill(
            app,
            PillState::Notice {
                message: message.into(),
            },
        );
    }
}

pub fn pill(app: &AppHandle, state: PillState) {
    set_pill_visible(app, !matches!(state, PillState::Hidden));
    let _ = app.emit("vr://pill", state);
}

/// Shows or hides the pill **without ever taking focus** from the app under review.
/// On Windows this is synchronous (Win32), so a capture right after a hide never
/// contains the pill.
pub fn set_pill_visible(app: &AppHandle, visible: bool) {
    let Some(w) = app.get_webview_window("pill") else {
        return;
    };
    #[cfg(windows)]
    if let Ok(hwnd) = w.hwnd() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsWindowVisible, ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE,
        };
        let hwnd = hwnd.0 as _;
        // SAFETY: valid window handle owned by this process.
        unsafe {
            if (IsWindowVisible(hwnd) != 0) != visible {
                ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
        return;
    }
    if w.is_visible().unwrap_or(false) != visible {
        let _ = if visible { w.show() } else { w.hide() };
    }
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
            // A freeze in progress is completed with what was drawn so far.
            crate::overlay::request_done(app);
            *state.processing.lock().unwrap() = true;
            let app = app.clone();
            std::thread::spawn(move || {
                let result = finish(&app, active);
                *app.state::<State>().processing.lock().unwrap() = false;
                match result {
                    Ok(Some(command)) => {
                        log(&app, format!("Review ready: {command}"));
                        pill(
                            &app,
                            PillState::Ready {
                                message: "Review ready — paste it in your agent".into(),
                            },
                        );
                        hide_pill_later(&app);
                    }
                    Ok(None) => {
                        // Preview window open: the command is copied on "Send".
                        pill(&app, PillState::Hidden);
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

/// Hides the pill after a few seconds, unless a new review started.
pub fn hide_pill_later(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        if app.state::<State>().active.lock().unwrap().is_none() {
            pill(&app, PillState::Hidden);
        }
    });
}

/// Copies `/vibe-review <dir>` to the clipboard and returns it.
pub fn copy_command(app: &AppHandle, dir: &std::path::Path) -> Result<String, String> {
    let command = format!("/vibe-review {}", dir.display());
    app.clipboard()
        .write_text(command.clone())
        .map_err(|e| format!("Clipboard: {e}"))?;
    Ok(command)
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
    let (push_to_talk, replay_on, live_options) = {
        let s = state.settings.lock().unwrap();
        // Live transcription needs the local model already on disk.
        let model = crate::models::dir(app)
            .map(|d| d.join(&s.model))
            .ok()
            .filter(|p| s.engine == crate::settings::Engine::Local && p.exists());
        let options = model.map(|model| crate::live::Options {
            model,
            input_rate: 0,
            language: s.language.clone(),
            prompt: s.prompt(),
        });
        (s.push_to_talk, s.replay, options)
    };
    let replay_buffer = replay_on.then(crate::replay::Buffer::default);
    let mut live = None;
    let recorder = Recorder::start(&dir.join("audio.wav"), state.level.clone(), |rate| {
        let options = live_options?;
        let l = crate::live::Live::start(crate::live::Options {
            input_rate: rate,
            ..options
        });
        let tx = l.sender();
        live = Some(l);
        Some(tx)
    })?;
    let mut clock = SessionClock::start(Instant::now());
    if push_to_talk {
        clock.pause();
        recorder.set_paused(true);
    }
    let started = clock.started();
    *state.active.lock().unwrap() = Some(Active {
        id: id.clone(),
        dir,
        created: now.format("%Y-%m-%d %H:%M").to_string(),
        clock,
        recorder,
        live,
        events: Arc::default(),
        pending: Arc::default(),
        captures: Arc::default(),
        replays: Arc::default(),
        replay_buffer: replay_buffer.clone(),
    });
    if let Some(buffer) = replay_buffer {
        crate::replay::run_sampler(app.clone(), started, buffer);
    }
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
            .filter(|a| a.clock.started() == started)
            .map(|a| {
                (
                    a.clock.elapsed(),
                    a.captures.load(Ordering::SeqCst),
                    a.clock.is_paused(),
                )
            });
        let Some((elapsed, captures, paused)) = snapshot else {
            break;
        };
        if state.freezing.load(Ordering::SeqCst) || state.capturing.load(Ordering::SeqCst) > 0 {
            // The pill stays hidden over the frozen screen and during screenshots.
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        pill(
            &app,
            PillState::Recording {
                elapsed,
                captures,
                level: state.level.get(),
                paused,
                push_to_talk,
            },
        );
        std::thread::sleep(Duration::from_millis(100));
    });
    Ok(())
}

/// Pause hotkey (toggle mode).
pub fn toggle_pause(app: &AppHandle) {
    let paused = app
        .state::<State>()
        .active
        .lock()
        .unwrap()
        .as_ref()
        .map(|a| a.clock.is_paused());
    if let Some(paused) = paused {
        set_paused(app, !paused);
    }
}

/// Pauses or resumes the review in progress (no-op without one).
pub fn set_paused(app: &AppHandle, paused: bool) {
    let state = app.state::<State>();
    let mut guard = state.active.lock().unwrap();
    let Some(active) = guard.as_mut() else {
        return;
    };
    let changed = if paused {
        active.clock.pause()
    } else {
        active.clock.resume()
    };
    if changed {
        active.recorder.set_paused(paused);
        let t = active.clock.elapsed();
        drop(guard);
        log(
            app,
            format!("{} at {t:.2}s", if paused { "Paused" } else { "Resumed" }),
        );
    }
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
        if state.freezing.load(Ordering::SeqCst) {
            log(app, "Screenshot ignored: the screen is frozen");
            return;
        }
        active.pending.fetch_add(1, Ordering::SeqCst);
        (
            active.captures.fetch_add(1, Ordering::SeqCst) + 1,
            active.clock.elapsed(),
            active.dir.clone(),
            active.events.clone(),
            active.pending.clone(),
        )
    };
    let id = capture_id(n);
    let file = format!("captures/{id}.png");
    let path = dir.join(&file);

    let app = app.clone();
    std::thread::spawn(move || {
        // Keep the pill out of the image (the active-window mode may fall back
        // to the whole screen), then flash it as feedback.
        let state = app.state::<State>();
        state.capturing.fetch_add(1, Ordering::SeqCst);
        set_pill_visible(&app, false);
        std::thread::sleep(Duration::from_millis(120));
        let result = capture::capture(mode, &path);
        state.capturing.fetch_sub(1, Ordering::SeqCst);
        pill(&app, PillState::Captured { captures: n });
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
/// Returns `None` when the preview window takes over (setting).
fn finish(app: &AppHandle, active: Active) -> Result<Option<String>, String> {
    let duration = active.clock.elapsed();
    let recording = active.recorder.stop()?;
    // Let in-flight captures land.
    let deadline = Instant::now() + Duration::from_secs(10);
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
    let live = active.live.map(|live| {
        pill(
            app,
            PillState::Processing {
                message: "Finishing the transcript…".into(),
            },
        );
        live.finish()
    });
    let transcript = match live {
        Some(Ok(transcript)) => transcript,
        Some(Err(e)) => {
            log(
                app,
                format!("Live transcription failed ({e}), transcribing the file"),
            );
            transcribe::run(app, &recording, &settings)?
        }
        None => transcribe::run(app, &recording, &settings)?,
    };

    let mut events = std::mem::take(&mut *active.events.lock().unwrap());
    events.sort_by(|a, b| a.t().total_cmp(&b.t()));
    let meta = Meta {
        version: BUNDLE_VERSION,
        id: active.id,
        created: active.created,
        duration_s: duration,
        language: transcript.language,
        transcriber: transcript.engine,
        project: settings.active_project_name().map(str::to_string),
        edited: false,
        events,
        words: transcript.words,
    };
    write_bundle(&active.dir, &meta).map_err(|e| e.to_string())?;
    if !settings.keep_audio {
        let _ = std::fs::remove_file(&recording.path);
    }

    if settings.preview {
        crate::preview::open(app, active.dir);
        return Ok(None);
    }
    copy_command(app, &active.dir).map(Some)
}
