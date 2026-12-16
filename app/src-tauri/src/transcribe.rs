//! Speech → words with timestamps (SPEC TRX-01, TRX-02, TRX-03, TRX-06).
//!
//! - Local: whisper.cpp through `whisper-rs`, one segment per word
//!   (`max_len = 1` + `split_on_word`), which gives word-level timings.
//! - Groq: OpenAI-compatible API with `timestamp_granularities[]=word`.

use std::path::Path;

use serde::Deserialize;
use tauri::AppHandle;
use vr_core::{audio::WHISPER_RATE, Word};
use whisper_rs::{
    DtwMode, DtwModelPreset, DtwParameters, FullParams, SamplingStrategy, WhisperContext,
    WhisperContextParameters,
};

use crate::{
    audio::{load_for_whisper, Recording},
    models,
    session::{pill, PillState},
    settings::{Engine, Settings},
};

pub struct Transcript {
    pub words: Vec<Word>,
    pub language: Option<String>,
    pub engine: String,
}

pub fn run(app: &AppHandle, rec: &Recording, settings: &Settings) -> Result<Transcript, String> {
    let samples = load_for_whisper(rec)?;
    if samples.len() < WHISPER_RATE as usize / 2 {
        // Less than half a second: nothing to transcribe.
        return Ok(Transcript {
            words: Vec::new(),
            language: None,
            engine: "none (no speech)".into(),
        });
    }
    let language = settings.language.as_deref();
    let prompt = settings.prompt();
    let prompt = prompt.as_deref();
    match settings.engine {
        Engine::Groq => {
            let key = settings
                .groq_api_key
                .as_deref()
                .filter(|k| !k.is_empty())
                .ok_or("Groq is selected but no API key is set")?;
            groq(key, &samples, language, prompt)
        }
        Engine::Local => {
            let model = models::ensure(app, &settings.model, |pct| {
                pill(
                    app,
                    PillState::Processing {
                        message: format!("Downloading speech model… {pct}%"),
                    },
                )
            })?;
            pill(
                app,
                PillState::Processing {
                    message: "Transcribing…".into(),
                },
            );
            local(&model, &samples, language, prompt)
        }
    }
}

/// A loaded whisper.cpp model, reused for every phrase of a review.
pub struct Whisper {
    ctx: WhisperContext,
    name: String,
    dtw: bool,
}

/// Alignment heads of the model, for precise word times (whisper.cpp DTW).
fn dtw_preset(name: &str) -> Option<DtwModelPreset> {
    let name = name.to_ascii_lowercase();
    let en = name.contains(".en");
    Some(if name.contains("large-v3-turbo") {
        DtwModelPreset::LargeV3Turbo
    } else if name.contains("large-v3") {
        DtwModelPreset::LargeV3
    } else if name.contains("medium") {
        if en {
            DtwModelPreset::MediumEn
        } else {
            DtwModelPreset::Medium
        }
    } else if name.contains("small") {
        if en {
            DtwModelPreset::SmallEn
        } else {
            DtwModelPreset::Small
        }
    } else if name.contains("base") {
        if en {
            DtwModelPreset::BaseEn
        } else {
            DtwModelPreset::Base
        }
    } else if name.contains("tiny") {
        if en {
            DtwModelPreset::TinyEn
        } else {
            DtwModelPreset::Tiny
        }
    } else {
        return None;
    })
}

impl Whisper {
    /// Loads a model. `dtw`: word times from the attention alignment (more precise).
    pub fn load(model: &Path, dtw: bool) -> Result<Self, String> {
        let name = model
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let preset = dtw.then(|| dtw_preset(&name)).flatten();
        let use_dtw = preset.is_some();
        let mut params = WhisperContextParameters::default();
        if let Some(model_preset) = preset {
            params.dtw_parameters(DtwParameters {
                mode: DtwMode::ModelPreset { model_preset },
                ..Default::default()
            });
        }
        let ctx = WhisperContext::new_with_params(
            model.to_str().ok_or("Model path is not valid UTF-8")?,
            params,
        )
        .map_err(|e| format!("Loading model: {e}"))?;
        Ok(Self {
            ctx,
            name,
            dtw: use_dtw,
        })
    }

    pub fn engine(&self) -> String {
        format!("whisper.cpp {}", self.name)
    }

