//! Whisper benchmark (P0.6): `cargo run --release --example bench -- <wav> <model>...`
//! Prints the time and the transcript (with word timings) for each model.

use std::{path::PathBuf, time::Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let wav = PathBuf::from(args.next().expect("usage: bench <wav> <model>..."));
    let models: Vec<PathBuf> = args.map(PathBuf::from).collect();
    // Optional vocabulary prompt, e.g. VR_PROMPT="Claude Code, Vibe Review."
    let prompt = std::env::var("VR_PROMPT").ok();

    let mut reader = hound::WavReader::open(&wav).expect("wav");
    let spec = reader.spec();
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().map(|s| s.unwrap()).collect(),
        hound::SampleFormat::Int => reader
            .samples::<i32>()
            .map(|s| s.unwrap() as f32 / (1i64 << (spec.bits_per_sample - 1)) as f32)
            .collect(),
    };
    let mono = vr_core::audio::to_mono(&samples, spec.channels as usize);
    let audio = vr_core::audio::resample(&mono, spec.sample_rate, vr_core::audio::WHISPER_RATE);
    let seconds = audio.len() as f64 / vr_core::audio::WHISPER_RATE as f64;
    println!("audio: {seconds:.1} s");

    for model in models {
        let t = Instant::now();
        let result = vibe_review_lib::transcribe_local(&model, &audio, None, prompt.as_deref());
        let elapsed = t.elapsed().as_secs_f64();
        match result {
            Ok((words, lang)) => {
                println!(
                    "\n== {} — {elapsed:.1} s ({:.2}x realtime), language {lang:?}, {} words",
                    model.file_name().unwrap().to_string_lossy(),
                    elapsed / seconds,
                    words.len()
                );
                let text: Vec<String> = words
                    .iter()
                    .map(|w| format!("{}[{:.2}]", w.w, w.start))
                    .collect();
                println!("{}", text.join(" "));
            }
            Err(e) => println!("\n== {model:?} failed: {e}"),
        }
    }
}
