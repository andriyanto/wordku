//! The mel filter bank Whisper's models were trained with: triangular filters evenly spaced on
//! the Slaney mel scale between 0 and 8 kHz, each normalised to unit area, over the 201 bins of
//! a 400-point transform at 16 kHz. Computed here, so no table file ships with the app.

const SAMPLE_RATE: f64 = 16_000.0;
const N_FFT: usize = 400;
/// The bins of the transform that the filters weigh.
pub const BINS: usize = N_FFT / 2 + 1;

/// Hertz to Slaney mels: linear below 1 kHz, logarithmic above.
fn hz_to_mel(hz: f64) -> f64 {
    if hz < 1000.0 { hz * 3.0 / 200.0 } else { 15.0 + (hz / 1000.0).ln() / (6.4f64.ln() / 27.0) }
}

fn mel_to_hz(mel: f64) -> f64 {
    if mel < 15.0 { mel * 200.0 / 3.0 } else { 1000.0 * ((mel - 15.0) * (6.4f64.ln() / 27.0)).exp() }
}

/// `n_mels` filters of [`BINS`] weights each, one filter after another.
pub fn filters(n_mels: usize) -> Vec<f32> {
    let (low, high) = (hz_to_mel(0.0), hz_to_mel(SAMPLE_RATE / 2.0));
    // The filters' corner frequencies: each filter rises from one to the next and falls to the
    // one after.
    let corners: Vec<f64> = (0..n_mels + 2).map(|i| mel_to_hz(low + (high - low) * i as f64 / (n_mels + 1) as f64)).collect();
    let mut out = vec![0f32; n_mels * BINS];
    for (mel, row) in out.chunks_mut(BINS).enumerate() {
        let (Some(&a), Some(&b), Some(&c)) = (corners.get(mel), corners.get(mel + 1), corners.get(mel + 2)) else { continue };
        let area = 2.0 / (c - a);
        for (bin, weight) in row.iter_mut().enumerate() {
            let hz = bin as f64 * SAMPLE_RATE / N_FFT as f64;
            let up = (hz - a) / (b - a);
            let down = (c - hz) / (c - b);
            *weight = (up.min(down).max(0.0) * area) as f32;
        }
    }
    out
}
