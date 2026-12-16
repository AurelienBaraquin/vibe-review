# Vibe Review

**Review what your coding agent built by talking, screenshotting and drawing — then hand it all back in one paste.**

> 🚧 **Early development.** Works on Windows, built from source: talk, screenshots, drawing on a frozen screen, short replays, typed notes, optional preview → transcript with markers → local agent. Remote agents (SSH, containers, cloud) work through an encrypted link or a temporary git branch. Other systems come next: see the [plan](docs/PLAN.md).

You just asked Claude Code, Codex or Cursor to build a website, an app or a game. Now you want to review it. Today that means: switch window, take a screenshot, paste it, type three lines to explain which button is wrong, repeat ten times.

With Vibe Review you just **use the thing and talk**:

1. Press a hotkey and start talking while you click around.
2. Press another hotkey whenever you want a screenshot. Press a third one to freeze the screen and **draw** on it ("put a tree here, a house there").
3. Stop. Vibe Review transcribes your voice and places every screenshot and drawing **exactly where you mentioned it** in the text.
4. Paste the one-line command it copied for you into your agent: `/vibe-review …`. The agent fetches everything and gets to work.

```
"When I hover the Play button the shadow is cut on the right [capture_01]
 and in level 1 I want a tree here [capture_02 #1] and a house there [capture_02 #2]."
```

## Why

- **Any agent.** Works with any coding agent that has a shell. A skill makes it smoother for agents that support skills.
- **Anywhere.** The agent can run locally, in WSL, over SSH, in a container or in the cloud. Capture always happens on your computer; the review travels to the agent.
- **Not only the web.** Games, native apps, canvases — anything you can see on screen.
- **Free, open source, private.** Local transcription by default. No server run by this project, no account, no cost.

## How it works

```
 Your computer                                   Wherever the agent runs
┌─────────────────────────────┐                ┌──────────────────────────┐
│ Vibe Review app             │                │ Coding agent             │
│  mic + hotkeys + captures   │   local read   │  /vibe-review skill      │
│  freeze & draw              │ ─────────────► │   fetches the bundle     │
│  local transcription        │  or ephemeral  │   reads review.md +      │
│  → review bundle            │  encrypted     │   captures, fixes things │
└─────────────────────────────┘  tunnel        └──────────────────────────┘
```

More detail in [docs/architecture.md](docs/architecture.md).

## Features

Voice-driven review sessions, screenshots with cursor marker, freeze & draw with numbered annotations, replay of the last seconds, word-accurate placement of captures in the transcript, local Whisper transcription, encrypted one-shot transfer to remote agents, shareable review files for non-developer testers, and a skill that tracks which review points were fixed.

Full list, with status: [docs/features.md](docs/features.md).

## Supported environments

| | Status |
|---|---|
| Windows (app) | Works, build from source |
| macOS (app) | Planned |
| Linux (app) | Planned |
| Agent on same machine / WSL | Works |
| Agent in a devcontainer with the reviews folder mounted | Should work, untested |
| Agent over SSH or in a container | Works (private Cloudflare link) |
| Cloud agent (Claude Code on the web) | Works through a temporary branch of the project's repo |

## Install

No release yet: build the app from source in a few commands. The skill installs in one command (or one click in the app). See [docs/install.md](docs/install.md) for the app, the skill, remote agents and how to use it.

## Documentation

- [SPEC.md](SPEC.md) — product specification
- [docs/](docs/README.md) — architecture, features, plan
- [CLAUDE.md](CLAUDE.md) — instructions for AI agents working on this repo
- [CONTRIBUTING.md](CONTRIBUTING.md)

## License

[MIT](LICENSE)
