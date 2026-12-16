# Architecture

How Vibe Review is built, one layer at a time. Status: layers 1–4 (phases 1 and 2: voice, screenshots, freeze & draw, replay, notes, preview) and the local part of 5–6 exist on Windows; the rest is the planned design.

## The big picture

```
 Tester's computer                                         Agent machine (same or remote)
┌───────────────────────────────────────────────┐        ┌──────────────────────────────┐
│ 1. Shell & UI     tray icon, pill, settings   │        │ 6. Skill  /vibe-review        │
│ 2. Capture        hotkeys, mic, screenshots,  │        │   fetch → .vibe-review/<id>/  │
│                   freeze & draw, replay       │        │   reading instructions        │
│ 3. Transcription  whisper.cpp / Groq, words   │        │   follow-up checklist         │
│ 4. Bundle         align markers, review.md,   │  ───►  │                              │
│                   meta.json, images           │        │ Coding agent reads review.md  │
│ 5. Transport      local path / tunnel / file  │        │ and the captures, then codes  │
└───────────────────────────────────────────────┘        └──────────────────────────────┘
```

The rule behind this split: **everything that needs a screen, a mic or a keyboard is on the tester's computer**. The only thing that crosses the gap is a finished bundle.

## Code map

| Layer | Where |
|---|---|
| Shell & UI | `app/src-tauri/src/lib.rs` (tray, project menu, hotkeys, commands), `mouse.rs` (side buttons hook), `app/ui/` (settings, pill, overlay, note, preview pages) |
| Capture | `session.rs` (state), `clock.rs` (session clock with pause), `audio.rs` (mic), `capture.rs` (screenshots, cursor ring, frozen screen), `browser.rs` (page address), `overlay.rs` (freeze & draw, region), `replay.rs` (frame ring buffer), `note.rs` (typed notes) |
| Review | `preview.rs` (optional preview before sending), `history.rs` (past reviews, `.vibereview` export/import), `skill.rs` (installs the embedded skill), `selftest.rs` (dev self-test) |
| Transcription | `transcribe.rs` (whisper.cpp, Groq), `live.rs` (phrase by phrase during the review), `models.rs` (download) |
| Bundle | `crates/vr-core` (`align`, `bundle`, `audio` resampling, `segment`, `seal`) — pure, unit tested |
| Transport | `transport/` (`mod.rs` command and sources, `git.rs` temporary branches, `tunnel.rs` + `cloudflared.rs` private link) |
| Skill | `skill/vibe-review/`, `skill/install.sh`, `skill/install.ps1`, tests in `skill/tests/` |

## 1. Shell & UI

A Tauri 2 app: Rust core, small web UI. It lives in the system tray, starts with the OS (optional) and shows nothing during a review except a small floating **pill** (voice level, capture count, timer). A settings window handles hotkeys, capture mode, transcription engine, tunnel provider.

Why Tauri: small binaries, one codebase for Windows, macOS and Linux, native access from Rust, and transparent always-on-top windows for the pill and the drawing overlay.

## 2. Capture

- **Clock**: one monotonic clock starts when the session starts. Every event (capture, stroke, note, replay) is stamped with seconds since start. Paused time is left out, and the mic drops its samples while paused, so audio time and event time stay the same. This single clock is what makes alignment possible.
- **Mic**: recorded continuously to a local WAV (16 kHz mono is enough for Whisper). Pause / push-to-talk stop the recording without ending the review.
- **Hotkeys**: global keyboard shortcuts, plus the mouse side buttons through a low-level hook ([ADR 0006](decisions/0006-mouse-hook.md)).
- **Screenshots**: active window or full screen. The cursor position is drawn as a marker and saved in metadata, with window title, app name, URL when it is a browser, size and display scale.
- **Page address**: for browsers, read from the address bar with UI Automation (short timeout, best effort).
- **Freeze & draw**: the screen under the cursor is frozen in memory and shown in a borderless full-screen window ([ADR 0005](decisions/0005-freeze-overlay.md)); strokes are recorded with their own timestamps. One stroke = one numbered annotation. Blur is applied to both saved images. Region capture reuses the same window.
- **Replay**: a small ring buffer of recent frames (low rate) is kept only while a session runs; the replay hotkey saves a few keyframes.

