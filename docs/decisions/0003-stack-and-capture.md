# 0003 — Stack: Tauri 2, xcap, cpal, bundles in local app data

Date: 2026-12-15 · Status: accepted

## Context
The app must be small, always running in the background, and capture the screen, the mic and global hotkeys on Windows first, then macOS/Linux.

## Decision
- **Tauri 2** with a **vanilla TypeScript** UI: two tiny windows (settings, pill) do not need a framework. Small binary, Rust for everything system-level.
- **xcap** for window/screen capture, **Win32** (`windows-sys`) for the cursor position and for showing the pill without stealing focus (`SW_SHOWNOACTIVATE`).
- **cpal + hound** for the mic: record at the device rate, resample to 16 kHz only when transcribing (our own windowed-sinc resampler in `vr-core`, tested).
- **tauri-plugin-global-shortcut** for hotkeys. Defaults `Alt+Shift+V` (record) and `Alt+Shift+S` (screenshot): `Alt+Shift+R` was already taken on the maintainer's machine.
- Reviews are stored in the app's local data dir (`%LOCALAPPDATA%\dev.vibereview.app\reviews\<id>`). The clipboard gets one Windows path; the skill's `fetch.sh` converts it in WSL (`wslpath`).
- **reqwest with native-tls** (rustls pulled aws-lc, which needs extra build tools on Windows).

## Consequences
The pill never takes focus, so "active window" captures stay correct. One path in the clipboard keeps the pasted command short.
