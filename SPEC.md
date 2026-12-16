# Vibe Review — Specification

Status: draft v0.1 (2026-12-15). This is the source of truth for *what* Vibe Review does. *How* lives in [docs/architecture.md](docs/architecture.md); *when* in [docs/PLAN.md](docs/PLAN.md).

## 1. Vision

A free, open-source tool to review the output of a coding agent **by voice**, while taking screenshots and drawing on them. The result reaches **any** coding agent, **wherever** it runs, through a single paste.

## 2. Principles

1. **Zero cost** — for the maintainers (no hosted server) and for users (local transcription by default, free tunnels).
2. **Invisible** — a few hotkeys and a small floating pill. No window to manage during a review.
3. **One command to install** — for the app and for the skill. Unavoidable OS permissions are guided, not hidden.
4. **Agent-agnostic** — works with any agent that has a shell. Skills and plugins are an improvement, never a requirement.
5. **Capture is local** — the person testing is always on their own computer. Only the agent may be remote.
6. **Privacy** — audio never leaves the machine unless the user opts into a cloud transcription API. Transfers are end-to-end encrypted.
7. **Faithful** — the user's words are kept (~90 % verbatim). No rewriting of intent.

## 3. Users

- **Primary**: a developer using a coding agent (Claude Code, Codex, Cursor, Aider…) to build a website, app or game.
- **Secondary**: a non-developer tester or client who records a review and sends it to the developer as a file.

## 4. Components

| Component | Runs on | Role |
|---|---|---|
| **App** | Tester's computer | Hotkeys, mic, captures, freeze & draw, transcription, bundle, transfer |
| **Skill** (`/vibe-review`) | Where the agent runs | Fetches the bundle, explains to the agent how to read it |
| **Transport** | Between both | Local read, or ephemeral encrypted tunnel, or a `.vibereview` file |

## 5. Functional requirements

IDs are referenced by the plan, commits and docs. Phase = target phase in the plan.

### 5.1 Capture (CAP)

| ID | Requirement | Phase |
|---|---|---|
| CAP-01 | Global hotkey starts/stops a review session; a single clock starts at t=0 | 1 |
| CAP-02 | Floating pill while recording: voice level, capture count, elapsed time | 1 |
| CAP-03 | Pause / resume a session | 2 |
| CAP-04 | Optional push-to-talk mode | 2 |
| CAP-05 | Global hotkey takes a screenshot of the active window or full screen (setting) and records its timestamp | 1 |
| CAP-06 | Cursor position drawn on the screenshot (semi-transparent marker) and stored in metadata | 1 |
| CAP-07 | Region capture hotkey (drag a rectangle) | 2 |
| CAP-08 | Replay hotkey: keep the last ~5 s as a few keyframes, for motion bugs | 2 |
| CAP-09 | Context metadata per capture: window title, app name, browser URL when available, window size, display scale | 1 |
| CAP-10 | Sound and visual feedback on each capture | 1 |
| CAP-11 | Text note hotkey: type a remark instead of speaking | 2 |
| CAP-12 | All hotkeys configurable, including mouse side buttons | 1 (keyboard) / 2 (mouse) |

### 5.2 Annotation (ANN)

| ID | Requirement | Phase |
|---|---|---|
| ANN-01 | Freeze & draw hotkey: capture, show it full screen over everything, release the mouse; the mic keeps recording | 2 |
| ANN-02 | Tools: pen, arrow, rectangle, text, undo | 2 |
| ANN-03 | One stroke = one annotation: numbered badge, distinct color, own timestamp | 2 |
| ANN-04 | Annotation coordinates (bounding box, path) exported in metadata, in capture pixels | 2 |
| ANN-05 | Blur tool to hide sensitive information | 2 |

### 5.3 Transcription & alignment (TRX)