## 3. Transcription

- **whisper.cpp** locally by default, compiled into the app with `whisper-rs` (model downloaded on first run; default `small` q5_1, see [ADR 0004](decisions/0004-local-whisper.md)). It runs **live** ([ADR 0008](decisions/0008-live-transcription.md)): the mic audio (paused time left out) goes to a segmenter (`vr-core::segment`) that cuts phrases at the pauses, and a worker thread (`live.rs`) transcribes each phrase while the user keeps talking, with word times from whisper.cpp's DTW alignment. At stop, only the last phrase is left. If the model is not downloaded yet, or the live worker fails, the WAV is transcribed after the session instead.
- or **Groq's Whisper API** with the user's own key, if configured, after the session stops.

Both return words with start/end timestamps. A "words to recognise" list, plus the active project's glossary, is passed as Whisper's initial prompt to spell proper nouns right. No LLM rewrites the text: the agent receives the raw transcript and the skill tells it to ignore hesitations.

## 4. Bundle

The **aligner** merges the word list and the event list on the shared clock and inserts markers (`[capture_01]`, `[capture_02 #1]`…) at the closest word boundary, with the edge-case rules from SPEC TRX-04. Then the bundle writer produces `review.md`, `meta.json` and the image files (format in SPEC §6). With the preview setting, a window shows the transcript and the captures first: the user fixes words or removes captures, and `review.md` is written again from the edited text.

This layer is pure logic: easy to unit test, independent from the OS.

## 5. Transport

`app/src-tauri/src/transport/` decides how the agent gets the bundle and builds the command (SPEC §7):

| Agent location | Source in the command |
|---|---|
| Same machine, WSL, container with the reviews folder mounted | Local Windows path; the skill converts it with `wslpath` / `cygpath` |
| Cloud agent (Claude Code on the web…) | `git:vibe-review/<id>`: sealed review pushed alone to a temporary branch of the project's repo (`transport/git.rs`), deleted after 24 h |
| SSH, other machine, container without the mount | Private link: one-shot local HTTP server behind a Cloudflare Quick Tunnel (`transport/tunnel.rs`, `cloudflared.rs`) |
| Another person | `.vibereview` file sent by any means |

The local path is always there. With the setting **Agent runs elsewhere**, the review is sealed (`vr-core::seal`: `tar.gz` + openssl-compatible AES-256-CBC, ADR 0009) and offered through the remote sources available: the branch if the active project has a repo, the link if enabled. The key and hash are only in the pasted text.

The link is prepared when the review starts, because new quick tunnel names can take minutes to appear in DNS; it answers `503` until the review is attached. `cloudflared` is used from PATH or downloaded once from Cloudflare's GitHub release (pinned version, SHA-256 checked). Why these transports: ADR 0010.

## 6. Skill

`skill/vibe-review`: `SKILL.md` and `scripts/fetch.sh` (POSIX sh), installed where the agent runs: by the app's button (copy embedded in the binary, `skill.rs`), `skill/install.sh` (global or `--repo`) or `install.ps1`. On `/vibe-review <sources> [k= h=]` it:

1. takes the first source that works (local folder, `git:` branch of `origin`, link retried for ~4 min, `.vibereview` file), checks the SHA-256, decrypts with `openssl` or Node, and copies the review into `.vibe-review/<id>/`, git-ignored;
2. prints the open points of the previous review's checklist, then `review.md`;
3. tells the agent how to read markers, annotations, coordinates and context, and to write `.vibe-review/<id>/checklist.md` (done / needs clarification / skipped).

With remote sources, the pasted text has a second line that runs the same script through `curl … | sh`, for agents without skill support. `skill/tests/fetch-test.sh` tests every source in CI.
