//! The review bundle (SPEC §6): `review.md` for humans and agents, `meta.json` for tools.
//! Images are written by the app into `captures/` during the session.

use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

use crate::{
    align::{align, Marker},
    Word,
};

pub const BUNDLE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// Where a capture was taken.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CaptureContext {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Capture size in pixels.
    pub size: [u32; 2],
    /// Display scale factor (1.25 = 125 %).
    pub scale: f64,
}

/// Something that happened during the session, stamped on the session clock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Capture {
        id: String,
        t: f64,
        file: String,
        /// Cursor position in capture pixels, when it was inside the capture.
        #[serde(skip_serializing_if = "Option::is_none")]
        cursor: Option<Point>,
        context: CaptureContext,
    },
}

impl Event {
    pub fn t(&self) -> f64 {
        match self {
            Event::Capture { t, .. } => *t,
        }
    }

    /// Text inserted in the transcript.
    pub fn marker(&self) -> String {
        match self {
            Event::Capture { id, .. } => format!("[{id}]"),
        }
    }
}

/// Everything known about a finished review.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub version: u32,
    pub id: String,
    /// Local start time, human readable (e.g. "2026-12-15 14:32").
    pub created: String,
    pub duration_s: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub transcriber: String,
    pub events: Vec<Event>,
    pub words: Vec<Word>,
}

/// Name of a capture: `capture_01`, `capture_02`… (1-based).
pub fn capture_id(n: usize) -> String {
    format!("capture_{n:02}")
}

/// "2 min 14 s", "45 s".
pub fn format_duration(seconds: f64) -> String {
    let total = seconds.round() as u64;
    let (min, s) = (total / 60, total % 60);
    if min == 0 {
        format!("{s} s")
    } else {
        format!("{min} min {s} s")
    }
}

/// Renders `review.md`.
pub fn render_review_md(meta: &Meta) -> String {
    let markers: Vec<Marker> = meta
        .events
        .iter()
        .map(|e| Marker {
            t: e.t(),
            text: e.marker(),
        })
        .collect();
    let captures: Vec<&Event> = meta
        .events
        .iter()
        .filter(|e| matches!(e, Event::Capture { .. }))
        .collect();

    let mut md = format!(
        "# Vibe Review — {} ({}, {} capture{})\n\n",
        meta.created,
        format_duration(meta.duration_s),
        captures.len(),
        if captures.len() == 1 { "" } else { "s" }
    );

    let transcript = align(&meta.words, &markers);
    if transcript.is_empty() {
        md.push_str("_(nothing was said)_\n");
    } else {
        md.push_str(&transcript);
        md.push('\n');
    }

    if !captures.is_empty() {
        md.push_str("\n## Captures\n\n");
        for event in captures {
            let Event::Capture {
                id,
                t,
                file,
                cursor,
                context,
            } = event;
            md.push_str(&format!("- `[{id}]` `{file}` — t={t:.1}s"));
            if let Some(app) = &context.app {
                md.push_str(&format!(", {app}"));
            }
            if let Some(title) = &context.title {
                md.push_str(&format!(", \"{title}\""));
            }
            if let Some(url) = &context.url {
                md.push_str(&format!(", {url}"));
            }
            if let Some(p) = cursor {
                md.push_str(&format!(", cursor at ({}, {})", p.x, p.y));
            }
            md.push('\n');
        }
    }
    md
}

/// Writes `review.md` and `meta.json` into `dir` (created if needed).
pub fn write_bundle(dir: &Path, meta: &Meta) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join("review.md"), render_review_md(meta))?;
    let json = serde_json::to_string_pretty(meta).map_err(io::Error::other)?;
    fs::write(dir.join("meta.json"), json)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_meta() -> Meta {
        let words = vec![
            Word {
                w: "This".into(),
                start: 0.0,
                end: 0.3,
            },
            Word {
                w: "button".into(),
                start: 0.4,
                end: 0.8,
            },
            Word {
                w: "is".into(),
                start: 1.2,
                end: 1.3,
            },
            Word {
                w: "broken.".into(),
                start: 1.4,
                end: 1.9,
            },
        ];
        Meta {
            version: BUNDLE_VERSION,
            id: "2026-12-15T14-32-08_a1b2".into(),
            created: "2026-12-15 14:32".into(),
            duration_s: 134.2,
            language: Some("en".into()),
            transcriber: "test".into(),
            events: vec![Event::Capture {
                id: capture_id(1),
                t: 1.0,
                file: "captures/capture_01.png".into(),
                cursor: Some(Point { x: 812, y: 455 }),
                context: CaptureContext {
                    app: Some("chrome.exe".into()),
                    title: Some("My Shop".into()),
                    url: None,
                    size: [1600, 900],
                    scale: 1.25,
                },
            }],
            words,
        }
    }

    #[test]
    fn review_md_snapshot() {
        let expected = "\
# Vibe Review — 2026-12-15 14:32 (2 min 14 s, 1 capture)

This button [capture_01] is broken.

## Captures

- `[capture_01]` `captures/capture_01.png` — t=1.0s, chrome.exe, \"My Shop\", cursor at (812, 455)
";
        assert_eq!(render_review_md(&sample_meta()), expected);
    }

    #[test]
    fn meta_json_has_tagged_events() {
        let json = serde_json::to_value(sample_meta()).unwrap();
        assert_eq!(json["events"][0]["type"], "capture");
        assert_eq!(json["events"][0]["context"]["size"][0], 1600);
        assert!(json["events"][0]["context"].get("url").is_none());
    }

    #[test]
    fn empty_review_is_explicit() {
        let mut meta = sample_meta();
        meta.words.clear();
        meta.events.clear();
        assert!(render_review_md(&meta).contains("_(nothing was said)_"));
    }

    #[test]
    fn durations() {
        assert_eq!(format_duration(45.4), "45 s");
        assert_eq!(format_duration(134.2), "2 min 14 s");
    }

    #[test]
    fn writes_files() {
        let dir = std::env::temp_dir().join(format!("vr-core-test-{}", std::process::id()));
        write_bundle(&dir, &sample_meta()).unwrap();
        assert!(dir.join("review.md").exists());
        let back: Meta =
            serde_json::from_str(&fs::read_to_string(dir.join("meta.json")).unwrap()).unwrap();
        assert_eq!(back, sample_meta());
        fs::remove_dir_all(dir).unwrap();
    }
}
