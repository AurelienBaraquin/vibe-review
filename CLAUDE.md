# CLAUDE.md

Instructions for AI coding agents (Claude Code, Codex, Cursor…) working on this repository.

## Project in one paragraph

Vibe Review is a free, open-source desktop app that lets a developer review what a coding agent built by **talking**, taking **screenshots** and **drawing** on them. It transcribes the voice locally, places each capture at the exact word where it was taken, packs everything into a review bundle and hands it to any coding agent through a `/vibe-review <source>` command and a skill. Read [SPEC.md](SPEC.md) before any feature work.

## Where things are

| Path | Content |
|---|---|
| `SPEC.md` | What the product does. Requirement IDs (CAP-xx, ANN-xx, TRX-xx, EXP-xx, AGT-xx) |
| `docs/architecture.md` | How it is built, layer by layer |
| `docs/features.md` | Every feature in plain words, with status |
| `docs/install.md` | Build the app, install the skill, use it |
| `docs/PLAN.md` | Phases, tasks, exit criteria |
| `docs/decisions/` | Short decision records (ADR), one file per decision |
| `Cargo.toml` | Rust workspace (`crates/vr-core`, `app/src-tauri`); toolchain pinned to stable in `rust-toolchain.toml` |
| `crates/vr-core/` | Pure logic, no OS: `Word`, `align` (markers in the transcript), `bundle` (`review.md` + `meta.json`), `segment` (phrases cut at pauses, for live transcription), `seal` (encrypted single-file bundle for remote agents, openssl-compatible). Fully unit tested |
| `app/` | Tauri 2 desktop app: Rust in `app/src-tauri/src`, vanilla TypeScript UI in `app/ui` (`index.html` = settings, `pill.html` = floating pill, `overlay.html` = freeze & draw and region, `note.html` = typed note, `preview.html` = preview before sending). Review history and `.vibereview` export/import in `history.rs`. Remote delivery in `app/src-tauri/src/transport/` (`git.rs` temporary branches, `tunnel.rs` + `cloudflared.rs` private link). Optional GPU builds: cargo features `cuda` / `vulkan` on `vibe-review`. Dev self-test (`app/src-tauri/src/selftest.rs`): run `tauri dev` with `VR_SELFTEST=1` (debug builds only) to drive a whole review by script — screenshot, freeze & draw, region, replay, note, preview, history export/import; it covers the screen for a few seconds (`VR_SELFTEST_REMOTE=1`: also opens a real private link) |
| `scripts/win-dev.cmd` | Runs a command in the Windows build environment (MSVC + libclang) |
| `.cargo/config.toml` | whisper.cpp build flags (AVX2, optimisation) |
| `skill/vibe-review/` | The `/vibe-review` skill: `SKILL.md` + `scripts/fetch.sh` (POSIX sh: Git Bash, WSL, Linux, macOS; sources: local path, `git:` branch, link, `.vibereview`) |
| `skill/install.sh`, `skill/install.ps1` | One-command skill install (global, or `--repo` for cloud sessions); the app also embeds the skill (`app/src-tauri/src/skill.rs`) |
| `skill/tests/fetch-test.sh` | End-to-end tests of the fetch script (run by CI): `sh skill/tests/fetch-test.sh <seal command>` with `cargo run -q -p vr-core --example seal --` |

Update this table when the layout changes.

## Principles (do not break)

1. Zero cost: never add a dependency on a server or paid service run by this project.
2. Agent-agnostic: the skill is a convenience; the pasted command must stay usable without it.
3. Privacy: audio stays local by default; remote transfers are end-to-end encrypted.
4. Keep the user's words: no LLM rewriting of transcripts.
5. Small and invisible UI.

## Conventions

- Language of code, comments, docs, commits, issues: **English**. The maintainer may talk to you in French; answer in French but write repo content in English.
- Commits: Conventional Commits (`feat:`, `fix:`, `docs:`, `chore:`, `refactor:`, `test:`), one logical change per commit. Reference the plan task ID (`P1.3`) and requirement ID when relevant.
- Rust: `cargo fmt` and `cargo clippy -- -D warnings` must pass. UI: the formatter configured in `app/ui`.
- Pure logic (alignment, bundle writing, encryption) lives in testable modules with unit tests. The alignment algorithm must always have tests for the edge cases in SPEC TRX-04.
- Never commit Whisper models, recordings, real captures, secrets or `.vibe-review/` folders.
- Do not publish releases, change repo settings or post publicly without the maintainer's explicit OK.

## Documentation rule (important)

Documentation is part of the work, not an afterthought.

- **Same change, same commit/PR**: a feature that changes behaviour updates `docs/features.md` (status + how to use) and, if relevant, `SPEC.md`, `docs/architecture.md` and `README.md`.
- **Coherence checkpoint at the end of every phase** (and of any large piece of work). It is a task in `docs/PLAN.md`. Checklist:
  - [ ] `README.md` matches reality (features, supported environments, install).
  - [ ] `CLAUDE.md` matches the repo layout, commands and conventions.
  - [ ] `SPEC.md` requirements and phases match what was built or decided.
  - [ ] `docs/architecture.md` describes every layer that exists.
  - [ ] `docs/features.md` statuses are correct.
  - [ ] `docs/PLAN.md` tasks are ticked, next phase is accurate.
  - [ ] Decisions taken during the phase have an ADR.
- Keep docs light and human: explain *why* and *how to use*, not every function.

## Workflow

1. Pick the next unchecked task in `docs/PLAN.md`.
2. Read the related SPEC requirement.
3. Implement with tests, update docs, commit referencing the task ID.
4. Tick the task in `docs/PLAN.md`.

## Commands

Prerequisites (Windows): Rust (rustup), Node 22+, Visual Studio Build Tools (C++), CMake, WebView2, LLVM (`winget install LLVM.LLVM`, needed by bindgen for whisper.cpp).

Anything that compiles the app crate (whisper.cpp) must run inside the MSVC environment: prefix it with `scripts\win-dev.cmd` (sets up `vcvars64` and `LIBCLANG_PATH`). `vr-core` alone builds without it. whisper.cpp build flags (AVX2, `/O2`) live in `.cargo/config.toml`: without them transcription is ~9x slower.

```sh
cd app && npm install                                   # once
scripts\win-dev.cmd npm --prefix app run tauri dev      # run the app with hot reload
scripts\win-dev.cmd cargo test --workspace              # all tests
cargo fmt --all --check                                 # formatting
scripts\win-dev.cmd cargo clippy --workspace --all-targets -- -D warnings
scripts\win-dev.cmd npm --prefix app run tauri build    # Windows installer (NSIS) in target/release/bundle
# Benchmarks / end-to-end without mic (release):
scripts\win-dev.cmd cargo run --release -p vibe-review --example bench -- <wav> <model>...
scripts\win-dev.cmd cargo run --release -p vibe-review --example review_from_wav -- <wav> <model> <out_dir> <t1> [t2...]
# Word-timing error per method, given the true phrase starts (VR_LIVE=1: simulate a live review):
scripts\win-dev.cmd cargo run --release -p vibe-review --example timing -- <wav> <model> <onset>...
```

**Windows path length**: the MSVC linker fails with `LNK1104` when paths exceed 260 characters. Clone the repo in a short path (e.g. `C:\dev\vibe-review`) or set `CARGO_TARGET_DIR` to a short folder.