    /// Transcribes 16 kHz mono samples; word times are shifted by `offset` seconds.
    /// Returns the words and the language Whisper detected.
    pub fn words(
        &self,
        samples: &[f32],
        offset: f64,
        language: Option<&str>,
        prompt: Option<&str>,
        threads: usize,
    ) -> Result<(Vec<Word>, Option<String>), String> {
        let mut state = self.ctx.create_state().map_err(|e| e.to_string())?;
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_n_threads(threads.max(1) as _);
        params.set_language(Some(language.unwrap_or("auto")));
        params.set_translate(false);
        params.set_token_timestamps(true);
        params.set_max_len(1);
        params.set_split_on_word(true);
        params.set_suppress_blank(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        if let Some(prompt) = prompt {
            params.set_initial_prompt(prompt);
        }
        // Whisper always encodes a 30 s window (1500 frames). For a short phrase,
        // encode only what is there plus a second: about 4x faster, same text.
        let length = samples.len() as f64 / WHISPER_RATE as f64;
        if length < 28.0 {
            let frames = ((length + 1.0) / 30.0 * 1500.0).ceil() as i32;
            params.set_audio_ctx(frames.clamp(256, 1500));
        }
        state
            .full(params, samples)
            .map_err(|e| format!("Transcription: {e}"))?;

        let eot = self.ctx.token_eot();
        let length = samples.len() as f64 / WHISPER_RATE as f64;
        let mut words: Vec<Word> = Vec::new();
        for segment in state.as_iter() {
            let text = segment.to_str_lossy().map_err(|e| e.to_string())?;
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let mut start = segment.start_timestamp() as f64 / 100.0;
            let mut end = segment.end_timestamp() as f64 / 100.0;
            if self.dtw {
                // First text token's aligned time: when the word is actually heard.
                let aligned = (0..segment.n_tokens())
                    .filter_map(|i| segment.get_token(i))
                    .map(|t| t.token_data())
                    .find(|d| d.id < eot && d.t_dtw >= 0)
                    .map(|d| d.t_dtw as f64 / 100.0);
                if let Some(t) = aligned {
                    start = t;
                    end = end.max(t);
                }
            }
            start = start.clamp(0.0, length);
            end = end.clamp(start, length);
            words.push(Word {
                w: text.to_string(),
                start: offset + start,
                end: offset + end,
            });
        }
        // DTW gives starts; a word ends where the next one starts.
        if self.dtw {
            for i in 1..words.len() {
                let next = words[i].start;
                if words[i - 1].end > next || words[i - 1].end < words[i - 1].start {
                    words[i - 1].end = next.max(words[i - 1].start);
                }
            }
        }
        let detected =
            whisper_rs::get_lang_str(state.full_lang_id_from_state()).map(str::to_string);
        Ok((words, detected))
    }
}

pub fn default_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(8)
}

/// Transcribes a whole recording at once with a local whisper.cpp model.
/// `prompt`: vocabulary given to Whisper as context, so proper nouns are spelled right.
pub fn local(
    model: &Path,
    samples: &[f32],
    language: Option<&str>,
    prompt: Option<&str>,
) -> Result<Transcript, String> {
    let whisper = Whisper::load(model, false)?;
    let (words, detected) = whisper.words(samples, 0.0, language, prompt, default_threads())?;
    Ok(Transcript {
        words,
        language: language.map(str::to_string).or(detected),
        engine: whisper.engine(),
    })
}

/// Transcribes phrase by phrase, as the live transcriber does during a review.
pub fn local_by_phrase(
    model: &Path,
    samples: &[f32],
    language: Option<&str>,
    prompt: Option<&str>,
    dtw: bool,
) -> Result<Transcript, String> {
    let whisper = Whisper::load(model, dtw)?;
    let mut segmenter = vr_core::segment::Segmenter::new(WHISPER_RATE);
    let mut segments = segmenter.push(samples);
    segments.extend(segmenter.flush());
    let mut words = Vec::new();
    let mut language = language.map(str::to_string);
    for s in segments {
        let offset = s.start as f64 / WHISPER_RATE as f64;
        let (w, detected) = whisper.words(
            &s.samples,
            offset,
            language.as_deref(),
            prompt,
            default_threads(),
        )?;
        if language.is_none() && w.len() >= 3 {
            language = detected;
        }
        words.extend(w);
    }
    Ok(Transcript {
        words,
        language,
        engine: whisper.engine(),
    })
}

#[derive(Deserialize)]
struct GroqWord {
    word: String,
    start: f64,
    end: f64,
}

#[derive(Deserialize)]
struct GroqResponse {
    #[serde(default)]
    words: Vec<GroqWord>,
    language: Option<String>,
}

const GROQ_MODEL: &str = "whisper-large-v3-turbo";

/// Transcribes with Groq's Whisper API, using the user's own key.
pub fn groq(
    key: &str,
    samples: &[f32],
    language: Option<&str>,
    prompt: Option<&str>,
) -> Result<Transcript, String> {
    let wav = encode_wav_16k(samples)?;
    let part = reqwest::blocking::multipart::Part::bytes(wav)
        .file_name("review.wav")
        .mime_str("audio/wav")
        .map_err(|e| e.to_string())?;
    let mut form = reqwest::blocking::multipart::Form::new()
        .part("file", part)
        .text("model", GROQ_MODEL)
        .text("response_format", "verbose_json")
        .text("timestamp_granularities[]", "word");
    if let Some(lang) = language {
        form = form.text("language", lang.to_string());
    }
    if let Some(prompt) = prompt {
        form = form.text("prompt", prompt.to_string());
    }
    let response = reqwest::blocking::Client::new()
        .post("https://api.groq.com/openai/v1/audio/transcriptions")
        .bearer_auth(key)
        .multipart(form)
        .timeout(std::time::Duration::from_secs(120))
        .send()
        .map_err(|e| format!("Groq request: {e}"))?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().unwrap_or_default();
        return Err(format!("Groq error {status}: {body}"));
    }
    let parsed: GroqResponse = response.json().map_err(|e| format!("Groq response: {e}"))?;
    Ok(Transcript {
        words: parsed
            .words
            .into_iter()
            .map(|w| Word {
                w: w.word,
                start: w.start,
                end: w.end,
            })
            .collect(),
        language: language.map(str::to_string).or(parsed.language),
        engine: format!("groq {GROQ_MODEL}"),
    })
}

/// 16-bit PCM mono WAV in memory (smaller upload than float).
fn encode_wav_16k(samples: &[f32]) -> Result<Vec<u8>, String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: WHISPER_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec).map_err(|e| e.to_string())?;
        for &s in samples {
            let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            writer.write_sample(v).map_err(|e| e.to_string())?;
        }
        writer.finalize().map_err(|e| e.to_string())?;
    }
    Ok(cursor.into_inner())
}
