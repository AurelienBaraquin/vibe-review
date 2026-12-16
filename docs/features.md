# Features

Every feature in plain words. Status: 📝 planned · 🚧 in progress · ✅ done. IDs refer to [SPEC.md](../SPEC.md).

## Recording a review

| Feature | What it does | Phase | Status |
|---|---|---|---|
| Review session (CAP-01) | One hotkey (default `Alt+Shift+V`) to start, the same to stop. Talk freely while you use your app. | 1 | ✅ |
| Floating pill (CAP-02) | A tiny bar shows you are recording, your voice level, the number of captures and the time. Its arrow shows or hides the list of shortcuts (shown by default, remembered). | 1 / 2 | ✅ |
| Pause / resume (CAP-03) | `Alt+Shift+P` stops recording for a moment without ending the review. Paused time is cut from the audio and the timeline. | 2 | ✅ |
| Push-to-talk (CAP-04) | Setting: the review starts paused and records only while you hold the pause key. | 2 | ✅ |
| Text note (CAP-11) | `Alt+Shift+N` opens a small box: type a remark instead of saying it (noisy place, mic off). It lands in the transcript as `[note: …]` at the moment you pressed the key. | 2 | ✅ |

## Showing what you mean

| Feature | What it does | Phase | Status |
|---|---|---|---|
| Screenshot (CAP-05) | One hotkey (default `Alt+Shift+S`) takes a screenshot of the active window (or the whole screen, setting). | 1 | ✅ |
| Cursor marker (CAP-06) | Your mouse position is drawn on the screenshot so the agent knows what "this button" is. | 1 | ✅ |
| Capture context (CAP-09) | Each screenshot remembers the app, window title, size and scale, and the page address when it is a browser (Chrome, Edge, Brave, Firefox, Opera; read from the address bar, best effort). | 1 / 2 | ✅ |
| Feedback (CAP-10) | A short sound and flash confirm each capture, replay and note, with a word in the bar ("Replay saved"). | 1 / 2 | ✅ |
| Region capture (CAP-07) | `Alt+Shift+A`, then drag a rectangle to capture just one part. | 2 | ✅ |
| Replay (CAP-08) | `Alt+Shift+X` saves the last ~6 seconds as 5 keyframes, for bugs that only show in motion. The screen is sampled twice a second in memory only (can be turned off in the settings). | 2 | ✅ |
| Freeze & draw (ANN-01..03) | Freezes the screen so you can circle, point and write on it while you keep talking. Each stroke gets a number and its own moment in the transcript. `Alt+Shift+D` to freeze, draw (pen, arrow, rectangle, text), `Enter` or the hotkey again when done, `Esc` to cancel. | 2 | ✅ |
| Coordinates (ANN-04) | The exact position of each drawing (box and path, in image pixels) is given to the agent — handy to place objects in a 2D game. | 2 | ✅ |
| Blur (ANN-05) | Hide private information before sending (blur tool in freeze & draw; also applied to the original image). | 2 | ✅ |
| Custom hotkeys (CAP-12) | Change every shortcut in the settings (tray icon → Settings), and give the mouse side buttons (back / forward) an action, e.g. hold to talk. An assigned button no longer does "back" in the browser. | 1 / 2 | ✅ |

## Turning voice into text

| Feature | What it does | Phase | Status |
|---|---|---|---|
| Local transcription (TRX-01) | Whisper runs on your computer. Free and private. The model (~190 MB) is downloaded on first use; pick a bigger one in the settings for better quality. | 1 | ✅ |
| Cloud transcription (TRX-02) | Optional, faster, with your own Groq key (Settings → Engine). | 1 | 🚧 |
| Captures in the right place (TRX-03/04) | Every capture and drawing is inserted at the exact word you were saying (word times within ~0.2 s). | 1 / 2 | ✅ |
| Live transcription (TRX-08) | Your voice is transcribed sentence by sentence while you review: when you stop, the review is ready almost at once instead of after a long wait. Local engine only. | 2 | ✅ |
| Language detection (TRX-06) | Talk in your language; it is detected automatically, or force it in the settings. | 1 | ✅ |
| Project glossary (TRX-05) | Teach it your component and game names so they are transcribed correctly. Today: a global "Words to recognise" list in the settings (Claude Code, Codex, Cursor… by default). Plus one list per project (Settings → Projects, `Name: words`); pick the active project in the settings or the tray menu. Its name appears in the review title. | 1 / 2 | ✅ |

## Sending it to the agent

| Feature | What it does | Phase | Status |
|---|---|---|---|
| One paste (EXP-02) | When you stop, `/vibe-review …` is in your clipboard. Paste it in your agent. | 1 | ✅ |
| Local delivery (EXP-03) | If the agent is on your machine or in WSL, it reads the review directly. | 1 | ✅ |
| Agent runs elsewhere (EXP-03) | Setting (also in the tray menu): the command also carries remote sources; the agent uses the first that works. | 3 | ✅ |
| Preview (EXP-06) | Setting "Preview before sending": a window shows the transcript (editable) and every capture; remove what should not be sent, then copy the command. Off by default. | 2 | ✅ |
| Remote delivery (EXP-04/05) | The review is encrypted (the key is only in what you paste; audio never leaves). **Cloud agents**: give the project its repo in Settings (`My game (me/my-game): words`); the review goes to a temporary branch `vibe-review/…`, deleted after a day. **SSH / containers**: a private Cloudflare link, prepared when you start, closed after the download or 15 min. Tray: "Close the private link". | 3 | ✅ |
| Review files (EXP-07) | Settings → Reviews → Export writes `<id>.vibereview` in Downloads: a tester or client can send it by Discord or email. Import it (same section) or give its path to the agent: `/vibe-review C:\…\file.vibereview`. | 3 | ✅ |
| History (EXP-08) | Settings → Reviews lists past reviews: copy the command again (with the current remote settings), open the folder, export, delete. | 3 | ✅ |

## On the agent side

| Feature | What it does | Phase | Status |
|---|---|---|---|
| `/vibe-review` skill (AGT-01/02) | Fetches the review and teaches the agent how to read it: markers, cursor ring, numbered drawings with their boxes, replays, notes. Install: [install.md](install.md#2-the-skill-where-the-agent-runs). | 1 | ✅ |
| Follow-up checklist (AGT-03) | The agent writes `.vibe-review/<id>/checklist.md` (done / needs clarification / skipped); the next fetch prints the open points so the agent checks them against your new review. | 3 | ✅ |
| Works without skills (AGT-04) | With remote sources, a second line gives a `curl … \| sh` command that fetches the review without the skill (setting, on by default). | 3 | ✅ |
| One-command install (AGT-05) | Button in Settings for this computer; `install.sh` (global or `--repo`, for cloud sessions) and `install.ps1` elsewhere. Claude Code, Cursor, Codex folders. | 3 | ✅ |

## Later

Web mode (browser extension: console errors, clicked element), mobile, macOS (phase 4), Linux (phase 5).
