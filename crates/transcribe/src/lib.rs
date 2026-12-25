//! Speech to text on the user's own computer.
//!
//! [`transcribe`] reads an audio file (whatever its name says, the content decides the format),
//! brings it to the 16 kHz mono that Whisper hears, and writes what is said in it as timed
//! segments. Nothing leaves the computer: the model is a folder of files the caller has.
//!
//! The parts: [`audio`] reads and resamples the file a little at a time, so a recording of
//! hours does not sit in memory; [`mel`] is the filter bank the models were trained with;
//! [`decoder`] is the text half of the model, written here so that a new word costs one step
//! (candle's own recomputes the sentence for every word); [`sampling`] is Whisper's rules for
//! which token may follow which, and how a window's tokens become segments.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod audio;
pub mod decoder;
pub mod mel;
pub mod models;
pub mod sampling;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::whisper::{self as whisper, Config};
use tokenizers::Tokenizer;

/// What went wrong, in words for the person who asked.
#[derive(Debug)]
pub enum Error {
    /// The file could not be opened or read.
    Io(std::io::Error),
    /// The file is not audio this can read, or is beyond the limits.
    Audio(String),
    /// The model's files are missing, damaged, or not a Whisper model.
    Model(String),
    /// The caller asked to stop.
    Cancelled,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Audio(e) | Error::Model(e) => f.write_str(e),
            Error::Cancelled => f.write_str("stopped"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<candle_core::Error> for Error {
    fn from(e: candle_core::Error) -> Self {
        Error::Model(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Whisper hears 16 000 samples a second.
pub const RATE: usize = whisper::SAMPLE_RATE;
/// It hears 30 seconds at a time.
pub const WINDOW: usize = whisper::N_SAMPLES;

/// A model's own tokens, by number.
#[derive(Debug, Clone)]
pub struct Tokens {
    pub sot: u32,
    pub eot: u32,
    pub transcribe: u32,
    pub no_timestamps: u32,
    /// `<|0.00|>`; each one after it is 0.02 s later.
    pub timestamp_begin: u32,
    pub no_speech: Option<u32>,
    /// The language tokens, `<|en|>` and on, with their codes.
    pub languages: Vec<(u32, String)>,
}

/// A Whisper model in memory.
pub struct Model {
    config: Config,
    encoder: whisper::model::AudioEncoder,
    decoder: decoder::Decoder,
    tokenizer: Tokenizer,
    tokens: Tokens,
    filters: Vec<f32>,
    /// Tokens that may never be written: the model's own list.
    suppressed: Vec<bool>,
}

/// A model file larger than this is not read (the largest Whisper is about 3 GB).
const MAX_MODEL_BYTES: u64 = 8 << 30;

impl Model {
    /// Loads the model in `dir`: `config.json`, `tokenizer.json` and `model.safetensors`, as
    /// the `openai/whisper-…` repositories have them.
    pub fn load(dir: &Path) -> Result<Self> {
        let missing = |name: &str, e: &dyn std::fmt::Display| Error::Model(format!("{name}: {e}"));
        let config = std::fs::read_to_string(dir.join("config.json")).map_err(|e| missing("config.json", &e))?;
        let config: Config = serde_json::from_str(&config).map_err(|e| missing("config.json", &e))?;
        let tokenizer = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| missing("tokenizer.json", &e))?;
        let weights = dir.join("model.safetensors");
        let size = std::fs::metadata(&weights).map_err(|e| missing("model.safetensors", &e))?.len();
        if size > MAX_MODEL_BYTES {
            return Err(Error::Model("model.safetensors is too large to be a Whisper model".into()));
        }
        let device = Device::Cpu;
        let tensors = candle_core::safetensors::load(&weights, &device).map_err(|e| missing("model.safetensors", &e))?;
        let vb = VarBuilder::from_tensors(tensors, DType::F32, &device);
        Self::from_parts(config, tokenizer, &vb)
    }

    /// The model from its configuration, vocabulary and weights.
    pub fn from_parts(config: Config, tokenizer: Tokenizer, vb: &VarBuilder) -> Result<Self> {
        check(&config)?;
        // candle's encoder is used as it is; only the whole model can be loaded from outside,
        // and its decoder shares its weights with ours, so nothing is held twice.
        let encoder = whisper::model::Whisper::load(vb, config.clone())?.encoder;
        let decoder = decoder::Decoder::load(&vb.pp("model.decoder"), &config)?;
        let tokens = tokens_of(&tokenizer, config.vocab_size)?;
        let mut suppressed = vec![false; config.vocab_size];
        for &t in &config.suppress_tokens {
            if let Some(s) = suppressed.get_mut(t as usize) {
                *s = true;
            }
        }
        let filters = mel::filters(config.num_mel_bins);
        Ok(Self { config, encoder, decoder, tokenizer, tokens, filters, suppressed })
    }

    /// The codes of the languages the model knows.
    pub fn languages(&self) -> impl Iterator<Item = &str> {
        self.tokens.languages.iter().map(|(_, code)| code.as_str())
    }
}

/// A configuration this can run: sizes within what a Whisper model has, so that a damaged file
/// cannot ask for an allocation of any size.
fn check(c: &Config) -> Result<()> {
    let ok = (1..=4096).contains(&c.d_model)
        && (1..=256).contains(&c.num_mel_bins)
        && (1..=64).contains(&c.encoder_layers)
        && (1..=64).contains(&c.decoder_layers)
        && (1..=64).contains(&c.encoder_attention_heads)
        && (1..=64).contains(&c.decoder_attention_heads)
        && c.d_model.is_multiple_of(c.encoder_attention_heads)
        && c.d_model.is_multiple_of(c.decoder_attention_heads)
        && (8..=4096).contains(&c.max_target_positions)
        && c.max_source_positions == whisper::N_FRAMES / 2
        && (1000..=200_000).contains(&c.vocab_size);
    if ok { Ok(()) } else { Err(Error::Model("config.json does not describe a Whisper model".into())) }
}

fn tokens_of(tokenizer: &Tokenizer, vocab: usize) -> Result<Tokens> {
    let id = |s: &str| tokenizer.token_to_id(s).filter(|t| (*t as usize) < vocab);
    let need = |s: &str| id(s).ok_or_else(|| Error::Model(format!("the vocabulary has no {s}")));
    let (sot, eot, transcribe, no_timestamps) =
        (need(whisper::SOT_TOKEN)?, need(whisper::EOT_TOKEN)?, need(whisper::TRANSCRIBE_TOKEN)?, need(whisper::NO_TIMESTAMPS_TOKEN)?);
    let translate = need(whisper::TRANSLATE_TOKEN)?;
    let timestamp_begin = no_timestamps.saturating_add(1);
    if timestamp_begin as usize >= vocab || sot >= translate {
        return Err(Error::Model("the vocabulary is not Whisper's".into()));
    }
    // The language tokens sit between <|startoftranscript|> and <|translate|>.
    let languages = (sot + 1..translate)
        .filter_map(|t| {
            let name = tokenizer.id_to_token(t)?;
            let code = name.strip_prefix("<|")?.strip_suffix("|>")?;
            Some((t, code.to_string()))
        })
        .collect();
    let no_speech = whisper::NO_SPEECH_TOKENS.iter().find_map(|s| id(s));
    Ok(Tokens { sot, eot, transcribe, no_timestamps, timestamp_begin, no_speech, languages })
}

/// How to transcribe.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The language spoken, as Whisper's code (`id`, `en`, `ms`); none: the model listens to
    /// the first speech and decides.
    pub language: Option<String>,
    /// Set to stop: the transcription ends with [`Error::Cancelled`].
    pub cancel: Option<Arc<AtomicBool>>,
    /// Stop after this many seconds of audio (a sample of a long recording); none: all of it.
    pub limit: Option<f32>,
}

/// A stretch of speech and when it was said, in seconds from the start of the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub start: f32,
    pub end: f32,
    pub text: String,
}

/// What was said in a file.
#[derive(Debug, Clone, Default)]
pub struct Transcript {
    /// The language it was transcribed as (Whisper's code); empty when nothing was said.
    pub language: String,
    pub segments: Vec<Segment>,
    /// How long the audio is.
    pub seconds: f32,
    /// Pieces of the file that could not be read and were left out.
    pub skipped_packets: u32,
}

impl Transcript {
    /// The text alone, a segment a line.
    pub fn text(&self) -> String {
        self.segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("\n")
    }
}

/// How far a transcription is: seconds done, and of how many when the file says its length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    pub done: f32,
    pub total: Option<f32>,
}

/// Writes what is said in the audio file at `path`. `progress` is told after each window.
pub fn transcribe(model: &mut Model, path: &Path, options: &Options, progress: &mut dyn FnMut(Progress)) -> Result<Transcript> {
    let mut stream = audio::Stream::open(path)?;
    transcribe_stream(model, &mut stream, options, progress)
}

/// [`transcribe`] for audio already open.
pub fn transcribe_stream(model: &mut Model, stream: &mut audio::Stream, options: &Options, progress: &mut dyn FnMut(Progress)) -> Result<Transcript> {
    let cancelled = || options.cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed));
    let mut language = match &options.language {
        Some(code) => {
            let found = model.tokens.languages.iter().find(|(_, c)| c == code).map(|(t, _)| *t);
            Some(found.ok_or_else(|| Error::Model(format!("the model does not know the language {code}")))?)
        }
        None => None,
    };
    let mut out = Transcript::default();
    // Where the window starts, in samples from the start of the file.
    let mut at = 0usize;
    loop {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        if options.limit.is_some_and(|l| at as f32 / RATE as f32 >= l) {
            break;
        }
        stream.fill(WINDOW)?;
        let have = stream.buffer().len().min(WINDOW);
        if have == 0 {
            break;
        }
        let window = sampling::window(model, &stream.buffer()[..have], &mut language, &cancelled)?;
        let start = at as f32 / RATE as f32;
        let length = have as f32 / RATE as f32;
        for s in window.segments {
            out.segments.push(Segment { start: start + s.start.min(length), end: start + s.end.min(length), text: s.text });
        }
        // Go on from where the last whole segment ended; at least a second, at most the window.
        let advance = ((window.advance * RATE as f32) as usize).clamp(RATE, WINDOW).min(have);
        stream.consume(advance);
        at = at.saturating_add(advance);
        progress(Progress { done: at as f32 / RATE as f32, total: stream.seconds() });
        if have < WINDOW && advance >= have {
            break;
        }
    }
    out.language = language.and_then(|t| model.tokens.languages.iter().find(|(id, _)| *id == t)).map(|(_, c)| c.clone()).unwrap_or_default();
    out.seconds = at as f32 / RATE as f32;
    out.skipped_packets = stream.skipped();
    Ok(out)
}

/// The mel spectrogram of one window (shorter ones are padded with silence), as the encoder
/// takes it.
fn mel_of(model: &Model, samples: &[f32]) -> Result<Tensor> {
    let mut padded = samples.get(..samples.len().min(WINDOW)).unwrap_or_default().to_vec();
    padded.resize(WINDOW, 0.0);
    let bins = model.config.num_mel_bins;
    let mel = whisper::audio::pcm_to_mel(&model.config, &padded, &model.filters);
    let frames = mel.len() / bins;
    if frames < whisper::N_FRAMES {
        return Err(Error::Model("the spectrogram is shorter than a window".into()));
    }
    Ok(Tensor::from_vec(mel, (1, bins, frames), &Device::Cpu)?.narrow(2, 0, whisper::N_FRAMES)?)
}

#[cfg(test)]
mod tests;
