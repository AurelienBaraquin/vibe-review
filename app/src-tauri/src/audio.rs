//! Microphone recording to a mono WAV file at the device's native rate.
//!
//! The cpal stream lives on its own thread (streams are not `Send` on every
//! platform). The audio callback only mixes to mono and hands blocks to a
//! writer thread, which writes the WAV and updates the voice level.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc,
    },
    thread::JoinHandle,
};

use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    FromSample, Sample, SampleFormat, SizedSample,
};
use vr_core::audio::{rms, to_mono};

/// Current voice level (RMS as f32 bits), read by the pill.
#[derive(Clone, Default)]
pub struct Level(Arc<AtomicU32>);

impl Level {
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
    fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Ordering::Relaxed);
    }
}

pub struct Recording {
    pub path: PathBuf,
    pub sample_rate: u32,
}

pub struct Recorder {
    stop_tx: mpsc::Sender<()>,
    stream_thread: JoinHandle<Result<(), String>>,
    writer_thread: JoinHandle<Result<(), String>>,
    path: PathBuf,
    sample_rate: u32,
    paused: Arc<AtomicBool>,
}

impl Recorder {
    /// Starts recording the default input device into `path`.
    /// `live` gets the microphone rate and may return a channel that receives
    /// every recorded block too (live transcription), paused time left out.
    pub fn start(
        path: &Path,
        level: Level,
        live: impl FnOnce(u32) -> Option<mpsc::Sender<Vec<f32>>>,
    ) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host.default_input_device().ok_or("No microphone found")?;
        let config = device
            .default_input_config()
            .map_err(|e| format!("Microphone config: {e}"))?;
        let sample_rate = config.sample_rate();
        let channels = config.channels() as usize;
        let format = config.sample_format();

        let spec = hound::WavSpec {
            channels: 1,
            sample_rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut writer =
            hound::WavWriter::create(path, spec).map_err(|e| format!("WAV file: {e}"))?;

        let live = live(sample_rate);
        let paused = Arc::new(AtomicBool::new(false));
        let (block_tx, block_rx) = mpsc::channel::<Vec<f32>>();
        let writer_paused = paused.clone();
        let writer_thread = std::thread::spawn(move || {
            for block in block_rx {
                // While paused, audio is dropped so the WAV timeline matches the
                // session clock (which excludes paused time).
                if writer_paused.load(Ordering::Relaxed) {
                    level.set(0.0);
                    continue;
                }
                level.set(rms(&block));
                for &s in &block {
                    writer.write_sample(s).map_err(|e| e.to_string())?;
                }
                if let Some(live) = &live {
                    let _ = live.send(block);
                }
            }
            level.set(0.0);
            writer.finalize().map_err(|e| e.to_string())
        });

        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let stream_thread = std::thread::spawn(move || {
            let stream = match format {
                SampleFormat::F32 => build::<f32>(&device, &config.into(), channels, block_tx),
                SampleFormat::I16 => build::<i16>(&device, &config.into(), channels, block_tx),
                SampleFormat::I32 => build::<i32>(&device, &config.into(), channels, block_tx),
                SampleFormat::U16 => build::<u16>(&device, &config.into(), channels, block_tx),
                other => Err(format!("Unsupported microphone format {other:?}")),
            };
            let stream = match stream.and_then(|s| {
                s.play().map_err(|e| e.to_string())?;
                Ok(s)
            }) {
                Ok(s) => s,
                Err(e) => {
                    let _ = ready_tx.send(Err(e.clone()));
                    return Err(e);
                }
            };
            let _ = ready_tx.send(Ok(()));
            let _ = stop_rx.recv();
            drop(stream); // drops the block sender → writer thread ends
            Ok(())
        });

        ready_rx
            .recv()
            .map_err(|_| "Microphone thread died".to_string())??;

        Ok(Self {
            stop_tx,
            stream_thread,
            writer_thread,
            path: path.to_path_buf(),
            sample_rate,
            paused,
        })
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    /// Stops recording and finalizes the WAV file.
    pub fn stop(self) -> Result<Recording, String> {
        let _ = self.stop_tx.send(());
        self.stream_thread
            .join()
            .map_err(|_| "Microphone thread panicked")??;
        self.writer_thread
            .join()
            .map_err(|_| "WAV writer panicked")??;
        Ok(Recording {
            path: self.path,
            sample_rate: self.sample_rate,
        })
    }
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    tx: mpsc::Sender<Vec<f32>>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    device
        .build_input_stream::<T, _, _>(
            *config,
            move |data: &[T], _| {
                let floats: Vec<f32> = data.iter().map(|&s| f32::from_sample(s)).collect();
                let _ = tx.send(to_mono(&floats, channels));
            },
            |err| eprintln!("[vibe-review] microphone error: {err}"),
            None,
        )
        .map_err(|e| format!("Microphone stream: {e}"))
}

/// Reads a mono WAV written by [`Recorder`] and returns 16 kHz samples for Whisper.
pub fn load_for_whisper(rec: &Recording) -> Result<Vec<f32>, String> {
    let mut reader = hound::WavReader::open(&rec.path).map_err(|e| e.to_string())?;
    let samples: Vec<f32> = reader
        .samples::<f32>()
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    Ok(vr_core::audio::resample(
        &samples,
        rec.sample_rate,
        vr_core::audio::WHISPER_RATE,
    ))
}
