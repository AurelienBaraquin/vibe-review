//! Cuts a live audio stream into spoken phrases at the pauses (SPEC TRX-07).
//!
//! Each phrase is transcribed while the user keeps talking, so stopping a review
//! only waits for the last phrase. Short phrases also give Whisper less room to
//! drift: word times stay close to the real ones. Silence is never sent to
//! Whisper, which otherwise invents text on it.
//!
//! The detector is a simple energy gate over 20 ms frames with an adaptive noise
//! floor: good enough to find pauses between sentences, which is all we need.

use crate::audio::rms;

/// A spoken phrase: its first sample's index in the stream, and its samples.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub start: usize,
    pub samples: Vec<f32>,
}

/// Tuning, in seconds unless stated.
const FRAME_S: f64 = 0.02;
/// A pause this long ends a phrase.
const PAUSE_S: f64 = 0.6;
/// Silence kept before a phrase (soft consonants at the start).
const PRE_ROLL_S: f64 = 0.3;
/// A phrase longer than this is cut at its quietest point (Whisper works on 30 s windows).
const MAX_S: f64 = 25.0;
/// Where to look for the quietest point when cutting a long phrase.
const CUT_WINDOW_S: f64 = 5.0;
/// Speech must last this long in total to count (clicks, coughs).
const MIN_SPEECH_S: f64 = 0.15;
/// Below this level, always silence (digital silence, muted mic).
const ABS_FLOOR: f32 = 0.003;
/// Speech is this many times louder than the noise floor.
const SPEECH_RATIO: f32 = 3.0;

pub struct Segmenter {
    frame: usize,
    pause_frames: usize,
    pre_roll_frames: usize,
    max_frames: usize,
    cut_window_frames: usize,
    min_speech_frames: usize,
    /// Samples of the current phrase (and its pre-roll), whole frames only.
    buf: Vec<f32>,
    /// Stream index of `buf[0]`.
    buf_start: usize,
    /// Level of each frame of `buf`.
    levels: Vec<f32>,
    /// Samples not yet making a whole frame.
    partial: Vec<f32>,
    noise_floor: f32,
    speech_frames: usize,
    silent_run: usize,
}

impl Segmenter {
    pub fn new(sample_rate: u32) -> Self {
        let frame = ((sample_rate as f64 * FRAME_S).round() as usize).max(1);
        let frames = |s: f64| (s / FRAME_S).round() as usize;
        Self {
            frame,
            pause_frames: frames(PAUSE_S),
            pre_roll_frames: frames(PRE_ROLL_S),
            max_frames: frames(MAX_S),
            cut_window_frames: frames(CUT_WINDOW_S),
            min_speech_frames: frames(MIN_SPEECH_S),
            buf: Vec::new(),
            buf_start: 0,
            levels: Vec::new(),
            partial: Vec::new(),
            noise_floor: ABS_FLOOR,
            speech_frames: 0,
            silent_run: 0,
        }
    }

    fn is_speech(&self, level: f32) -> bool {
        level > ABS_FLOOR && level > self.noise_floor * SPEECH_RATIO
    }

    /// Feeds samples; returns the phrases that ended.
    pub fn push(&mut self, samples: &[f32]) -> Vec<Segment> {
        let mut done = Vec::new();
        self.partial.extend_from_slice(samples);
        let whole = self.partial.len() / self.frame * self.frame;
        let frames: Vec<f32> = self.partial.drain(..whole).collect();
        for chunk in frames.chunks(self.frame) {
            if let Some(segment) = self.push_frame(chunk) {
                done.push(segment);
            }
        }
        done
    }

    fn push_frame(&mut self, frame: &[f32]) -> Option<Segment> {
        let level = rms(frame);
        let speech = self.is_speech(level);
        // The floor follows quiet frames quickly and loud ones very slowly.
        if level < self.noise_floor {
            self.noise_floor = level.max(ABS_FLOOR / 4.0);
        } else if !speech {
            self.noise_floor += (level - self.noise_floor) * 0.05;
        } else {
            // (A minute of loud steady noise ends up counted as background.)
            self.noise_floor += (level - self.noise_floor) * 0.00005;
        }

        self.buf.extend_from_slice(frame);
        self.levels.push(level);
        if speech {
            self.speech_frames += 1;
            self.silent_run = 0;
        } else {
            self.silent_run += 1;
        }

        if self.speech_frames < self.min_speech_frames {
            // No phrase yet: keep only the pre-roll.
            if !speech && self.levels.len() > self.pre_roll_frames * 2 {
                let drop = self.levels.len() - self.pre_roll_frames;
                self.drop_front(drop);
                self.speech_frames = 0;
            }
            return None;
        }
        if self.silent_run >= self.pause_frames {
            // Phrase over: keep half the pause as its tail.
            let keep = self.levels.len() - self.silent_run / 2;
            return Some(self.take(keep));
        }
        if self.levels.len() >= self.max_frames {
            let from = self.levels.len().saturating_sub(self.cut_window_frames);
            let quietest = (from..self.levels.len())
                .min_by(|&a, &b| self.levels[a].total_cmp(&self.levels[b]))
                .unwrap_or(self.levels.len() - 1);
            return Some(self.take(quietest + 1));
        }
        None
    }

