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
| `app/` | Tauri 2 desktop app (Rust core in `app/src-tauri`, UI in `app/ui`) — *created in phase 0* |
| `skill/` | The `/vibe-review` skill: `SKILL.md` + fetch scripts — *created in phase 1* |

Update this table when the layout changes.

## Principles (do not break)

1. Zero cost: never add a dependency on a server or paid service run by this project.
2. Agent-agnostic: the skill is a convenience; the pasted command must stay usable without it.
3. Privacy: audio stays local by default; remote transfers are end-to-end encrypted.
4. Keep the user's words: no LLM rewriting of transcripts.
5. Small and invisible UI.

## Conventions

- Language of code, comments, docs, commits, issues: **English**. The maintainer may talk to you in French; answer in French but write repo content in English.
- Commits: Conventional Commits (`feat:`, `fix:`, `docs:`, `chore:`, `refactor:`, `test:`), one logical change per commit. Reference the issue (`#12`) and requirement ID when relevant.
- Rust: `cargo fmt` and `cargo clippy -- -D warnings` must pass. UI: the formatter configured in `app/ui`.
- Pure logic (alignment, bundle writing, encryption) lives in testable modules with unit tests. The alignment algorithm must always have tests for the edge cases in SPEC TRX-04.
- Never commit Whisper models, recordings, real captures, secrets or `.vibe-review/` folders.
- Do not publish releases, change repo settings or post publicly without the maintainer's explicit OK.

## Documentation rule (important)

Documentation is part of the work, not an afterthought.

- **Same change, same commit/PR**: a feature that changes behaviour updates `docs/features.md` (status + how to use) and, if relevant, `SPEC.md`, `docs/architecture.md` and `README.md`.
- **Coherence checkpoint at the end of every phase** (and of any large piece of work). It is a task in `docs/PLAN.md` and an issue on GitHub. Checklist:
  - [ ] `README.md` matches reality (features, supported environments, install).
  - [ ] `CLAUDE.md` matches the repo layout, commands and conventions.
  - [ ] `SPEC.md` requirements and phases match what was built or decided.
  - [ ] `docs/architecture.md` describes every layer that exists.
  - [ ] `docs/features.md` statuses are correct.
  - [ ] `docs/PLAN.md` tasks are ticked, next phase is accurate.
  - [ ] Decisions taken during the phase have an ADR.
- Keep docs light and human: explain *why* and *how to use*, not every function.

## Workflow

1. Pick the next unchecked task in `docs/PLAN.md` (each has a GitHub issue).
2. Read the related SPEC requirement.
3. Implement with tests, update docs, commit referencing the issue.
4. Tick the task in `docs/PLAN.md`.

## Commands

To be filled in phase 0 (build, run, test, lint).
