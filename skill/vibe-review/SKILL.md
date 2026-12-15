---
name: vibe-review
description: Use when the user pastes `/vibe-review <source>` or mentions a Vibe Review. Fetches a voice review (transcript, screenshots, drawings, replays, notes) recorded with the Vibe Review app and applies the feedback to the project.
---

# Vibe Review

The user reviewed your work by **talking** while using the app. At precise moments they took screenshots, drew on frozen screens, saved short replays or typed notes. Vibe Review transcribed the voice and inserted a marker such as `[capture_01]` at the exact word where each thing happened.

## 1. Fetch the review

Run the fetch script from this skill's directory with the source the user gave (a path for now):

```sh
sh <this skill's directory>/scripts/fetch.sh "<source>"
```

It copies the review into `./.vibe-review/<id>/` (git-ignored) and prints `review.md`. If the script cannot run, read `<source>/review.md` directly and open the files from `<source>/captures/` and `<source>/replays/`.

## 2. Read it correctly

- `review.md` is a **raw spoken transcript**. Ignore hesitations, repetitions and false starts ("uh", "no wait", "the the"); keep the user's intent. When they correct themselves, the last version wins.
- The title may name the **project** the review is about.

### Markers

| Marker | Meaning | Open |
|---|---|---|
| `[capture_02]` | The user took this screenshot at this moment. The words around it describe it. | `captures/capture_02.png` |
| `[capture_02 #1]` | The user drew mark **#1** on capture 02 (a rectangle, arrow, pen stroke or text) while saying the words around it. | the same image: find the badge with the number 1 |
| `[replay_01]` | The user saved the last seconds of screen: something moved or happened that one image cannot show. | `replays/replay_01/frame_01.png`… in order (oldest first) |
| `[note: …]` | Text the user typed: exact names, values, URLs. Trust its spelling over the voice. | — |

**Open every referenced image** before acting.

### Captures

- A **semi-transparent red ring** is the mouse position on a normal capture: "this button", "here" usually means what is under it.
- A *frozen screen with drawings* has small numbered badges: each one is an annotation. "Put a tree **here**" + `[capture_02 #1]` means: where mark #1 is.
- Each annotation line in the *Captures* list gives the tool, the color, the box `x y w h` and, for text, the words written. `meta.json` has the same box and, for pen strokes, the full `path`, in **pixels of the capture image**. Use the box/path to place things precisely: convert with the image size (`context.size`) into your own coordinates (relative position = x / width).
- `captures/capture_NN.raw.png`, when present, is the same screen without the drawings (blurred areas stay blurred).
- A *region* capture is a crop the user selected: what matters is inside it.
- The *Captures* list gives the app, the window title and, for browsers, the URL: use them to find the right page, screen or file.

## 3. Act

1. Write a short numbered list of the points you understood (one per request or bug), each with its captures and marks (`capture_02 #1`).
2. If a point is ambiguous, ask about it instead of guessing. If the changes are large or risky, show the list and ask before editing.
3. Fix the points, then report what you changed per point.