| ID | Requirement | Phase |
|---|---|---|
| TRX-01 | Local transcription by default (whisper.cpp), model downloaded on first run | 1 |
| TRX-02 | Optional cloud transcription with the user's own key (Groq first) | 1 |
| TRX-03 | Word-level timestamps; markers inserted at the word boundary closest to each event | 1 |
| TRX-04 | Edge cases: event during silence → before next word; bursts keep order; freeze & draw uses freeze time for the capture and stroke start time for each annotation | 1 / 2 |
| TRX-05 | Project glossary passed to the recognizer as a hint (global list + one per project, active project picked in the tray) | 1 / 2 |
| TRX-06 | Language auto-detection, overridable | 1 |
| TRX-07 | No extra LLM cleanup pass: the raw transcript is sent; the skill tells the agent to ignore disfluencies | 1 |
| TRX-08 | Live transcription: the voice is transcribed phrase by phrase during the review, so the review is ready about one second after stopping; word times accurate to a few tenths of a second | 2 |

### 5.4 Export & transport (EXP)

| ID | Requirement | Phase |
|---|---|---|
| EXP-01 | Review bundle format (see §6) | 1 |
| EXP-02 | On stop, copy `/vibe-review <source>` to the clipboard | 1 |
| EXP-03 | Transport choice: local path always; setting "Agent runs elsewhere" (also in the tray) adds remote sources; the agent side uses the first that works | 1 (local) / 3 |
| EXP-04 | Remote sources: temporary branch of the project's repo (cloud agents), Cloudflare Quick Tunnel link (SSH, containers); other tunnel providers later | 3 |
| EXP-05 | End-to-end encryption, random token, single file served, auto-close after download or 15 min | 3 |
| EXP-06 | Optional preview before sending: edit transcript, remove captures | 2 |
| EXP-07 | Export / import a `.vibereview` file (for testers sending reviews to a developer): first line `vibereview1 <key> <sha256>`, then the sealed review | 3 |
| EXP-08 | Local history of reviews, re-send an old one | 3 |

### 5.5 Agent side (AGT)

| ID | Requirement | Phase |
|---|---|---|
| AGT-01 | Skill fetch script: local path, URL (download + decrypt + verify), or `.vibereview` file → `.vibe-review/<id>/`, added to `.gitignore` | 1 / 3 |
| AGT-02 | Reading instructions: markers, annotations, coordinates, context; ask before large changes | 1 |
| AGT-03 | Review follow-up: agent writes `.vibe-review/<id>/checklist.md` (done / needs clarification / skipped); the next fetch prints its open points | 3 |
| AGT-04 | Self-contained fallback: the pasted text also works for agents without skill support | 3 |
| AGT-05 | One-command skill install, global or per repo (for cloud sessions) | 1 (manual) / 3 |

### 5.6 Later

Browser extension "web mode" (console errors, clicked element selector), mobile capture, macOS (phase 4), Linux (phase 5).

## 6. Review bundle format (EXP-01)

```
<review-id>/                      e.g. 2026-12-15T14-32-08_a1b2
  review.md                       transcript with markers, human readable
  meta.json                       machine-readable details
  captures/capture_01.png
  captures/capture_02.png         annotated version (what the agent should look at)
  captures/capture_02.raw.png     original, without drawings
  replays/replay_01/frame_01.png  keyframes of a replay
```

**Markers** in `review.md`:

| Marker | Meaning |
|---|---|
| `[capture_01]` | Screenshot taken at that moment |
| `[capture_02 #1]` | Annotation 1 drawn on capture 2 |
| `[replay_01]` | Replay of the last seconds |
| `[note: text]` | Typed note |

**`review.md` example**

```markdown
# Vibe Review — 2026-12-15 14:32 (2 min 14 s, 3 captures)

When I hover the Play button the shadow is cut on the right [capture_01] and uh
in level 1 I want a tree here [capture_02 #1] and a house there [capture_02 #2].
When the character jumps against the left wall he gets stuck [replay_01].
```

**`meta.json`** (version 1; new fields are only ever added, optional ones are left out when empty)

