# Architecture

How Vibe Review is built, one layer at a time. Status: planned design, refined as phases land.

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

## 1. Shell & UI

A Tauri 2 app: Rust core, small web UI. It lives in the system tray, starts with the OS (optional) and shows nothing during a review except a small floating **pill** (voice level, capture count, timer). A settings window handles hotkeys, capture mode, transcription engine, tunnel provider.

Why Tauri: small binaries, one codebase for Windows, macOS and Linux, native access from Rust, and transparent always-on-top windows for the pill and the drawing overlay.

## 2. Capture

- **Clock**: one monotonic clock starts when the session starts. Every event (capture, stroke, note, replay) is stamped with seconds since start. This single clock is what makes alignment possible.
- **Mic**: recorded continuously to a local WAV (16 kHz mono is enough for Whisper).
- **Screenshots**: active window or full screen. The cursor position is drawn as a marker and saved in metadata, with window title, app name, URL when it is a browser, size and display scale.
- **Freeze & draw**: a borderless full-screen window shows the frozen capture; strokes are recorded with their own timestamps. One stroke = one numbered annotation.
- **Replay**: a small ring buffer of recent frames (low rate) is kept only while a session runs; the replay hotkey saves a few keyframes.

## 3. Transcription

After the session stops, the WAV goes through:

- **whisper.cpp** locally by default (model downloaded on first run, `large-v3-turbo` quantized as default candidate — to be confirmed by the phase 0 benchmark);
- or **Groq's Whisper API** with the user's own key, if configured.

Both return words with start/end timestamps. An optional project glossary is passed as a prompt hint to improve technical vocabulary. No LLM rewrites the text: the agent receives the raw transcript and the skill tells it to ignore hesitations.

## 4. Bundle

The **aligner** merges the word list and the event list on the shared clock and inserts markers (`[capture_01]`, `[capture_02 #1]`…) at the closest word boundary, with the edge-case rules from SPEC TRX-04. Then the bundle writer produces `review.md`, `meta.json` and the image files (format in SPEC §6).

This layer is pure logic: easy to unit test, independent from the OS.

## 5. Transport

The app decides how the agent will get the bundle:

| Agent location | Transport |
|---|---|
| Same machine, WSL, devcontainer with mounted folder | Local path (Windows and WSL forms) |
| SSH, cloud, other machine | Ephemeral tunnel serving one encrypted file once |
| Another person | `.vibereview` file sent by any means |

It then copies `/vibe-review <source>` to the clipboard. The tunnel is opened only after the review is finished, serves a single encrypted file behind a one-time token, and closes after download or 15 minutes. The decryption key is in the URL fragment, so the tunnel provider never sees the content.

## 6. Skill

A folder with `SKILL.md` and small fetch scripts, installed where the agent runs. On `/vibe-review <source>` it:

1. fetches the bundle (copy, download + decrypt + verify, or unpack a file) into `.vibe-review/<id>/` and makes sure that folder is git-ignored;
2. tells the agent how to read markers, annotations, coordinates and context;
3. asks the agent to produce a checklist of review points with a status, used by the next review.

The pasted command also carries plain instructions, so agents without skill support can still follow it.
