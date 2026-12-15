//! Speech → words with timestamps (SPEC TRX-01, TRX-02, TRX-03, TRX-06).
//!
//! - Local: whisper.cpp through `whisper-rs`, one segment per word
//!   (`max_len = 1` + `split_on_word`), which gives word-level timings.
//! - Groq: OpenAI-compatible API with `timestamp_granularities[]=word`.

use std::path::Path;

use serde::Deserialize;
use tauri::AppHandle;
use vr_core::{audio::WHISPER_RATE, Word};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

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
    let prompt = Some(settings.vocabulary.trim()).filter(|p| !p.is_empty());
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

/// Transcribes 16 kHz mono samples with a local whisper.cpp model.
/// `prompt`: vocabulary given to Whisper as context, so proper nouns are spelled right.
pub fn local(
    model: &Path,
    samples: &[f32],
    language: Option<&str>,
    prompt: Option<&str>,
) -> Result<Transcript, String> {
    let ctx = WhisperContext::new_with_params(
        model.to_str().ok_or("Model path is not valid UTF-8")?,
        WhisperContextParameters::default(),
    )
    .map_err(|e| format!("Loading model: {e}"))?;
    let mut state = ctx.create_state().map_err(|e| e.to_string())?;

    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(8);
    params.set_n_threads(threads as _);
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

    state
        .full(params, samples)
        .map_err(|e| format!("Transcription: {e}"))?;

    let mut words = Vec::new();
    for segment in state.as_iter() {
        let text = segment.to_str_lossy().map_err(|e| e.to_string())?;
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        words.push(Word {
            w: text.to_string(),
            start: segment.start_timestamp() as f64 / 100.0,
            end: segment.end_timestamp() as f64 / 100.0,
        });
    }
    let detected = whisper_rs::get_lang_str(state.full_lang_id_from_state()).map(str::to_string);
    let name = model
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(Transcript {
        words,
        language: language.map(str::to_string).or(detected),
        engine: format!("whisper.cpp {name}"),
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
