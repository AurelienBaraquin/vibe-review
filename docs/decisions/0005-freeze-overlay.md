# 0005 — Freeze & draw: in-memory freeze, canvas overlay, one clock

Date: 2026-12-15 · Status: accepted

## Context
Users must point at things ("a tree here, a house there") while they keep talking. Each stroke needs its own time in the transcript and exact coordinates for the agent.

## Decision
- The hotkey captures the **screen under the cursor** into memory (xcap) and opens a borderless, always-on-top Tauri window covering that screen. The mic keeps recording.
- The frozen image goes to the page as **raw RGBA bytes** over IPC (no PNG encoding, no asset protocol); the page draws on a canvas at the image's native size, so coordinates are capture pixels on any display scale.
- At each pointer-down the page asks Rust for the **session time** (`annotation_time`): one clock for audio, captures and strokes.
- The page renders two PNGs (with drawings, and original with blur only) and sends them as raw IPC bodies; Rust writes them and adds `capture` + `annotation` events.
- Blur is applied to both images so private data does not leak through `raw.png`. Blur strokes are not numbered.
- The pill is hidden synchronously (Win32 `ShowWindow`) and the pill ticker is held while capturing, so it never appears in an image.
- Region capture reuses the same overlay (drag a rectangle, Rust crops).

## Consequences
Works on any app that a screenshot can see. Exclusive-fullscreen games may hide the overlay window: to check during dogfooding (fallback: borderless mode).