    /// Emits the first `frames` frames as a phrase; the rest starts the next one.
    fn take(&mut self, frames: usize) -> Segment {
        let n = frames * self.frame;
        let rest = self.buf.split_off(n);
        let samples = std::mem::replace(&mut self.buf, rest);
        let segment = Segment {
            start: self.buf_start,
            samples,
        };
        self.buf_start += n;
        self.levels.drain(..frames);
        self.speech_frames = 0;
        self.silent_run = 0;
        segment
    }

    fn drop_front(&mut self, frames: usize) {
        self.buf.drain(..frames * self.frame);
        self.levels.drain(..frames);
        self.buf_start += frames * self.frame;
    }

    /// End of the stream: the phrase in progress, if it holds speech.
    pub fn flush(&mut self) -> Option<Segment> {
        self.buf.append(&mut self.partial);
        let segment =
            (self.speech_frames >= self.min_speech_frames && !self.buf.is_empty()).then(|| {
                Segment {
                    start: self.buf_start,
                    samples: std::mem::take(&mut self.buf),
                }
            });
        *self = Self {
            buf_start: self.buf_start + self.buf.len(),
            ..Self::new(1)
        };
        segment
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 16_000;

    fn silence(s: f64) -> Vec<f32> {
        // Faint noise, like a real room.
        (0..(s * RATE as f64) as usize)
            .map(|i| ((i * 7919 % 101) as f32 / 101.0 - 0.5) * 0.002)
            .collect()
    }

    fn speech(s: f64) -> Vec<f32> {
        (0..(s * RATE as f64) as usize)
            .map(|i| (i as f32 * 0.07).sin() * 0.2)
            .collect()
    }

    fn run(parts: &[Vec<f32>], block: usize) -> Vec<Segment> {
        let all: Vec<f32> = parts.concat();
        let mut seg = Segmenter::new(RATE);
        let mut out = Vec::new();
        for chunk in all.chunks(block) {
            out.extend(seg.push(chunk));
        }
        out.extend(seg.flush());
        out
    }

    fn secs(i: usize) -> f64 {
        i as f64 / RATE as f64
    }

    #[test]
    fn phrases_are_cut_at_pauses_with_their_real_start() {
        let out = run(
            &[
                silence(2.0),
                speech(1.5),
                silence(1.0),
                speech(2.0),
                silence(0.3),
            ],
            441,
        );
        assert_eq!(
            out.len(),
            2,
            "{:?}",
            out.iter()
                .map(|s| (secs(s.start), s.samples.len()))
                .collect::<Vec<_>>()
        );
        // Starts with the pre-roll, never after the speech.
        assert!(
            (1.6..=2.0).contains(&secs(out[0].start)),
            "{}",
            secs(out[0].start)
        );
        let end0 = out[0].start + out[0].samples.len();
        assert!((3.5..=4.0).contains(&secs(end0)), "{}", secs(end0));
        // Second phrase: speech starts at 4.5 s.
        assert!(secs(out[1].start) <= 4.5 && secs(out[1].start) >= 3.5);
        assert!(secs(out[1].start + out[1].samples.len()) >= 6.5);
    }

    #[test]
    fn samples_keep_their_stream_position() {
        let parts = [silence(1.0), speech(1.0), silence(1.0)];
        let all: Vec<f32> = parts.concat();
        for s in run(&parts, 1000) {
            assert_eq!(s.samples, all[s.start..s.start + s.samples.len()]);
        }
    }

    #[test]
    fn silence_and_clicks_give_nothing() {
        assert!(run(&[silence(10.0)], 512).is_empty());
        assert!(run(&[silence(2.0), speech(0.05), silence(2.0)], 512).is_empty());
    }

    #[test]
    fn long_speech_is_cut_before_whisper_window() {
        let out = run(&[speech(60.0)], 4096);
        assert!(out.len() >= 3);
        assert!(out.iter().all(|s| secs(s.samples.len()) <= MAX_S + 0.1));
        let total: usize = out.iter().map(|s| s.samples.len()).sum();
        assert_eq!(total, 60 * RATE as usize);
    }

    #[test]
    fn short_pauses_inside_a_sentence_do_not_cut() {
        let out = run(&[speech(1.0), silence(0.3), speech(1.0), silence(1.0)], 320);
        assert_eq!(out.len(), 1);
    }
}
