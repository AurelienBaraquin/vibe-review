# 0009 — Remote reviews travel as one encrypted file, opened with stock openssl

Date: 2026-12-16 · Status: accepted

## Context
Agents over SSH, in containers or in the cloud cannot read the review folder on the user's PC. The review must cross a third party (a tunnel, a git host) that we do not trust (ADR 0001), and the agent side must open it with tools that are already there.

## Decision
- The review folder (without the audio) becomes a `tar.gz`, encrypted exactly like `openssl enc -aes-256-cbc -pbkdf2 -iter 100000 -md sha256` with a random 32-byte passphrase (`vr-core::seal`).
- The passphrase and the SHA-256 of the encrypted file are only in the pasted command (`k=… h=…`: no `#` or `&`, which a shell would treat as a comment or a background job). The fetch script checks the hash before decrypting: AES-CBC is not authenticated, the hash delivered with the key is what proves the file is intact.
- Agent side: `openssl` (present almost everywhere), Node's `crypto` as fallback; `tar` to unpack.

## Consequences
No dependency on our own code on the agent side beyond a POSIX sh script. A modern AEAD (age, AES-GCM) would be cleaner but is not available in stock `openssl enc`. The key is in the agent's conversation: whoever reads that conversation can open the review, which is the intended audience.
