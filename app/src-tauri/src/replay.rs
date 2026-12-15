//! Replay (SPEC CAP-08): while a review runs, the screen under the cursor is
//! sampled a few times per second into a small in-memory ring buffer. The replay
//! hotkey saves a handful of keyframes of the last seconds, for bugs that only
//! show in motion. Nothing is kept on disk unless the hotkey is pressed.

use std::{
    collections::VecDeque,
    path::Path,
    sync::{atomic::Ordering, Arc, Mutex},
    time::{Duration, Instant},
};

use image::{imageops, RgbImage};
use tauri::{AppHandle, Manager};
use vr_core::bundle::{replay_id, Event};

use crate::{
    capture::cursor_position,
    log,
    session::{pill, PillState, State},
};

/// Seconds kept in memory.
pub const WINDOW_S: f64 = 6.0;
/// Time between two samples.
pub const INTERVAL: Duration = Duration::from_millis(500);
/// Frames written per replay.
pub const KEYFRAMES: usize = 5;
/// Samples are downscaled to this width (enough to see what moved).
const MAX_WIDTH: u32 = 1280;

pub struct Frame {
    /// Session time of the sample.
    pub t: f64,
    pub image: RgbImage,
}

#[derive(Default, Clone)]
pub struct Buffer(Arc<Mutex<VecDeque<Frame>>>);

impl Buffer {
    fn push(&self, frame: Frame) {
        let mut q = self.0.lock().unwrap();
        let t = frame.t;
        q.push_back(frame);
        while q.front().is_some_and(|f| t - f.t > WINDOW_S) {
            q.pop_front();
        }
    }

    /// Up to `n` frames evenly spread over the buffer, oldest first.
    fn keyframes(&self, n: usize) -> Vec<(f64, RgbImage)> {
        let q = self.0.lock().unwrap();
        pick_evenly(q.len(), n)
            .into_iter()
            .map(|i| (q[i].t, q[i].image.clone()))
            .collect()
    }
}

/// Indices of `n` items evenly spread over `len`, always including the last one.
pub fn pick_evenly(len: usize, n: usize) -> Vec<usize> {
    if len <= n {
        return (0..len).collect();
    }
    (0..n)
        .map(|k| ((k * (len - 1)) as f64 / (n - 1).max(1) as f64).round() as usize)
        .collect()
}

fn sample() -> Option<RgbImage> {
    let (cx, cy) = cursor_position().unwrap_or((0, 0));
    let monitor = xcap::Monitor::from_point(cx, cy).ok()?;
    let rgba = monitor.capture_image().ok()?;
    let (w, h) = rgba.dimensions();
    let rgba = if w > MAX_WIDTH {
        imageops::thumbnail(&rgba, MAX_WIDTH, h * MAX_WIDTH / w)
    } else {
        rgba
    };
    Some(image::DynamicImage::ImageRgba8(rgba).to_rgb8())
}

/// Samples the screen until the session identified by `started` ends.
pub fn run_sampler(app: AppHandle, started: Instant, buffer: Buffer) {
    std::thread::spawn(move || loop {
        let tick = Instant::now();
        let state = app.state::<State>();
        let now = state
            .active
            .lock()
            .unwrap()
            .as_ref()
            .filter(|a| a.clock.started() == started)
            .map(|a| (a.clock.elapsed(), a.clock.is_paused()));
        let Some((t, paused)) = now else {
            break;
        };
        if !paused && !state.freezing.load(Ordering::SeqCst) {
            if let Some(image) = sample() {
                buffer.push(Frame { t, image });
            }
        }
        std::thread::sleep(INTERVAL.saturating_sub(tick.elapsed()));
    });
}

/// Replay hotkey.
pub fn save(app: &AppHandle) {
    let state = app.state::<State>();
    let reserved = state.active.lock().unwrap().as_ref().map(|a| {
        a.pending.fetch_add(1, Ordering::SeqCst);
        (
            a.clock.elapsed(),
            a.replays.fetch_add(1, Ordering::SeqCst) + 1,
            a.dir.clone(),
            a.events.clone(),
            a.pending.clone(),
            a.replay_buffer.clone(),
        )
    });
    let Some((t, n, dir, events, pending, buffer)) = reserved else {
        log(app, "Replay ignored: no review in progress");
        return;
    };
    let Some(buffer) = buffer else {
        pending.fetch_sub(1, Ordering::SeqCst);
        log(app, "Replay is turned off in the settings");
        return;
    };
    let frames = buffer.keyframes(KEYFRAMES);
    if frames.is_empty() {
        pending.fetch_sub(1, Ordering::SeqCst);
        log(app, "Replay: nothing recorded yet");
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let id = replay_id(n);
        match write_frames(&dir, &id, &frames) {
            Ok(files) => {
                let interval_s = if frames.len() > 1 {
                    (frames[frames.len() - 1].0 - frames[0].0) / (frames.len() - 1) as f64
                } else {
                    0.0
                };
                log(
                    &app,
                    format!(
                        "{id} at {t:.2}s: {} frames every {interval_s:.1}s",
                        files.len()
                    ),
                );
                events.lock().unwrap().push(Event::Replay {
                    id,
                    t,
                    frames: files,
                    interval_s,
                });
                pill(
                    &app,
                    PillState::Processing {
                        message: "Replay saved".into(),
                    },
                );
            }
            Err(e) => log(&app, format!("{id}: {e}")),
        }
        pending.fetch_sub(1, Ordering::SeqCst);
    });
}

fn write_frames(dir: &Path, id: &str, frames: &[(f64, RgbImage)]) -> Result<Vec<String>, String> {
    let rel_dir = format!("replays/{id}");
    std::fs::create_dir_all(dir.join(&rel_dir)).map_err(|e| e.to_string())?;
    frames
        .iter()
        .enumerate()
        .map(|(i, (_, image))| {
            let file = format!("{rel_dir}/frame_{:02}.png", i + 1);
            image.save(dir.join(&file)).map_err(|e| e.to_string())?;
            Ok(file)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_evenly_and_keeps_the_last_frame() {
        assert_eq!(pick_evenly(3, 5), vec![0, 1, 2]);
        assert_eq!(pick_evenly(12, 5), vec![0, 3, 6, 8, 11]);
        assert_eq!(pick_evenly(5, 5), vec![0, 1, 2, 3, 4]);
        assert_eq!(pick_evenly(0, 5), Vec::<usize>::new());
    }

    #[test]
    fn buffer_keeps_only_the_last_seconds() {
        let b = Buffer::default();
        for i in 0..30 {
            b.push(Frame {
                t: i as f64 * 0.5,
                image: RgbImage::new(1, 1),
            });
        }
        let q = b.0.lock().unwrap();
        assert!(q.front().unwrap().t >= 14.5 - WINDOW_S);
        assert_eq!(q.back().unwrap().t, 14.5);
    }
}
