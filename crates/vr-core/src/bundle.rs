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

/// How a capture was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureKind {
    /// Screenshot of the active window.
    #[default]
    Window,
    /// Screenshot of a whole screen.
    Screen,
    /// Rectangle dragged on a frozen screen.
    Region,
    /// Frozen screen the user drew on (freeze & draw).
    Freeze,
}

fn is_default_kind(k: &CaptureKind) -> bool {
    *k == CaptureKind::Window
}

/// Drawing tool of an annotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Pen,
    Arrow,
    Rect,
    Text,
}

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Tool::Pen => "pen",
            Tool::Arrow => "arrow",
            Tool::Rect => "rectangle",
            Tool::Text => "text",
        }
    }
}

/// Something that happened during the session, stamped on the session clock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Capture {
        id: String,
        t: f64,
        file: String,
        /// Original image without drawings (freeze & draw only).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        raw_file: Option<String>,
        #[serde(default, skip_serializing_if = "is_default_kind")]
        kind: CaptureKind,
        /// Cursor position in capture pixels, when it was inside the capture.
        #[serde(skip_serializing_if = "Option::is_none")]
        cursor: Option<Point>,
        context: CaptureContext,
    },
    /// One stroke drawn on a frozen capture (SPEC ANN-03/04).
    Annotation {
        /// Id of the capture it was drawn on.
        capture: String,
        /// 1-based number shown in the badge.
        n: usize,
        /// Time the stroke started.
        t: f64,
        tool: Tool,
        /// CSS colour, e.g. "#ff2d55".
        color: String,
        /// Bounding box in capture pixels: x, y, width, height.
        bbox: [i32; 4],
        /// Points in capture pixels (pen: the stroke, arrow: start and end).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<Vec<Point>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// Keyframes of the last seconds before the replay hotkey (SPEC CAP-08).
    Replay {
        id: String,
        t: f64,
        /// Frame files, oldest first.
        frames: Vec<String>,
        /// Seconds between two frames.
        interval_s: f64,
    },
    /// Typed remark (SPEC CAP-11).
    Note { t: f64, text: String },
}

impl Event {
    pub fn t(&self) -> f64 {
        match self {
            Event::Capture { t, .. }
            | Event::Annotation { t, .. }
            | Event::Replay { t, .. }
            | Event::Note { t, .. } => *t,
        }
    }

