//! Builds a full review bundle from a WAV file, without microphone or hotkeys.
//! Useful to test transcription + alignment + the skill end to end.
//!
//! `cargo run --release --example review_from_wav -- <wav> <model> <out_dir> <t1> [t2 ...]`
//! Each `t` is the time (seconds) of a fake screenshot.

use std::path::PathBuf;

use vr_core::bundle::{
    capture_id, write_bundle, CaptureContext, Event, Meta, Point, BUNDLE_VERSION,
};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(
        args.len() >= 3,
        "usage: review_from_wav <wav> <model> <out_dir> [t...]"
    );
    let (wav, model, out) = (&args[0], PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let times: Vec<f64> = args[3..].iter().map(|t| t.parse().expect("time")).collect();

    let mut reader = hound::WavReader::open(wav).expect("wav");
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

    let (words, language) = vibe_review_lib::transcribe_local(
        &model,
        &audio,
        None,
        std::env::var("VR_PROMPT").ok().as_deref(),
    )
    .expect("transcription");

    std::fs::create_dir_all(out.join("captures")).unwrap();
    let mut events = Vec::new();
    for (i, t) in times.iter().enumerate() {
        let id = capture_id(i + 1);
        let file = format!("captures/{id}.png");
        // Placeholder image with a label-free colour per capture.
        let shade = 60 + (i as u8 * 50) % 180;
        image::RgbaImage::from_pixel(320, 180, image::Rgba([shade, 90, 200, 255]))
            .save(out.join(&file))
            .unwrap();
        events.push(Event::Capture {
            id,
            t: *t,
            file,
            raw_file: None,
            kind: Default::default(),
            cursor: Some(Point { x: 160, y: 90 }),
            context: CaptureContext {
                app: Some("example".into()),
                title: Some("Fake capture".into()),
                url: None,
                size: [320, 180],
                scale: 1.0,
            },
        });
    }

    let meta = Meta {
        version: BUNDLE_VERSION,
        id: out.file_name().unwrap().to_string_lossy().into_owned(),
        created: "example".into(),
        duration_s: audio.len() as f64 / vr_core::audio::WHISPER_RATE as f64,
        language,
        transcriber: format!(
            "whisper.cpp {}",
            model.file_name().unwrap().to_string_lossy()
        ),
        project: None,
        edited: false,
        events,
        words,
    };
    write_bundle(&out, &meta).unwrap();
    print!(
        "{}",
        std::fs::read_to_string(out.join("review.md")).unwrap()
    );
}
