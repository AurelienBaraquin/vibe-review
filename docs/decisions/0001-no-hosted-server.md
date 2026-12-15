# 0001 — No server hosted by the project

Date: 2026-12-15 · Status: accepted

## Context
Vibe Review is free and open source, with no revenue. The maintainer cannot pay for infrastructure. Agents may run remotely (SSH, cloud), so reviews sometimes have to travel over the network.

## Decision
The project hosts nothing. Local delivery when possible; otherwise an ephemeral tunnel opened by the user's own app with a free provider (Cloudflare Quick Tunnel by default, several alternatives), or a `.vibereview` file sent by the user. Transcription is local by default, cloud only with the user's own key.

## Consequences
- Zero running cost, no accounts, no personal data held by the project.
- Remote delivery depends on third-party free tunnels → support several providers and `ssh -R`.
- The bundle is end-to-end encrypted because the tunnel provider is not trusted.
