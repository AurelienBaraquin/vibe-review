# 0006 — Mouse side buttons through a low-level mouse hook

Date: 2026-12-15 · Status: accepted

## Context
Holding a mouse side button to talk, or clicking it to take a screenshot, is natural while testing an app with the mouse. The global-shortcut plugin only handles keyboard shortcuts.

## Decision
A `WH_MOUSE_LL` hook (windows-sys) on its own thread with a message loop. It is installed only once a side button gets an action in the settings. The hook reads the two actions from atomics and runs them on another thread, so the system mouse never waits on us. An assigned button is swallowed (no "back" in the browser); an unassigned one passes through.

## Consequences
Windows only for now (macOS: CGEventTap, Linux: evdev/portals in their phases). Some anti-cheat software dislikes low-level hooks: the hook is off unless a button is assigned.
