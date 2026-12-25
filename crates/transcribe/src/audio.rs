//! An audio file as Whisper hears it: one channel, 16 000 samples a second, read a little at a
//! time so that hours of recording never sit in memory at once.
//!
//! The content decides the format, not the file's name (a phone's `.mp3` is often AAC in an MP4
//! box). A piece of the file that cannot be decoded is left out and counted, and the rest is
//! still read: one damaged packet at the start of a two-hour recording must not lose the
//! meeting.

use std::path::Path;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::{Error, RATE, Result};

/// Audio longer than this is not read on (twelve hours).
pub const MAX_SECONDS: usize = 12 * 60 * 60;
/// This many pieces in a row that cannot be decoded: the file is not what it says.
const MAX_BAD_RUN: u32 = 2000;
const MAX_CHANNELS: usize = 32;
const RATES: std::ops::RangeInclusive<u32> = 4_000..=384_000;

/// A file being read.
pub struct Stream {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    channels: usize,
    resampler: Resampler,
    /// Samples at 16 kHz not yet taken.
    ready: Vec<f32>,
    /// One packet's samples, channel after channel within a frame.
    packet: Vec<f32>,
    mono: Vec<f32>,
    ended: bool,
    skipped: u32,
    bad_run: u32,
    /// Samples at 16 kHz produced so far.
    produced: usize,
    seconds: Option<f32>,
}

fn audio(e: impl std::fmt::Display) -> Error {
    Error::Audio(format!("This file cannot be read as audio ({e})."))
}

impl Stream {
    /// Opens the audio file at `path`.
    pub fn open(path: &Path) -> Result<Self> {
        let file = std::fs::File::open(path)?;
        if !file.metadata()?.is_file() {
            return Err(Error::Audio("This is not a file.".into()));
        }
        let source = MediaSourceStream::new(Box::new(file), Default::default());
        // No hint from the name: the content decides.
        let format =
            symphonia::default::get_probe().probe(&Hint::new(), source, FormatOptions::default(), MetadataOptions::default()).map_err(audio)?;
        let track = format.default_track(TrackType::Audio).ok_or_else(|| audio("it has no sound"))?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(|| audio("it has no sound"))?.clone();
        let rate = params.sample_rate.filter(|r| RATES.contains(r)).ok_or_else(|| audio("its sample rate is not one this reads"))?;
        let channels = params.channels.as_ref().map_or(1, |c| c.count());
        if !(1..=MAX_CHANNELS).contains(&channels) {
            return Err(audio("it has too many channels"));
        }
        let seconds = track.num_frames.map(|n| n as f32 / rate as f32).filter(|s| s.is_finite() && *s > 0.0);
        let id = track.id;
        let decoder = symphonia::default::get_codecs().make_audio_decoder(&params, &AudioDecoderOptions::default()).map_err(audio)?;
        Ok(Self {
            format,
            decoder,
            track: id,
            channels,
            resampler: Resampler::new(rate),
            ready: Vec::new(),
            packet: Vec::new(),
            mono: Vec::new(),
            ended: false,
            skipped: 0,
            bad_run: 0,
            produced: 0,
            seconds,
        })
    }

    /// How long the file says it is, when it says.
    pub fn seconds(&self) -> Option<f32> {
        self.seconds
    }

    /// Pieces of the file that could not be decoded and were left out.
    pub fn skipped(&self) -> u32 {
        self.skipped
    }

    /// The samples read and not yet taken.
    pub fn buffer(&self) -> &[f32] {
        &self.ready
    }

    /// Takes the first `n` samples away.
    pub fn consume(&mut self, n: usize) {
        self.ready.drain(..n.min(self.ready.len()));
    }

    /// Reads on until `want` samples are ready, or the file ends.
    pub fn fill(&mut self, want: usize) -> Result<()> {
        while self.ready.len() < want && !self.ended {
            self.read_packet()?;
        }
        Ok(())
    }

    fn end(&mut self) {
        if !self.ended {
            self.ended = true;
            self.resampler.finish(&mut self.ready);
        }
    }

