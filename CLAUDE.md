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
| `docs/PLAN.md` | Phases, tasks, exit criteria |
| `docs/decisions/` | Short decision records (ADR), one file per decision |
| `Cargo.toml` | Rust workspace (`crates/vr-core`, `app/src-tauri`); toolchain pinned to stable in `rust-toolchain.toml` |
| `crates/vr-core/` | Pure logic, no OS: `Word`, `align` (markers in the transcript), `bundle` (`review.md` + `meta.json`). Fully unit tested |
| `app/` | Tauri 2 desktop app: Rust in `app/src-tauri/src`, vanilla TypeScript UI in `app/ui` (`index.html` = settings, `pill.html` = floating pill) |
| `skill/vibe-review/` | The `/vibe-review` skill: `SKILL.md` + `scripts/fetch.sh` (POSIX sh: Git Bash, WSL, Linux, macOS) |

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

Prerequisites (Windows): Rust (rustup), Node 22+, Visual Studio Build Tools (C++), CMake, WebView2.

```sh
cd app && npm install          # once
cd app && npm run tauri dev    # run the app with hot reload
cargo test --workspace         # all tests (vr-core logic)
cargo fmt --all --check        # formatting
cargo clippy --workspace -- -D warnings
cd app && npm run tauri build  # Windows installer (NSIS) in target/release/bundle
```

**Windows path length**: the MSVC linker fails with `LNK1104` when paths exceed 260 characters. Clone the repo in a short path (e.g. `C:\dev\vibe-review`) or set `CARGO_TARGET_DIR` to a short folder.
