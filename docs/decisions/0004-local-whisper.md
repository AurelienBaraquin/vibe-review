# 0004 — Local transcription: whisper.cpp in-process, default model `small`

Date: 2026-12-15 · Status: accepted

## Context
Transcription must be free, private and give **word timestamps** so captures land on the right word.

## Decision
- **whisper-rs** (whisper.cpp compiled in the app), word timestamps with `max_len=1`, `split_on_word`, `token_timestamps`. No sidecar process.
- Build needs LLVM (bindgen) and the MSVC environment (`scripts/win-dev.cmd`, `ilammy/msvc-dev-cmd` in CI).
- `.cargo/config.toml` forces AVX2 and `/O2` for whisper.cpp: with the Visual Studio generator, the cmake crate drops optimisation flags and `GGML_NATIVE` does nothing on MSVC. Result: **9x faster** (small: 97 s → 10.5 s).
- Default model **`ggml-small-q5_1`**, downloaded on first use from Hugging Face. Medium and large-v3-turbo are offered in the settings.

## Benchmark (24.6 s of French TTS, i5-10500H CPU, 8 threads)

| Model | Size | Time | x realtime | Notes |
|---|---|---|---|---|
| small q5_1 | 190 MB | 10.5 s | 0.43 | 2 small errors ("coupé", "Et eux") |
| medium q5_0 | 539 MB | 30.3 s | 1.23 | "survol", "Et eux" |
| large-v3-turbo q5_0 | 574 MB | 48.5 s | 1.97 | almost perfect |

All three give usable word timestamps. A review of 2 minutes takes ~50 s with `small` and ~4 min with large-v3-turbo on CPU: the wait matters more than a few word errors, which the agent understands anyway. To revisit with GPU support (CUDA/Vulkan) or real voice recordings.

## Vocabulary prompt
Proper nouns were badly spelled ("Cloud Code", "Vibre Vierre"). A "Words to recognise" setting is passed as Whisper's initial prompt (and Groq's `prompt`). On a French test with proper nouns, `small` went from "Cloud Code / Vibre Vierre" to "Claude Code / Vibe Review", at no speed cost. Words not in the list are still guessed.

## Consequences
Users who want better quality pick a bigger model or the Groq engine. Non-AVX2 CPUs (pre-2013) are not supported by the default build.
