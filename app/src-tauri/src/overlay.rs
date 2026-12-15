//! Freeze & draw (SPEC ANN-01..05) and region capture (CAP-07).
//!
//! The screen under the cursor is frozen in memory and shown in a borderless
//! window that covers that screen. The mic keeps recording. The overlay page
//! (`app/overlay.html`) draws, asks Rust for the session time at each stroke,
//! then sends back the images and the annotations.

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use image::RgbaImage;
use serde::{Deserialize, Serialize};
use tauri::{
    ipc::{InvokeBody, Request, Response},
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};
use vr_core::bundle::{capture_id, CaptureContext, CaptureKind, Event, Point, Tool};

use crate::{
    capture, log,
    session::{pill, set_pill_visible, PillState, State},
};

const LABEL: &str = "overlay";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FreezeMode {
    Draw,
    Region,
}

pub struct Freeze {
    mode: FreezeMode,
    /// Session time of the freeze: the capture marker goes here.
    t: f64,
    image: RgbaImage,
    cursor: Option<Point>,
    context: CaptureContext,
    dir: PathBuf,
    events: Arc<Mutex<Vec<Event>>>,
    pending: Arc<AtomicUsize>,
    captures: Arc<AtomicUsize>,
    /// PNGs rendered by the overlay page.
    annotated_png: Option<Vec<u8>>,
    raw_png: Option<Vec<u8>>,
}

/// Freeze hotkey. A second press while frozen means "done".
pub fn start(app: &AppHandle, mode: FreezeMode) {
    let state = app.state::<State>();
    if state.freezing.swap(true, Ordering::SeqCst) {
        request_done(app);
        return;
    }
    let reserved = state.active.lock().unwrap().as_ref().map(|a| {
        a.pending.fetch_add(1, Ordering::SeqCst);
        (
            a.clock.elapsed(),
            a.dir.clone(),
            a.events.clone(),
            a.pending.clone(),
            a.captures.clone(),
        )
    });
    let Some((t, dir, events, pending, captures)) = reserved else {
        state.freezing.store(false, Ordering::SeqCst);
        log(app, "Freeze ignored: no review in progress");
        return;
    };

    // Window creation from the hotkey callback can deadlock on Windows: use a thread.
    let app = app.clone();
    std::thread::spawn(move || {
        set_pill_visible(&app, false);
        // Let the compositor drop the pill from the screen image.
        std::thread::sleep(Duration::from_millis(120));
        let frozen = match capture::freeze_screen() {
            Ok(f) => f,
            Err(e) => {
                log(&app, format!("Freeze failed: {e}"));
                pending.fetch_sub(1, Ordering::SeqCst);
                app.state::<State>().freezing.store(false, Ordering::SeqCst);
                return;
            }
        };
        let (position, size) = (frozen.position, frozen.size);
        *app.state::<State>().freeze.lock().unwrap() = Some(Freeze {
            mode,
            t,
            image: frozen.image,
            cursor: frozen.cursor,
            context: frozen.context,
            dir,
            events,
            pending: pending.clone(),
            captures,
            annotated_png: None,
            raw_png: None,
        });
        if let Err(e) = open_window(&app, position, size) {
            log(&app, format!("Overlay window: {e}"));
            *app.state::<State>().freeze.lock().unwrap() = None;
            pending.fetch_sub(1, Ordering::SeqCst);
            app.state::<State>().freezing.store(false, Ordering::SeqCst);
            return;
        }
        log(&app, format!("Screen frozen at {t:.2}s ({mode:?})"));
    });
}

fn open_window(app: &AppHandle, (x, y): (i32, i32), (w, h): (u32, u32)) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("overlay.html".into()))
        .title("Vibe Review — Draw")
        .decorations(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .shadow(false)
        .visible(false)
        .build()?;
    window.set_position(PhysicalPosition::new(x, y))?;
    window.set_size(PhysicalSize::new(w, h))?;
    window.show()?;
    window.set_focus()?;
    Ok(())
}

/// Asks the overlay page to finish (hotkey pressed again, or the review stops).
pub fn request_done(app: &AppHandle) {
    if app.get_webview_window(LABEL).is_some() {
        let _ = app.emit_to(LABEL, "vr://overlay-done", ());
    }
}

fn close(app: &AppHandle, freeze: &Freeze) {
    freeze.pending.fetch_sub(1, Ordering::SeqCst);
    app.state::<State>().freezing.store(false, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
}

#[derive(Serialize)]
pub struct FreezeInfo {
    mode: FreezeMode,
    width: u32,
    height: u32,
    scale: f64,
    /// Dev self-test (`VR_SELFTEST=1`, debug builds): the page draws by itself.
    selftest: bool,
}

pub fn selftest_enabled() -> bool {
    cfg!(debug_assertions) && std::env::var("VR_SELFTEST").is_ok()
}

#[tauri::command]
pub fn freeze_info(state: tauri::State<State>) -> Result<FreezeInfo, String> {
    let guard = state.freeze.lock().unwrap();
    let f = guard.as_ref().ok_or("No frozen screen")?;
    Ok(FreezeInfo {
        mode: f.mode,
        width: f.image.width(),
        height: f.image.height(),
        scale: f.context.scale,
        selftest: selftest_enabled(),
    })
}

/// The frozen image as raw RGBA bytes (fast: no PNG encoding).
#[tauri::command]
pub fn freeze_pixels(state: tauri::State<State>) -> Result<Response, String> {
    let guard = state.freeze.lock().unwrap();
    let f = guard.as_ref().ok_or("No frozen screen")?;
    Ok(Response::new(f.image.as_raw().clone()))
}

/// Session time now (the clock keeps running while frozen).
#[tauri::command]
pub fn annotation_time(state: tauri::State<State>) -> Result<f64, String> {
    let guard = state.active.lock().unwrap();
    let a = guard.as_ref().ok_or("No review in progress")?;
    Ok(a.clock.elapsed())
}

/// Receives a PNG rendered by the overlay; header `x-kind`: `annotated` or `raw`.
#[tauri::command]
pub fn save_freeze_png(request: Request<'_>, state: tauri::State<State>) -> Result<(), String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Expected PNG bytes".into());
    };
    let kind = request
        .headers()
        .get("x-kind")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("annotated");
    let mut guard = state.freeze.lock().unwrap();
    let f = guard.as_mut().ok_or("No frozen screen")?;
    match kind {
        "raw" => f.raw_png = Some(bytes.clone()),
        _ => f.annotated_png = Some(bytes.clone()),
    }
    Ok(())
}

