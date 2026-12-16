//! Live transcription (SPEC TRX-07): the microphone audio is cut into phrases
//! at the pauses and each phrase is transcribed while the user keeps talking.
//! Stopping a review then only waits for the last phrase.
//!
//! Audio arrives at the microphone rate, after the pause filter (so its time
//! line is the session clock). Each phrase is resampled to 16 kHz and its words
//! are shifted to its place in the review.

use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread::JoinHandle,
};

use vr_core::{
    audio::{resample, WHISPER_RATE},
    segment::{Segment, Segmenter},
    Word,
};

use crate::transcribe::{default_threads, Transcript, Whisper};

pub struct Live {
    tx: Sender<Vec<f32>>,
    handle: JoinHandle<Result<Transcript, String>>,
}

pub struct Options {
    pub model: PathBuf,
    pub input_rate: u32,
    pub language: Option<String>,
    pub prompt: Option<String>,
}

impl Live {
    /// Starts the worker; the model loads in the background.
    pub fn start(options: Options) -> Self {
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::spawn(move || run(options, rx));
        Self { tx, handle }
    }

    /// Where the recorder sends its audio blocks.
    pub fn sender(&self) -> Sender<Vec<f32>> {
        self.tx.clone()
    }

    /// Call once the recorder has stopped: transcribes the last phrase and
    /// returns the whole transcript.
    pub fn finish(self) -> Result<Transcript, String> {
        drop(self.tx);
        self.handle
            .join()
            .map_err(|_| "Live transcription panicked".to_string())?
    }
}

struct Worker {
    whisper: Whisper,
    input_rate: u32,
    language: Option<String>,
    prompt: Option<String>,
    words: Vec<Word>,
}

impl Worker {
    fn transcribe(&mut self, segment: Segment, threads: usize) -> Result<(), String> {
        let offset = segment.start as f64 / self.input_rate as f64;
        let audio = resample(&segment.samples, self.input_rate, WHISPER_RATE);
        let (words, detected) = self.whisper.words(
            &audio,
            offset,
            self.language.as_deref(),
            self.prompt.as_deref(),
            threads,
        )?;
        // With "auto", keep the language of the first real phrase for the rest.
        if self.language.is_none() && words.len() >= 3 {
            self.language = detected;
        }
        self.words.extend(words);
        Ok(())
    }
}

fn run(options: Options, rx: Receiver<Vec<f32>>) -> Result<Transcript, String> {
    let whisper = Whisper::load(&options.model, true)?;
    let mut worker = Worker {
        whisper,
        input_rate: options.input_rate,
        language: options.language.clone(),
        prompt: options.prompt,
        words: Vec::new(),
    };
    let mut segmenter = Segmenter::new(options.input_rate);
    // During the review, leave half the CPU to the app being reviewed.
    let live_threads = (default_threads() / 2).max(2);
    for block in rx {
        for segment in segmenter.push(&block) {
            worker.transcribe(segment, live_threads)?;
        }
    }
    // Review stopped: the last phrase, with every core.
    if let Some(segment) = segmenter.flush() {
        worker.transcribe(segment, default_threads())?;
    }
    Ok(Transcript {
        words: worker.words,
        language: options.language.or(worker.language),
        engine: worker.whisper.engine(),
    })
}
