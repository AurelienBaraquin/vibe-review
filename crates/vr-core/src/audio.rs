//! Audio helpers: mono mixdown and resampling to the 16 kHz Whisper expects.

/// Sample rate expected by Whisper.
pub const WHISPER_RATE: u32 = 16_000;

/// Averages interleaved channels into one.
pub fn to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    interleaved
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
        .collect()
}

/// Root mean square level of a block of samples (0.0 ..= 1.0 for normal audio).
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        1.0
    } else {
        let px = std::f64::consts::PI * x;
        px.sin() / px
    }
}

/// Band-limited resampling with a Hann-windowed sinc kernel.
/// When downsampling, the kernel also low-passes below the new Nyquist frequency
/// so that high frequencies do not fold back into speech.
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let ratio = from as f64 / to as f64; // input samples per output sample
    let cutoff = (to as f64 / from as f64).min(1.0); // relative to input Nyquist
    let half_width = (8.0 / cutoff).ceil() as i64; // kernel half width, in input samples
    let out_len = ((input.len() as f64) / ratio).floor() as usize;

    let mut out = Vec::with_capacity(out_len);
    for n in 0..out_len {
        let center = n as f64 * ratio;
        let first = (center.floor() as i64 - half_width + 1).max(0);
        let last = (center.floor() as i64 + half_width).min(input.len() as i64 - 1);
        let mut acc = 0.0f64;
        for k in first..=last {
            let d = center - k as f64;
            let window = 0.5 + 0.5 * (std::f64::consts::PI * d / half_width as f64).cos();
            acc += input[k as usize] as f64 * cutoff * sinc(cutoff * d) * window;
        }
        out.push(acc as f32);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, rate: u32, seconds: f64) -> Vec<f32> {
        let n = (rate as f64 * seconds) as usize;
        (0..n)
            .map(|i| (2.0 * std::f64::consts::PI * freq * i as f64 / rate as f64).sin() as f32)
            .collect()
    }

    /// RMS of the middle part, away from edge effects.
    fn mid_rms(s: &[f32]) -> f32 {
        rms(&s[s.len() / 4..s.len() * 3 / 4])
    }

    #[test]
    fn mono_mixdown_averages_channels() {
        assert_eq!(to_mono(&[1.0, 0.0, 0.5, 0.5], 2), vec![0.5, 0.5]);
        assert_eq!(to_mono(&[0.3, 0.4], 1), vec![0.3, 0.4]);
    }

    #[test]
    fn downsampling_keeps_speech_band() {
        let input = sine(1000.0, 48_000, 1.0);
        let out = resample(&input, 48_000, WHISPER_RATE);
        assert_eq!(out.len(), 16_000);
        let expected = mid_rms(&sine(1000.0, WHISPER_RATE, 1.0));
        assert!((mid_rms(&out) - expected).abs() < 0.02, "{}", mid_rms(&out));
    }

    #[test]
    fn downsampling_removes_frequencies_above_nyquist() {
        // A 12 kHz tone cannot exist at 16 kHz; without filtering it would alias to 4 kHz.
        let out = resample(&sine(12_000.0, 48_000, 1.0), 48_000, WHISPER_RATE);
        assert!(mid_rms(&out) < 0.02, "{}", mid_rms(&out));
    }

    #[test]
    fn handles_44_1_khz() {
        let out = resample(&sine(440.0, 44_100, 0.5), 44_100, WHISPER_RATE);
        assert_eq!(out.len(), 8_000);
        assert!((mid_rms(&out) - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.02);
    }

    #[test]
    fn same_rate_is_identity() {
        assert_eq!(resample(&[0.1, 0.2], 16_000, 16_000), vec![0.1, 0.2]);
    }
}
