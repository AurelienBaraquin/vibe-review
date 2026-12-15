//! Screenshots: active window or full screen, with the cursor drawn as a ring.

use std::path::Path;

use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use vr_core::bundle::{CaptureContext, Point};
use xcap::{Monitor, Window};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMode {
    #[default]
    ActiveWindow,
    FullScreen,
}

pub struct Captured {
    pub cursor: Option<Point>,
    pub context: CaptureContext,
}

/// Cursor position in physical screen pixels.
#[cfg(windows)]
pub fn cursor_position() -> Option<(i32, i32)> {
    use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: GetCursorPos only writes into the provided POINT.
    let ok = unsafe { GetCursorPos(&mut p) };
    (ok != 0).then_some((p.x, p.y))
}

#[cfg(not(windows))]
pub fn cursor_position() -> Option<(i32, i32)> {
    None
}

/// The focused window, never one of ours (pill, settings, overlay).
pub fn focused_window() -> Option<Window> {
    Window::all().ok()?.into_iter().find(|w| {
        w.pid().map(|p| p != std::process::id()).unwrap_or(true)
            && w.is_focused().unwrap_or(false)
            && !w.is_minimized().unwrap_or(true)
    })
}

/// A whole screen frozen in memory, for freeze & draw.
pub struct Frozen {
    pub image: RgbaImage,
    pub cursor: Option<Point>,
    pub context: CaptureContext,
    /// Screen position and size in physical pixels (to place the overlay).
    pub position: (i32, i32),
    pub size: (u32, u32),
}

/// Captures the screen under the cursor without drawing the cursor ring.
/// The context names the window that had focus, which is what the user reviews.
pub fn freeze_screen() -> Result<Frozen, String> {
    let cursor = cursor_position();
    let (cx, cy) = cursor.unwrap_or((0, 0));
    let m = Monitor::from_point(cx, cy).map_err(err)?;
    let image = m.capture_image().map_err(err)?;
    let position = (m.x().map_err(err)?, m.y().map_err(err)?);
    let size = (m.width().map_err(err)?, m.height().map_err(err)?);
    let focused = focused_window();
    let context = CaptureContext {
        app: focused
            .as_ref()
            .and_then(|w| w.app_name().ok())
            .filter(|s| !s.is_empty()),
        title: focused
            .as_ref()
            .and_then(|w| w.title().ok())
            .filter(|s| !s.is_empty()),
        url: crate::browser::url(
            focused.as_ref().and_then(|w| w.app_name().ok()).as_deref(),
            focused.as_ref().and_then(|w| w.id().ok()),
        ),
        size: [image.width(), image.height()],
        scale: m.scale_factor().unwrap_or(1.0) as f64,
    };
    let cursor = cursor.and_then(|c| to_image_coords(c, position, size, &image));
    Ok(Frozen {
        image,
        cursor,
        context,
        position,
        size,
    })
}

fn err(e: impl std::fmt::Display) -> String {
    format!("Capture failed: {e}")
}

/// Takes a screenshot, draws the cursor ring, saves it as PNG at `out`.
pub fn capture(mode: CaptureMode, out: &Path) -> Result<Captured, String> {
    let cursor = cursor_position();

    // Active window (falls back to the screen under the cursor).
    let focused = match mode {
        CaptureMode::ActiveWindow => focused_window(),
        CaptureMode::FullScreen => None,
    };

    let (mut image, origin, bounds, mut context) = if let Some(w) = focused {
        let image = w.capture_image().map_err(err)?;
        let scale = w
            .current_monitor()
            .and_then(|m| m.scale_factor())
            .unwrap_or(1.0);
        let context = CaptureContext {
            app: w.app_name().ok().filter(|s| !s.is_empty()),
            title: w.title().ok().filter(|s| !s.is_empty()),
            url: crate::browser::url(w.app_name().ok().as_deref(), w.id().ok()),
            size: [0, 0],
            scale: scale as f64,
        };
        let origin = (w.x().map_err(err)?, w.y().map_err(err)?);
        let bounds = (w.width().map_err(err)?, w.height().map_err(err)?);
        (image, origin, bounds, context)
    } else {
        let (cx, cy) = cursor.unwrap_or((0, 0));
        let m = Monitor::from_point(cx, cy)
            .or_else(|_| {
                Monitor::all()
                    .map_err(err)?
                    .into_iter()
                    .next()
                    .ok_or_else(|| err("no screen"))
            })
            .map_err(err)?;
        let image = m.capture_image().map_err(err)?;
        let context = CaptureContext {
            app: None,
            title: m.friendly_name().ok(),
            url: None,
            size: [0, 0],
            scale: m.scale_factor().unwrap_or(1.0) as f64,
        };
        let origin = (m.x().map_err(err)?, m.y().map_err(err)?);
        let bounds = (m.width().map_err(err)?, m.height().map_err(err)?);
        (image, origin, bounds, context)
    };

    context.size = [image.width(), image.height()];
    let cursor_in_image = cursor.and_then(|c| to_image_coords(c, origin, bounds, &image));
    if let Some(p) = cursor_in_image {
        draw_cursor_ring(&mut image, p, context.scale);
    }
    image.save(out).map_err(err)?;

    Ok(Captured {
        cursor: cursor_in_image,
        context,
    })
}

