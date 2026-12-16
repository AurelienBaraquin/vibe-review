# 0008 — Live transcription, phrase by phrase, with DTW word times

Date: 2026-12-16 · Status: accepted

## Context
After the first real reviews: stopping a 4 min review meant ~1.5 min of "Transcribing…", and markers were often placed a second or more off. Claude Code's voice dictation feels instant, but it streams audio to Anthropic's servers: not possible here (no server, audio stays local).

Measured on a 45 s French recording with known phrase starts (`examples/timing.rs`, model `small`, CPU):

| Method | Compute | Mean / max error on phrase starts |
|---|---|---|
| Whole file, token timestamps (before) | 15.7 s, all after the stop | 1.16 s / 1.50 s |
| Phrase by phrase | 47 s | 0.58 s / 1.48 s |
| Phrase by phrase + DTW | 44 s | 0.19 s / 0.35 s |
| Phrase by phrase + DTW + short encoder window | 12 s, during the review | 0.19 s / 0.31 s |
| Same, fed in real time like a microphone | 0.0 s left after the stop | 0.19 s |

## Decision
- The mic audio is cut into phrases at the pauses (`vr-core::segment`, energy gate with adaptive noise floor, 0.6 s pause, 25 s max). Silence is never sent to Whisper (no invented text on silence).
- A worker thread transcribes each phrase during the review with half the CPU threads (the reviewed app keeps the rest), the last one with all of them.
- Word start times come from whisper.cpp's DTW alignment heads (model presets).
- For phrases under 28 s, the encoder window is cut to the phrase length plus 1 s (`audio_ctx`): about 4x faster, same text in our tests.
- With "auto" language, the language of the first real phrase is kept for the rest.
- Fallbacks: model not downloaded yet, or any live error → the WAV is transcribed after the session, as before. Groq stays after the session.

## Consequences
The stop is near-instant for the local engine, and markers land within a few tenths of a second. The CPU works during the review instead of after it; on a weak CPU with long phrases the worker can lag behind and the stop waits for the backlog. Each phrase is transcribed without the previous one as context: rare words at a phrase start rely on the vocabulary prompt.
