# 0010 — Remote agents: a temporary git branch for cloud agents, a Cloudflare link for the rest

Date: 2026-12-16 · Status: accepted

## Context
The sealed review (ADR 0009) must reach agents that cannot read the user's disk, with no server of ours (ADR 0001).

Findings on 2026-12-16:
- **Claude Code on the web**: the default network level allows package registries and GitHub only; tunnel domains are blocked. But git to the session's own repo always works, through a GitHub proxy, at any network level.
- **Cloudflare Quick Tunnel**: fast and free, no account: 9 MB in 5 s once reachable. But new `*.trycloudflare.com` names currently take minutes to appear in DNS (cloudflared issue #1835): measured here, 13.5 minutes before the name resolved (NXDOMAIN even from Cloudflare's own name servers until then).
- **localhost.run** (`ssh -R`, built into Windows): link in 3 s, but the free tier is throttled to about 1 KB/s (93 KB of 9 MB in 90 s). A review with a replay weighs several MB.
- **Pinggy, Serveo**: need a password or an ssh key; not usable without setup.

## Decision
- The command lists several sources; the fetch script uses the first that works: local path, then `git:vibe-review/<id>`, then the link.
- **Cloud agents**: when the active project has a repo, the app commits the sealed review alone and pushes it to `vibe-review/<id>` with the user's own git login, then deletes the branch after 24 h (the cloud proxy refuses branch deletion, so the app does it).
- **SSH, containers**: a Cloudflare Quick Tunnel to a one-shot local server. It is **prepared when the review starts**, so the name has time to reach DNS while the user talks; it answers `503` until the review is attached. It closes 2 minutes after the first complete download (bytes are still in flight through the tunnel, a failed try can be repeated) or 15 minutes after attaching. The fetch script retries a link that does not answer yet for about 4 minutes.
- `cloudflared` comes from PATH or a pinned release downloaded once and checked against its published SHA-256.

## Consequences
- Pushing to the user's repo is visible to collaborators for a day (encrypted, unreadable without the pasted key). It needs git and push rights.
- While the Cloudflare DNS delay lasts, the link only helps for reviews longer than the delay (or agents that fetch later): the fetch script waits about 4 minutes, then says so. The git branch has no such delay and is the reliable route, for cloud agents and for SSH agents working in a clone of the repo.
- Other providers (bore, ngrok, Tailscale Funnel, plain `ssh -R` to the agent's machine) stay possible later behind the same command format.
