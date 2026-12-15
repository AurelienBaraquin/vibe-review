# 0007 — GPU transcription stays opt-in for now

Date: 2026-12-15 · Status: accepted (revisit in phase 4)

## Context
On CPU, `large-v3-turbo` spells proper nouns best but is ~5x slower than `small` (48 s for 25 s of audio, ADR 0004). A GPU would make the best model the default. whisper-rs offers `cuda` and `vulkan` features.

## What the spike found
- **CUDA** (toolkit 11.8, RTX 3060 laptop): the build did not get through. CUDA 11.8 refuses MSVC 19.40 (VS 2022 17.10+), the toolkit's Visual Studio integration was not installed for VS 2022, and passing the toolkit path through `CMAKE_GENERATOR_TOOLSET` clashes with the `-Thost=x64` the cmake crate adds when it configures again. A newer CUDA (12.4+) with its VS integration should build. A CUDA build only runs on NVIDIA GPUs and needs the CUDA runtime DLLs next to the app.
- **Vulkan**: works on NVIDIA, AMD and Intel with the normal GPU driver (`vulkan-1.dll` ships with it), so it is the only GPU backend that fits one installer for everyone. Building needs the Vulkan SDK (`glslc`), not installed here; not measured yet.

## Decision
- The default build stays CPU (AVX2), as in ADR 0004.
- `cuda` and `vulkan` cargo features exist on the app crate for people who want to build a GPU version: `cargo build --release -p vibe-review --features vulkan`.
- Next step, before any default change: build the Vulkan variant in CI (the SDK installs there), measure `large-v3-turbo` on a GPU, and check the binary falls back to CPU on a machine without Vulkan. If it does, ship Vulkan by default and pick `large-v3-turbo` when a GPU is found.

## Consequences
No change for users now. Proper nouns rely on the vocabulary prompt (global + per project), which already fixed the names in our tests.