    /// Text inserted in the transcript.
    pub fn marker(&self) -> String {
        match self {
            Event::Capture { id, .. } | Event::Replay { id, .. } => format!("[{id}]"),
            Event::Annotation { capture, n, .. } => format!("[{capture} #{n}]"),
            Event::Note { text, .. } => {
                let text = text.replace(['[', ']'], "").replace('\n', " ");
                format!("[note: {}]", text.trim())
            }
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
    /// Project picked in the app (its glossary was used for transcription).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The user edited the review in the preview before sending it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub edited: bool,
    pub events: Vec<Event>,
    pub words: Vec<Word>,
}

/// Name of a capture: `capture_01`, `capture_02`… (1-based).
pub fn capture_id(n: usize) -> String {
    format!("capture_{n:02}")
}

/// Name of a replay: `replay_01`… (1-based).
pub fn replay_id(n: usize) -> String {
    format!("replay_{n:02}")
}

fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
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

/// The transcript with markers, as produced from the words (no header, no list).
pub fn render_transcript(meta: &Meta) -> String {
    let markers: Vec<Marker> = meta
        .events
        .iter()
        .map(|e| Marker {
            t: e.t(),
            text: e.marker(),
        })
        .collect();
    align(&meta.words, &markers)
}

/// Renders `review.md`.
pub fn render_review_md(meta: &Meta) -> String {
    render_review_md_with(meta, &render_transcript(meta))
}

/// Renders `review.md` around a given transcript (e.g. edited in the preview).
pub fn render_review_md_with(meta: &Meta, transcript: &str) -> String {
    let count = |f: fn(&Event) -> bool| meta.events.iter().filter(|e| f(e)).count();
    let captures = count(|e| matches!(e, Event::Capture { .. }));
    let annotations = count(|e| matches!(e, Event::Annotation { .. }));
    let replays = count(|e| matches!(e, Event::Replay { .. }));
    let notes = count(|e| matches!(e, Event::Note { .. }));

    let mut summary = vec![
        format_duration(meta.duration_s),
        plural(captures, "capture"),
    ];
    for (n, word) in [
        (annotations, "annotation"),
        (replays, "replay"),
        (notes, "note"),
    ] {
        if n > 0 {
            summary.push(plural(n, word));
        }
    }
    let project = meta
        .project
        .as_deref()
        .map(|p| format!("{p} — "))
        .unwrap_or_default();
    let mut md = format!(
        "# Vibe Review — {project}{} ({})\n\n",
        meta.created,
        summary.join(", ")
    );

    let transcript = transcript.trim();
    if transcript.is_empty() {
        md.push_str("_(nothing was said)_\n");
    } else {
        md.push_str(transcript);
        md.push('\n');
    }

    if captures + replays > 0 {
        md.push_str("\n## Captures\n\n");
    }
    for event in &meta.events {
        match event {
            Event::Capture {
                id,
                t,
                file,
                kind,
                cursor,
                context,
                ..
            } => {
                md.push_str(&format!("- `[{id}]` `{file}` — t={t:.1}s"));
                match kind {
                    CaptureKind::Region => md.push_str(", region"),
                    CaptureKind::Freeze => md.push_str(", frozen screen with drawings"),
                    CaptureKind::Screen => md.push_str(", full screen"),
                    CaptureKind::Window => {}
                }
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
                for a in meta.events.iter() {
                    if let Event::Annotation {
                        capture,
                        n,
                        tool,
                        color,
                        bbox: [x, y, w, h],
                        text,
                        ..
                    } = a
                    {
                        if capture == id {
                            md.push_str(&format!(
                                "  - `#{n}` {} {color}, box x={x} y={y} w={w} h={h}",
                                tool.label()
                            ));
                            if let Some(text) = text {
                                md.push_str(&format!(": \"{text}\""));
                            }
                            md.push('\n');
                        }
                    }
                }
            }
            Event::Replay {
                id,
                t,
                frames,
                interval_s,
            } => {
                let dir = frames
                    .first()
                    .and_then(|f| f.rsplit_once('/'))
                    .map(|(d, _)| d)
                    .unwrap_or("replays");
                md.push_str(&format!(
                    "- `[{id}]` `{dir}/` — t={t:.1}s, {} every {interval_s:.1}s, oldest first\n",
                    plural(frames.len(), "frame")
                ));
            }
            Event::Annotation { .. } | Event::Note { .. } => {}
        }
    }
    md
}

impl Event {
    /// Id this event belongs to: a capture (also for its annotations) or a replay.
    pub fn item_id(&self) -> Option<&str> {
        match self {
            Event::Capture { id, .. } | Event::Replay { id, .. } => Some(id),
            Event::Annotation { capture, .. } => Some(capture),
            Event::Note { .. } => None,
        }
    }

    /// Files of this event, relative to the bundle.
    pub fn files(&self) -> Vec<&str> {
        match self {
            Event::Capture { file, raw_file, .. } => std::iter::once(file.as_str())
                .chain(raw_file.as_deref())
                .collect(),
            Event::Replay { frames, .. } => frames.iter().map(String::as_str).collect(),
            _ => Vec::new(),
        }
    }
}

/// Removes the markers of captures/replays (by id) from a transcript
/// (`[capture_02]`, `[capture_02 #1]`), with the space before them (SPEC EXP-06).
/// The rest of the user's text is kept as is.
pub fn remove_markers(text: &str, ids: &[&str]) -> String {
    let mut text = text.to_string();
    for id in ids {
        let open = format!("[{id}");
        let mut out = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(pos) = rest.find(&open) {
            let after = &rest[pos + open.len()..];
            let close = after.find(']');
            let is_marker = close.is_some_and(|c| {
                let inner = &after[..c];
                inner.is_empty()
                    || (inner.len() > 2
                        && inner.starts_with(" #")
                        && inner[2..].chars().all(|ch| ch.is_ascii_digit()))
            });
            if let (true, Some(c)) = (is_marker, close) {
                let before = &rest[..pos];
                out.push_str(before.strip_suffix(' ').unwrap_or(before));
                rest = &after[c + 1..];
            } else {
                out.push_str(&rest[..pos + open.len()]);
                rest = after;
            }
        }
        out.push_str(rest);
        text = out;
    }
    text.trim_start().to_string()
}

/// Drops captures/replays (and their annotations) from the events; returns the
/// files that belonged to them.
pub fn remove_events(meta: &mut Meta, ids: &[&str]) -> Vec<String> {
    let mut files = Vec::new();
    meta.events.retain(|e| {
        let gone = e.item_id().is_some_and(|id| ids.contains(&id));
        if gone {
            files.extend(e.files().into_iter().map(str::to_string));
        }
        !gone
    });
    files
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
            project: None,
            edited: false,
            events: vec![Event::Capture {
                id: capture_id(1),
                t: 1.0,
                file: "captures/capture_01.png".into(),
                raw_file: None,
                kind: CaptureKind::Window,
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

    fn freeze_meta() -> Meta {
        let mut meta = sample_meta();
        meta.events = vec![
            Event::Capture {
                id: capture_id(1),
                t: 0.5,
                file: "captures/capture_01.png".into(),
                raw_file: Some("captures/capture_01.raw.png".into()),
                kind: CaptureKind::Freeze,
                cursor: None,
                context: CaptureContext {
                    size: [1920, 1080],
                    scale: 1.0,
                    ..Default::default()
                },
            },
            Event::Annotation {
                capture: capture_id(1),
                n: 1,
                t: 0.9,
                tool: Tool::Rect,
                color: "#ff2d55".into(),
                bbox: [10, 20, 30, 40],
                path: None,
                text: None,
            },
            Event::Annotation {
                capture: capture_id(1),
                n: 2,
                t: 1.5,
                tool: Tool::Text,
                color: "#0a84ff".into(),
                bbox: [100, 200, 60, 20],
                path: None,
                text: Some("tree".into()),
            },
            Event::Replay {
                id: replay_id(1),
                t: 1.95,
                frames: vec![
                    "replays/replay_01/frame_01.png".into(),
                    "replays/replay_01/frame_02.png".into(),
                ],
                interval_s: 0.5,
            },
            Event::Note {
                t: 0.1,
                text: "check the [footer]\ncolour".into(),
            },
        ];
        meta
    }

    #[test]
    fn freeze_annotations_replays_and_notes() {
        let expected = "\
# Vibe Review — 2026-12-15 14:32 (2 min 14 s, 1 capture, 2 annotations, 1 replay, 1 note)

[note: check the footer colour] This [capture_01] button [capture_01 #1] is [capture_01 #2] broken. [replay_01]

## Captures

- `[capture_01]` `captures/capture_01.png` — t=0.5s, frozen screen with drawings
  - `#1` rectangle #ff2d55, box x=10 y=20 w=30 h=40
  - `#2` text #0a84ff, box x=100 y=200 w=60 h=20: \"tree\"
- `[replay_01]` `replays/replay_01/` — t=1.9s, 2 frames every 0.5s, oldest first
";
        assert_eq!(render_review_md(&freeze_meta()), expected);
    }

    #[test]
    fn new_events_round_trip_and_old_bundles_still_parse() {
        let meta = freeze_meta();
        let json = serde_json::to_string(&meta).unwrap();
        assert_eq!(serde_json::from_str::<Meta>(&json).unwrap(), meta);
        // A phase 1 capture (no kind, no raw_file) still parses.
        let old = r#"{"type":"capture","id":"capture_01","t":1.0,"file":"f.png","context":{"size":[1,1],"scale":1.0}}"#;
        let e: Event = serde_json::from_str(old).unwrap();
        assert!(matches!(
            e,
            Event::Capture {
                kind: CaptureKind::Window,
                raw_file: None,
                ..
            }
        ));
    }

    #[test]
    fn preview_removal_keeps_the_rest_and_regenerates_the_list() {
        let mut meta = freeze_meta();
        let edited = render_transcript(&meta).replace("broken", "totally broken");
        let ids = ["capture_01", "replay_01"];
        let files = remove_events(&mut meta, &ids);
        assert_eq!(files.len(), 4, "{files:?}"); // png + raw + 2 frames
        let text = remove_markers(&edited, &ids);
        assert_eq!(
            text,
            "[note: check the footer colour] This button is totally broken."
        );
        let md = render_review_md_with(&meta, &text);
        assert!(
            md.starts_with("# Vibe Review — 2026-12-15 14:32 (2 min 14 s, 0 captures, 1 note)"),
            "{md}"
        );
        assert!(!md.contains("## Captures"), "{md}");
    }

    #[test]
    fn project_name_in_header() {
        let mut meta = sample_meta();
        meta.project = Some("Slasher".into());
        assert!(render_review_md(&meta).starts_with("# Vibe Review — Slasher — 2026-12-15 14:32 ("));
    }

    #[test]
    fn marker_removal_ignores_lookalikes() {
        let text = "see [capture_1x] and [capture_01 #a] and [capture_01 #] [capture_01 #2].";
        assert_eq!(
            remove_markers(text, &["capture_01"]),
            "see [capture_1x] and [capture_01 #a] and [capture_01 #]."
        );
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