/// One stroke as sent by the overlay, in capture pixels.
#[derive(Deserialize)]
pub struct AnnotationIn {
    n: usize,
    t: f64,
    tool: Tool,
    color: String,
    bbox: [i32; 4],
    path: Option<Vec<Point>>,
    text: Option<String>,
}

fn write_png(
    path: &std::path::Path,
    png: Option<Vec<u8>>,
    fallback: &RgbaImage,
) -> Result<(), String> {
    match png {
        Some(bytes) => std::fs::write(path, bytes).map_err(|e| e.to_string()),
        None => fallback.save(path).map_err(|e| e.to_string()),
    }
}

#[tauri::command]
pub async fn finish_freeze(app: AppHandle, annotations: Vec<AnnotationIn>) -> Result<(), String> {
    let freeze = app
        .state::<State>()
        .freeze
        .lock()
        .unwrap()
        .take()
        .ok_or("No frozen screen")?;
    let result = (|| {
        let n = freeze.captures.fetch_add(1, Ordering::SeqCst) + 1;
        let id = capture_id(n);
        let file = format!("captures/{id}.png");
        let raw_file = format!("captures/{id}.raw.png");
        let has_drawings = !annotations.is_empty() || freeze.annotated_png.is_some();
        write_png(
            &freeze.dir.join(&file),
            freeze.annotated_png.clone(),
            &freeze.image,
        )?;
        if has_drawings {
            // Same image with blur applied but without drawings.
            write_png(
                &freeze.dir.join(&raw_file),
                freeze.raw_png.clone(),
                &freeze.image,
            )?;
        }
        let mut events = freeze.events.lock().unwrap();
        events.push(Event::Capture {
            id: id.clone(),
            t: freeze.t,
            file,
            raw_file: has_drawings.then_some(raw_file),
            kind: CaptureKind::Freeze,
            cursor: freeze.cursor,
            context: freeze.context.clone(),
        });
        for a in &annotations {
            events.push(Event::Annotation {
                capture: id.clone(),
                n: a.n,
                t: a.t,
                tool: a.tool,
                color: a.color.clone(),
                bbox: a.bbox,
                path: a.path.clone(),
                text: a.text.clone(),
            });
        }
        log(
            &app,
            format!(
                "{id} frozen at {:.2}s with {} annotation(s)",
                freeze.t,
                annotations.len()
            ),
        );
        Ok::<usize, String>(n)
    })();
    close(&app, &freeze);
    let n = result?;
    pill(&app, PillState::Captured { captures: n });
    Ok(())
}

/// Region capture: `rect` = x, y, width, height in capture pixels.
#[tauri::command]
pub async fn finish_region(app: AppHandle, rect: [u32; 4]) -> Result<(), String> {
    let freeze = app
        .state::<State>()
        .freeze
        .lock()
        .unwrap()
        .take()
        .ok_or("No frozen screen")?;
    let result = (|| {
        let (iw, ih) = freeze.image.dimensions();
        let [x, y, w, h] = rect;
        let (x, y) = (x.min(iw - 1), y.min(ih - 1));
        let (w, h) = (w.clamp(1, iw - x), h.clamp(1, ih - y));
        let cropped = image::imageops::crop_imm(&freeze.image, x, y, w, h).to_image();
        let n = freeze.captures.fetch_add(1, Ordering::SeqCst) + 1;
        let id = capture_id(n);
        let file = format!("captures/{id}.png");
        cropped
            .save(freeze.dir.join(&file))
            .map_err(|e| e.to_string())?;
        let cursor = freeze.cursor.and_then(|p| {
            let (px, py) = (p.x - x as i32, p.y - y as i32);
            (px >= 0 && py >= 0 && px < w as i32 && py < h as i32).then_some(Point { x: px, y: py })
        });
        let mut context = freeze.context.clone();
        context.size = [w, h];
        freeze.events.lock().unwrap().push(Event::Capture {
            id: id.clone(),
            t: freeze.t,
            file,
            raw_file: None,
            kind: CaptureKind::Region,
            cursor,
            context,
        });
        log(&app, format!("{id} region {w}x{h} at {:.2}s", freeze.t));
        Ok::<usize, String>(n)
    })();
    close(&app, &freeze);
    let n = result?;
    pill(&app, PillState::Captured { captures: n });
    Ok(())
}

#[tauri::command]
pub async fn cancel_freeze(app: AppHandle) -> Result<(), String> {
    let freeze = app.state::<State>().freeze.lock().unwrap().take();
    if let Some(freeze) = freeze {
        close(&app, &freeze);
        log(&app, "Freeze cancelled");
    }
    Ok(())
}