    fn read_packet(&mut self) -> Result<()> {
        if self.produced >= MAX_SECONDS * RATE {
            self.end();
            return Ok(());
        }
        let packet = match self.format.next_packet() {
            Ok(Some(p)) => p,
            // The end, or a file cut short: what was read stands.
            Ok(None) | Err(_) => {
                self.end();
                return Ok(());
            }
        };
        if packet.track_id != self.track {
            return Ok(());
        }
        match self.decoder.decode(&packet) {
            Ok(decoded) => {
                self.bad_run = 0;
                self.packet.resize(decoded.samples_interleaved(), 0.0);
                decoded.copy_to_slice_interleaved(&mut self.packet);
                let channels = self.channels;
                self.mono.clear();
                self.mono.extend(self.packet.chunks_exact(channels).map(|frame| {
                    let sum: f32 = frame.iter().map(|s| if s.is_finite() { *s } else { 0.0 }).sum();
                    sum / channels as f32
                }));
                let before = self.ready.len();
                self.resampler.push(&self.mono, &mut self.ready);
                self.produced = self.produced.saturating_add(self.ready.len() - before);
            }
            // A damaged piece: left out, and the decoder starts afresh on the next.
            Err(_) => {
                self.skipped = self.skipped.saturating_add(1);
                self.bad_run += 1;
                if self.bad_run > MAX_BAD_RUN {
                    return Err(audio("too much of it is damaged"));
                }
                self.decoder.reset();
            }
        }
        Ok(())
    }
}

/// From any sample rate to 16 kHz: each output sample is a windowed-sinc average of the input
/// around its moment, low-passed below the lower of the two rates' half so that what a
/// microphone recorded above 8 kHz does not fold down into the speech.
pub struct Resampler {
    /// Input samples an output sample.
    step: f64,
    /// The low-pass, as a fraction of the input's rate.
    cutoff: f64,
    /// The kernel reaches this many input samples either way.
    reach: usize,
    /// Input not yet done with, and how many input samples before it were let go.
    held: Vec<f32>,
    gone: u64,
    /// How many output samples were written: the next one's moment is worked out from this
    /// count, not added up, so that the pieces the input comes in change nothing.
    written: u64,
    same: bool,
}

impl Resampler {
    pub fn new(rate: u32) -> Self {
        let step = f64::from(rate) / RATE as f64;
        let cutoff = (1.0 / step).min(1.0) * 0.95;
        // Sixteen zero crossings of the low-pass either way.
        let reach = (16.0 / cutoff).ceil() as usize;
        // Silence before the first sample, for the kernel to reach back into.
        Self { step, cutoff, reach, held: vec![0.0; reach], gone: 0, written: 0, same: rate as usize == RATE }
    }

    fn weight(&self, x: f64) -> f64 {
        let reach = self.reach as f64;
        if x.abs() >= reach {
            return 0.0;
        }
        let sinc = if x.abs() < 1e-9 { 1.0 } else { (std::f64::consts::PI * self.cutoff * x).sin() / (std::f64::consts::PI * self.cutoff * x) };
        let hann = 0.5 + 0.5 * (std::f64::consts::PI * x / reach).cos();
        sinc * hann
    }

    /// Takes more input and writes the output it settles.
    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.same {
            out.extend_from_slice(input);
            return;
        }
        self.held.extend_from_slice(input);
        self.run(out);
    }

    /// The input has ended: writes what is left.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        if self.same {
            return;
        }
        // What came before the end has its say; the kernel past the end sees silence.
        self.held.extend(std::iter::repeat_n(0.0, self.reach));
        self.run(out);
    }

    fn run(&mut self, out: &mut Vec<f32>) {
        let reach = self.reach;
        loop {
            // The next output's moment, in input samples from the start of `held`.
            let at = reach as f64 + self.written as f64 * self.step - self.gone as f64;
            let centre = at.floor() as usize;
            if centre.saturating_add(reach) >= self.held.len() {
                // Keep only what that output still reaches back to.
                let drop = centre.saturating_sub(reach).min(self.held.len());
                self.held.drain(..drop);
                self.gone += drop as u64;
                return;
            }
            let from = centre.saturating_sub(reach - 1);
            let (mut sum, mut total) = (0.0f64, 0.0f64);
            for (i, s) in self.held.iter().enumerate().skip(from).take(2 * reach) {
                let w = self.weight(i as f64 - at);
                sum += w * f64::from(*s);
                total += w;
            }
            out.push(if total.abs() > 1e-9 { (sum / total) as f32 } else { 0.0 });
            self.written += 1;
        }
    }
}