```json
{
  "version": 1,
  "id": "2026-12-15T14-32-08_a1b2",
  "created": "2026-12-15 14:32",
  "duration_s": 134.2,
  "language": "fr",
  "transcriber": "whisper.cpp ggml-small-q5_1",
  "project": "My game",
  "edited": true,
  "events": [
    { "type": "capture", "id": "capture_01", "t": 3.42,
      "file": "captures/capture_01.png",
      "cursor": { "x": 812, "y": 455 },
      "context": { "app": "Google Chrome", "title": "My Shop", "url": "http://localhost:5173/", "size": [1600, 900], "scale": 1.25 } },
    { "type": "capture", "id": "capture_02", "t": 8.7, "kind": "freeze",
      "file": "captures/capture_02.png", "raw_file": "captures/capture_02.raw.png",
      "context": { "app": "Godot", "title": "level_1.tscn", "size": [2560, 1440], "scale": 1.5 } },
    { "type": "annotation", "capture": "capture_02", "n": 1, "t": 9.1,
      "tool": "pen", "color": "#ff2d55", "bbox": [120, 300, 80, 90],
      "path": [ { "x": 120, "y": 300 }, { "x": 200, "y": 390 } ] },
    { "type": "annotation", "capture": "capture_02", "n": 2, "t": 11.4,
      "tool": "text", "color": "#0a84ff", "bbox": [900, 310, 140, 38], "text": "house" },
    { "type": "replay", "id": "replay_01", "t": 15.2, "interval_s": 1.4,
      "frames": [ "replays/replay_01/frame_01.png", "replays/replay_01/frame_05.png" ] },
    { "type": "note", "t": 20.0, "text": "use the SettingsPanel component" }
  ],
  "words": [ { "w": "When", "start": 0.40, "end": 0.55 } ]
}
```

- `kind`: `window` (default, left out), `screen`, `region` or `freeze` (frozen screen with drawings).
- Coordinates (`cursor`, `bbox` = x, y, width, height, `path`) are pixels of the capture image.
- `edited`: the user changed the text or removed captures in the preview.
- `project`: active project, whose glossary helped the transcription.

## 7. Transport protocol (EXP-02..05)

The command copied to the clipboard is:

```
/vibe-review <local path> [git:vibe-review/<id>] [https://<name>.trycloudflare.com/<token>] [k=<key> h=<sha256>]
```

- **Sources**, tried in order by the fetch script until one works:
  - the **local path** of the review folder (the Windows path; converted with `wslpath` / `cygpath`): agent on the same machine, WSL, or a container with the folder mounted;
  - `git:<branch>`: the sealed review committed alone on a temporary branch of the project's repo, fetched from the agent's `origin` (cloud agents reach their own repo even with network restrictions);
  - a **private link**: one sealed file served by the app through a free Cloudflare Quick Tunnel;
  - a `.vibereview` file path (export, EXP-07).
- `k=` and `h=` (remote sources only): passphrase and SHA-256 of the sealed file. They are only in the pasted text, never sent to the tunnel or git host. No `#` or `&`, so the command survives being pasted into a shell unquoted.
- **Sealed file**: the review folder without the audio, as `tar.gz`, encrypted like `openssl enc -aes-256-cbc -pbkdf2 -iter 100000 -md sha256`. The fetch script checks the hash, then decrypts with `openssl` (or Node). ADR 0009.
- **Private link**: prepared when the review starts (new quick tunnel names can take minutes to appear in DNS), answers `503` until the review is attached, serves only that file behind a random token, closes 2 minutes after the first complete download or 15 minutes after the review was attached. The fetch script retries a link that does not answer yet for about 4 minutes.
- **Branches** `vibe-review/<id>` are pushed with the user's own git login and deleted by the app after 24 hours. ADR 0010.
- **Without the skill** (AGT-04): when a remote source is present, a second line gives the same sources to `curl -fsSL <raw fetch.sh URL> | sh -s -- …`.

## 8. Non-goals

- No hosted relay, account system or paid tier.
- No LLM rewriting of what the user said.
- No video recording sent to agents (they read images, not video).
- Not a general bug tracker.

## 9. Open questions

- Reliability of free tunnels over time → on 2026-12-16 Cloudflare quick tunnel names took 13.5 min to reach DNS and localhost.run was throttled to ~1 KB/s (ADR 0010); the git branch is the dependable route, more providers later (P3.3b).
- Local Whisper speed on modest CPUs → measure in phase 0.
- Drawing over exclusive-fullscreen games → fall back to a separate window.
- Code signing costs money (Windows SmartScreen, macOS notarization) → look at free OSS signing programs; otherwise document the warnings.
- Exact skill support across agents at release time → verify, keep AGT-04 fallback.
