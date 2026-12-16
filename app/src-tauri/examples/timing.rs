//! Word-timing check: `cargo run --release --example timing -- <wav> <model> <onset>...`
//! `<onset>`: true start (s) of each spoken phrase in the WAV. For each way of
//! transcribing, prints the error between each onset and the first word found
//! after it (what decides where a marker lands), and the time taken.

use std::{path::PathBuf, time::Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let wav = PathBuf::from(args.next().expect("usage: timing <wav> <model> <onset>..."));
    let model = PathBuf::from(args.next().expect("model"));
    let onsets: Vec<f64> = args.map(|a| a.parse().expect("onset")).collect();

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
    let language = std::env::var("VR_LANG").ok();

    type Run = Box<dyn Fn() -> Result<(Vec<vr_core::Word>, Option<String>), String>>;
    let runs: Vec<(&str, Run)> = vec![
        ("whole file", {
            let (m, a, l) = (model.clone(), audio.clone(), language.clone());
            Box::new(move || vibe_review_lib::transcribe_local(&m, &a, l.as_deref(), None))
        }),
        ("by phrase", {
            let (m, a, l) = (model.clone(), audio.clone(), language.clone());
            Box::new(move || {
                vibe_review_lib::transcribe_by_phrase(&m, &a, l.as_deref(), None, false)
            })
        }),
        ("by phrase + DTW", {
            let (m, a, l) = (model.clone(), audio.clone(), language.clone());
            Box::new(move || {
                vibe_review_lib::transcribe_by_phrase(&m, &a, l.as_deref(), None, true)
            })
        }),
    ];
    if std::env::var("VR_LIVE").is_ok() {
        let (words, waited) =
            vibe_review_lib::live_from_samples(&model, &audio, vr_core::audio::WHISPER_RATE, None)
                .expect("live");
        let errors: Vec<f64> = onsets
            .iter()
            .filter_map(|&o| {
                words
                    .iter()
                    .find(|w| w.start >= o - 1.5)
                    .map(|w| w.start - o)
            })
            .collect();
        let mean = errors.iter().map(|e| e.abs()).sum::<f64>() / errors.len().max(1) as f64;
        println!("live: waited {waited:.1} s after the stop, mean |error| {mean:.2} s");
        println!(
            "  {}",
            words
                .iter()
                .map(|w| w.w.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        );
        return;
    }
    for (name, run) in runs {
        let t = Instant::now();
        let (words, _) = run().expect("transcription");
        let took = t.elapsed().as_secs_f64();
        let mut errors = Vec::new();
        for &onset in &onsets {
            if let Some(w) = words.iter().find(|w| w.start >= onset - 1.5) {
                errors.push(w.start - onset);
                println!(
                    "  {onset:6.2}s → '{}' at {:.2} ({:+.2})",
                    w.w,
                    w.start,
                    w.start - onset
                );
            }
        }
        if std::env::var("VR_PRINT").is_ok() {
            println!(
                "  {}",
                words
                    .iter()
                    .map(|w| w.w.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        let mean = errors.iter().map(|e| e.abs()).sum::<f64>() / errors.len().max(1) as f64;
        let max = errors.iter().map(|e| e.abs()).fold(0.0, f64::max);
        println!("{name}: {took:.1} s, mean |error| {mean:.2} s, max {max:.2} s\n");
    }
}
