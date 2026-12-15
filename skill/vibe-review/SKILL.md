---
name: vibe-review
description: Use when the user pastes `/vibe-review <source>` or mentions a Vibe Review. Fetches a voice review (transcript + screenshots) recorded with the Vibe Review app and applies the feedback to the project.
---

# Vibe Review

The user reviewed your work by **talking** while using the app, and took screenshots at precise moments. Vibe Review transcribed the voice and inserted a marker such as `[capture_01]` at the exact word where each screenshot was taken.

## 1. Fetch the review

Run the fetch script from this skill's directory with the source the user gave (a path for now):

```sh
sh <this skill's directory>/scripts/fetch.sh "<source>"
```

It copies the review into `./.vibe-review/<id>/` (git-ignored) and prints `review.md`. If the script cannot run, read `<source>/review.md` directly and open the images from `<source>/captures/`.

## 2. Read it correctly

- `review.md` is a **raw spoken transcript**. Ignore hesitations, repetitions and false starts ("uh", "no wait", "the the"); keep the user's intent. When they correct themselves, the last version wins.
- `[capture_NN]` means: *at this moment the user took this screenshot*. The words just before and after it describe what is on it. **Open every referenced image** (`captures/capture_NN.png`) before acting.
- A **semi-transparent red ring** on a capture is the mouse position: "this button", "here" usually means what is under the ring. The exact position is in the *Captures* list and in `meta.json`.
- The *Captures* list gives the app, window title and URL: use them to find the right page, screen or file.
- `meta.json` has machine-readable details (timings, cursor, sizes, display scale) if you need precision.

## 3. Act

1. Write a short numbered list of the points you understood (one per request or bug), each with its captures.
2. If a point is ambiguous, ask about it instead of guessing. If the changes are large or risky, show the list and ask before editing.
3. Fix the points, then report what you changed per point.