/// Maps a screen point into image pixels; `None` when outside.
fn to_image_coords(
    (cx, cy): (i32, i32),
    (ox, oy): (i32, i32),
    (bw, bh): (u32, u32),
    image: &RgbaImage,
) -> Option<Point> {
    if bw == 0 || bh == 0 {
        return None;
    }
    let rx = (cx - ox) as f64 * image.width() as f64 / bw as f64;
    let ry = (cy - oy) as f64 * image.height() as f64 / bh as f64;
    let inside = rx >= 0.0 && ry >= 0.0 && rx < image.width() as f64 && ry < image.height() as f64;
    inside.then_some(Point {
        x: rx as i32,
        y: ry as i32,
    })
}

/// Semi-transparent red ring centred on the cursor (SPEC CAP-06).
pub fn draw_cursor_ring(image: &mut RgbaImage, p: Point, scale: f64) {
    let radius = 22.0 * scale.max(1.0);
    let thickness = 4.0 * scale.max(1.0);
    let color = [255.0, 45.0, 85.0];
    let alpha = 0.7;
    let r_out = radius + thickness / 2.0;
    let (w, h) = (image.width() as i32, image.height() as i32);
    let x0 = (p.x as f64 - r_out).floor().max(0.0) as i32;
    let x1 = ((p.x as f64 + r_out).ceil() as i32).min(w - 1);
    let y0 = (p.y as f64 - r_out).floor().max(0.0) as i32;
    let y1 = ((p.y as f64 + r_out).ceil() as i32).min(h - 1);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = (((x - p.x).pow(2) + (y - p.y).pow(2)) as f64).sqrt();
            // Anti-aliased band of `thickness` around `radius`.
            let coverage = (thickness / 2.0 + 0.5 - (d - radius).abs()).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                continue;
            }
            let a = alpha * coverage;
            let px = image.get_pixel_mut(x as u32, y as u32);
            let Rgba([r, g, b, _]) = *px;
            let mix = |c: u8, t: f64| (c as f64 * (1.0 - a) + t * a).round() as u8;
            *px = Rgba([mix(r, color[0]), mix(g, color[1]), mix(b, color[2]), 255]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_cursor_into_image_and_rejects_outside() {
        let img = RgbaImage::new(200, 100);
        // Window at (1000, 500), 100x50 logical → image 200x100 (2x).
        let p = to_image_coords((1050, 525), (1000, 500), (100, 50), &img).unwrap();
        assert_eq!((p.x, p.y), (100, 50));
        assert!(to_image_coords((999, 525), (1000, 500), (100, 50), &img).is_none());
    }

    #[test]
    fn ring_is_drawn_around_cursor_not_at_centre() {
        let mut img = RgbaImage::from_pixel(100, 100, Rgba([255, 255, 255, 255]));
        draw_cursor_ring(&mut img, Point { x: 50, y: 50 }, 1.0);
        assert_eq!(*img.get_pixel(50, 50), Rgba([255, 255, 255, 255]));
        let on_ring = img.get_pixel(72, 50);
        assert!(
            on_ring[1] < 200,
            "ring pixel should be red-ish: {on_ring:?}"
        );
    }
}
