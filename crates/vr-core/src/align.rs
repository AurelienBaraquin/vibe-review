//! Places markers (`[capture_01]`…) inside a transcript using the shared session clock.
//!
//! Rules (SPEC TRX-03 / TRX-04):
//! - a marker goes to the word boundary closest to its time;
//! - a marker during a silence goes right before the next word;
//! - before the first word → at the start; after the last word → at the end;
//! - markers at the same boundary keep their time order (then input order);
//! - freeze & draw: the capture uses the freeze time and each annotation its
//!   stroke start, so a frozen capture always comes before its annotations.

use crate::Word;

/// Something to insert in the transcript at time `t` (seconds since session start).
#[derive(Debug, Clone, PartialEq)]
pub struct Marker {
    pub t: f64,
    pub text: String,
}

/// A silence longer than this starts a new paragraph, to keep the text readable.
pub const PARAGRAPH_PAUSE_S: f64 = 2.5;

/// Index of the boundary where a marker at `t` goes: `i` means "before word i".
pub fn boundary_for(words: &[Word], t: f64) -> usize {
    for (i, word) in words.iter().enumerate() {
        if t < word.start {
            // Before this word, or in the silence just before it.
            return i;
        }
        if t < word.end {
            // Inside the word: closest edge.
            return if t - word.start < word.end - t {
                i
            } else {
                i + 1
            };
        }
    }
    words.len()
}

fn is_punctuation(w: &str) -> bool {
    !w.is_empty() && w.chars().all(|c| !c.is_alphanumeric())
}

/// Builds the transcript text with markers inserted.
pub fn align(words: &[Word], markers: &[Marker]) -> String {
    let mut sorted: Vec<&Marker> = markers.iter().collect();
    sorted.sort_by(|a, b| a.t.total_cmp(&b.t)); // stable: ties keep input order

    let mut at: Vec<Vec<&str>> = vec![Vec::new(); words.len() + 1];
    for m in sorted {
        at[boundary_for(words, m.t)].push(&m.text);
    }

    let mut out = String::new();
    let push = |piece: &str, out: &mut String| {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push(' ');
        }
        out.push_str(piece);
    };

    for (i, word) in words.iter().enumerate() {
        if i > 0 && word.start - words[i - 1].end >= PARAGRAPH_PAUSE_S {
            out.push_str("\n\n");
        }
        let w = word.w.trim();
        if is_punctuation(w) && !out.is_empty() && !out.ends_with('\n') {
            // Whisper may return punctuation as its own "word": glue it to the
            // previous word and keep markers after it ("bleu, [capture_01]").
            out.push_str(w);
            for m in &at[i] {
                push(m, &mut out);
            }
            continue;
        }
        for m in &at[i] {
            push(m, &mut out);
        }
        if !w.is_empty() {
            push(w, &mut out);
        }
    }
    for m in &at[words.len()] {
        push(m, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(w: &str, start: f64, end: f64) -> Word {
        Word {
            w: w.into(),
            start,
            end,
        }
    }

    fn m(t: f64, text: &str) -> Marker {
        Marker {
            t,
            text: text.into(),
        }
    }

    /// "Là quand je clique sur le bouton bleu la fenêtre se ferme"
    fn sample() -> Vec<Word> {
        vec![
            w("Là", 0.40, 0.55),
            w("quand", 0.56, 0.80),
            w("je", 0.81, 0.92),
            w("clique", 0.93, 1.30),
            w("sur", 1.31, 1.50),
            w("le", 1.51, 1.62),
            w("bouton", 1.63, 2.10),
            w("bleu", 2.11, 3.35),
            w("la", 3.60, 3.72),
            w("fenêtre", 3.73, 4.15),
            w("se", 4.16, 4.30),
            w("ferme", 4.31, 4.70),
        ]
    }

    #[test]
    fn marker_in_silence_goes_before_next_word() {
        let text = align(&sample(), &[m(3.42, "[capture_01]")]);
        assert_eq!(
            text,
            "Là quand je clique sur le bouton bleu [capture_01] la fenêtre se ferme"
        );
    }

    #[test]
    fn marker_inside_word_goes_to_closest_edge() {
        // "bouton" 1.63..2.10: 1.70 is closer to the start, 2.05 to the end.
        assert_eq!(boundary_for(&sample(), 1.70), 6);
        assert_eq!(boundary_for(&sample(), 2.05), 7);
    }

    #[test]
    fn marker_before_first_and_after_last_word() {
        let text = align(&sample(), &[m(0.1, "[a]"), m(9.0, "[b]")]);
        assert!(text.starts_with("[a] Là"));
        assert!(text.ends_with("ferme [b]"));
    }

    #[test]
    fn burst_keeps_time_order_then_input_order() {
        let markers = [m(3.50, "[c3]"), m(3.40, "[c1]"), m(3.40, "[c2]")];
        let text = align(&sample(), &markers);
        assert!(text.contains("bleu [c1] [c2] [c3] la"), "{text}");
    }

    #[test]
    fn no_words_keeps_markers() {
        assert_eq!(align(&[], &[m(1.0, "[x]"), m(2.0, "[y]")]), "[x] [y]");
    }

    #[test]
    fn long_pause_starts_a_paragraph() {
        let words = [w("one", 0.0, 0.5), w("two", 4.0, 4.5)];
        assert_eq!(align(&words, &[m(3.0, "[c]")]), "one\n\n[c] two");
    }

    #[test]
    fn punctuation_words_are_glued_and_markers_follow_them() {
        let words = [
            w(" bleu", 0.0, 0.5),
            w(",", 0.5, 0.55),
            w(" la", 1.0, 1.2),
            w(".", 1.2, 1.25),
        ];
        let text = align(&words, &[m(0.7, "[c1]")]);
        assert_eq!(text, "bleu, [c1] la.");
    }

    #[test]
    fn freeze_capture_then_annotations_in_one_silence() {
        // Frozen at 3.36 s, two strokes drawn during the same pause.
        let markers = [
            m(3.45, "[capture_02 #2]"),
            m(3.36, "[capture_02]"),
            m(3.40, "[capture_02 #1]"),
        ];
        let text = align(&sample(), &markers);
        assert!(
            text.contains("bleu [capture_02] [capture_02 #1] [capture_02 #2] la"),
            "{text}"
        );
    }

    #[test]
    fn annotations_follow_the_words_said_while_drawing() {
        // "un arbre ici [#1] et une maison là [#2]" while drawing.
        let words = [
            w("un", 0.0, 0.2),
            w("arbre", 0.3, 0.6),
            w("ici", 0.7, 0.9),
            w("et", 1.4, 1.5),
            w("une", 1.6, 1.7),
            w("maison", 1.8, 2.2),
            w("là", 2.3, 2.5),
        ];
        let markers = [
            m(0.05, "[capture_01]"),
            m(1.0, "[capture_01 #1]"),
            m(2.6, "[capture_01 #2]"),
        ];
        assert_eq!(
            align(&words, &markers),
            "[capture_01] un arbre ici [capture_01 #1] et une maison là [capture_01 #2]"
        );
    }

    #[test]
    fn words_are_trimmed() {
        let words = [w(" Hello", 0.0, 0.5), w(" world.", 0.6, 1.0)];
        assert_eq!(align(&words, &[]), "Hello world.");
    }
}
