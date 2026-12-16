//! Pure logic of Vibe Review, independent from the OS and the UI.
//!
//! - [`Word`]: a transcribed word with its timing.
//! - [`align`]: places markers such as `[capture_01]` at the right word.
//! - [`bundle`]: `review.md` + `meta.json` (SPEC §6).
//! - [`audio`]: mono mixdown and resampling to 16 kHz.
//! - [`segment`]: cuts the live audio into phrases at the pauses.
//! - [`seal`]: encrypted single-file bundles for remote agents.

pub mod align;
pub mod audio;
pub mod bundle;
pub mod seal;
pub mod segment;

use serde::{Deserialize, Serialize};

/// A transcribed word with start/end times in seconds since the session start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub w: String,
    pub start: f64,
    pub end: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_roundtrips_as_json() {
        let word = Word {
            w: "bouton".into(),
            start: 1.63,
            end: 2.10,
        };
        let json = serde_json::to_string(&word).unwrap();
        assert_eq!(json, r#"{"w":"bouton","start":1.63,"end":2.1}"#);
        assert_eq!(serde_json::from_str::<Word>(&json).unwrap(), word);
    }
}
