# Plan

The project is built in phases. Each phase ends with a **usable result**, an **exit criterion** and a **documentation coherence checkpoint** (see [CLAUDE.md](../CLAUDE.md#documentation-rule-important)).

Each task has an ID (`P1.3`), referenced in commit messages. This file is the only task tracker: tick tasks here as they are done.

| Phase | Goal | Release |
|---|---|---|
| 0 — Foundations | Repo, docs, technical spikes on Windows | — |
| 1 — Core loop | Talk + screenshots → review bundle → local agent, on Windows | — (skipped) |
| 2 — Annotate & enrich | Freeze & draw, replay, preview, glossary | v0.2.0 |
| 3 — Anywhere | Remote agents (tunnel), review files, follow-up, public launch | v0.3.0 |
| 4 — macOS | macOS app | v0.4.0 |
| 5 — Linux & beyond | Linux app, web mode, mobile exploration | v0.5.0+ |

---

## Phase 0 — Foundations

**Goal**: a documented repo and proof that every risky technical piece works on Windows.

- [x] P0.1 Create the public repo, license, README, SPEC, CLAUDE.md, docs, plan
- [x] P0.2 Scaffold the Tauri 2 app (`app/`), tray icon, empty settings window; fill the *Commands* section of CLAUDE.md
- [x] P0.3 Spike: global hotkeys that work while another app (browser, game) has focus
- [x] P0.4 Spike: capture the active window and the full screen, with cursor position, on a HiDPI display
- [x] P0.5 Spike: record the mic to a 16 kHz mono WAV with a shared session clock
- [x] P0.6 Spike: whisper.cpp from Rust with word timestamps; benchmark French on CPU (small, medium, large-v3-turbo q5) and pick the default model (ADR 0004)
- [x] P0.7 Spike: transparent always-on-top window (for the pill and future drawing overlay), including over a fullscreen game — pill done and never takes focus; fullscreen-game check moved to P1.15
- [x] P0.8 CI: GitHub Actions building the Windows app and running tests on each push
- [x] P0.9 ADRs for the decisions confirmed by the spikes (stack, model, capture library)
- [x] P0.10 **Documentation coherence checkpoint**

**Exit criterion**: each spike works on the maintainer's Windows machine; the Whisper benchmark is written down in an ADR.

---

## Phase 1 — Core loop (Windows, local)

**Goal**: a real review from start to finish, with the agent on the same machine or in WSL.

- [x] P1.1 Review session: start/stop hotkey, session clock, WAV recording (CAP-01)
- [x] P1.2 Floating pill: voice level, capture count, timer (CAP-02)
- [x] P1.3 Screenshot hotkey: active window / full screen setting (CAP-05)
- [x] P1.4 Cursor marker drawn on captures + stored in metadata (CAP-06)
- [x] P1.5 Capture context metadata: app, title, size, scale (CAP-09) — browser URL moved to P2.15
- [x] P1.6 Capture feedback: sound + flash (CAP-10)
- [x] P1.7 Local transcription with whisper.cpp, model download on first run, language detection (TRX-01, TRX-06)
- [ ] P1.8 Optional Groq transcription with the user's key (TRX-02) — code done, not yet tested with a real key
- [x] P1.9 Aligner: insert markers at word boundaries, edge cases, unit tests (TRX-03, TRX-04)
- [x] P1.10 Bundle writer: `review.md`, `meta.json`, images (EXP-01)
- [x] P1.11 Clipboard command with local path, Windows and WSL forms (EXP-02, EXP-03 local)
- [x] P1.12 Skill v1: `SKILL.md` + local fetch script + reading instructions + `.gitignore` handling (AGT-01, AGT-02)
- [x] P1.13 Settings: keyboard hotkeys, capture mode, engine, language (CAP-12 keyboard)
- [x] P1.14 Windows installer built by CI — release v0.1.0 skipped by decision of the maintainer
- [ ] P1.15 Dogfooding: use it for every review, log friction as tasks in this plan (ongoing, alongside phase 2). Also: pill over a fullscreen game, Groq with a real key (P1.8), long review with several captures
- [x] P1.16 **Documentation coherence checkpoint**

**Exit criterion**: the maintainer prefers Vibe Review to manual screenshots. First real review done on 2026-12-15; the maintainer chose to start phase 2 and keep dogfooding in parallel.

---

## Phase 2 — Annotate & enrich

**Goal**: show precisely what you mean, including motion and drawings.

- [x] P2.1 Freeze & draw overlay: freeze, release mouse, keep recording (ANN-01)
- [x] P2.2 Drawing tools: pen, arrow, rectangle, text, undo (ANN-02)
- [x] P2.3 One stroke = one numbered annotation with color and timestamp; aligner support (ANN-03, TRX-04)
- [x] P2.4 Annotation coordinates in metadata (ANN-04)
- [x] P2.5 Blur tool (ANN-05)
- [x] P2.6 Region capture (CAP-07)
- [x] P2.7 Replay of the last ~5 s as keyframes (CAP-08)
- [x] P2.8 Pause / resume and push-to-talk (CAP-03, CAP-04)
- [x] P2.9 Text note hotkey (CAP-11)
- [x] P2.10 Preview before sending (EXP-06)
- [x] P2.11 Project glossary for transcription (TRX-05)
- [x] P2.12 Mouse side buttons as hotkeys (CAP-12)
- [x] P2.15 Browser URL in capture context, via UI Automation (CAP-09)
- [x] P2.16 GPU transcription spike (CUDA / Vulkan builds), decision in ADR 0007: opt-in features, Vulkan in CI next
- [x] P2.17 Skill v2: annotations, replays, notes, regions, project (AGT-02)
- [x] P2.18 Live transcription phrase by phrase with DTW word times: near-instant stop, markers within ~0.2 s (TRX-08, ADR 0008)
- [x] P2.19 Dogfooding fixes: Alt+Shift language switch, pill feedback and shortcut list, settings autosave
- [ ] P2.13 Release v0.2.0 — only when the maintainer asks
- [x] P2.14 **Documentation coherence checkpoint**

**Exit criterion**: a game scene can be described by drawing ("tree here, house there") and the agent places things correctly.

---

## Phase 3 — Anywhere

**Goal**: works with agents over SSH and in the cloud, and with other people; then go public.

- [x] P3.1 Encryption of the bundle, openssl-compatible, with SHA-256 check; ADR (EXP-05)
- [x] P3.2 One-shot local file server with random token and auto-close (EXP-05)
- [x] P3.3 Tunnel: Cloudflare Quick Tunnel (auto-download `cloudflared`), prepared at review start (EXP-04, ADR 0010). localhost.run tested and rejected (throttled to ~1 KB/s)
- [ ] P3.3b More providers if Cloudflare stays unreliable: bore, ngrok (user token), Tailscale Funnel, `ssh -R` to the agent's machine
- [x] P3.4 Transport choice: local path always, "Agent runs elsewhere" setting + tray toggle adds remote sources (EXP-03)
- [x] P3.14 Git branch transport for cloud agents: sealed review pushed to `vibe-review/<id>` of the project's repo, deleted after 24 h (EXP-04, ADR 0010)
- [x] P3.5 Skill remote fetch: local / git / link / export sources, curl or wget or node, openssl or node (AGT-01)
- [x] P3.6 Self-contained pasted text for agents without skills (AGT-04)
- [x] P3.7 `.vibereview` export / import (EXP-07)
- [x] P3.8 Review history (EXP-08)
- [x] P3.9 Follow-up checklist written by the agent (AGT-03)
- [x] P3.10 One-command skill install, global or per repo, plus an in-app button; folders per the Claude Code, Codex and Cursor docs (AGT-05). Hands-on check in Codex and Cursor still to do by the maintainer
- [ ] P3.11 Release v0.3.0 — only on the maintainer's explicit request
- [ ] P3.12 Public launch (only on the maintainer's explicit request): 30 s demo video, README polish, posts (GitHub, Reddit, Hacker News, Discords, Hugging Face)
- [x] P3.13 **Documentation coherence checkpoint** (2026-12-16; P3.11 release and P3.12 launch wait for the maintainer)

**Exit criterion**: a review recorded on Windows is fixed by an agent running over SSH and by a cloud agent, with no manual config beyond pasting.
Status: to check by the maintainer. Tested so far: sealed transfer through a git branch (local bare repo) and through a live tunnel link; real Claude Code on the web and SSH sessions not yet. One-time setup: the project repo in Settings.

---

## Phase 4 — macOS

- [ ] P4.1 macOS build: capture, mic, hotkeys, overlay
- [ ] P4.2 Guided permissions onboarding (microphone, screen recording, accessibility)
- [ ] P4.3 Distribution without paid signing (Homebrew cask, documented Gatekeeper steps) or a free OSS signing program
- [ ] P4.4 Release v0.4.0
- [ ] P4.5 **Documentation coherence checkpoint**

## Phase 5 — Linux & beyond

- [ ] P5.1 Linux build (X11 and Wayland portals)
- [ ] P5.2 Web mode: browser extension adding console errors and clicked element selector
- [ ] P5.3 Mobile capture exploration
- [ ] P5.4 **Documentation coherence checkpoint**
