# Decision records

One short file per important decision: `NNNN-title.md`.

```markdown
# NNNN — Title

Date: YYYY-MM-DD · Status: proposed | accepted | replaced by NNNN

## Context
What problem, what constraints.

## Decision
What we chose.

## Consequences
What it makes easy, what it costs, what we gave up.
```

| # | Decision | Status |
|---|---|---|
| [0001](0001-no-hosted-server.md) | No server hosted by the project | accepted |
| [0002](0002-english-repo-content.md) | Repo content in English | accepted |
| [0003](0003-stack-and-capture.md) | Tauri 2, xcap, cpal; bundles in local app data | accepted |
| [0004](0004-local-whisper.md) | whisper.cpp in-process, default model `small` | accepted |
| [0005](0005-freeze-overlay.md) | Freeze & draw: in-memory freeze, canvas overlay, one clock | accepted |
| [0006](0006-mouse-hook.md) | Mouse side buttons through a low-level mouse hook | accepted |
| [0007](0007-gpu-transcription.md) | GPU transcription stays opt-in for now | accepted |
| [0008](0008-live-transcription.md) | Live transcription, phrase by phrase, with DTW word times | accepted |
| [0009](0009-sealed-bundles.md) | Remote reviews travel as one encrypted file, opened with stock openssl | accepted |
| [0010](0010-remote-transports.md) | Remote agents: a temporary git branch for cloud agents, a Cloudflare link for the rest | accepted |
