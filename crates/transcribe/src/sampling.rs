//! One window of audio into text: which token may follow which (Whisper's timestamp rules), when
//! a window is silence, and how its tokens become timed segments.

use candle_core::Tensor;

use crate::{Error, Model, RATE, Result, Tokens, WINDOW};

/// A timestamp token is this many seconds after the one before it.
const TICK: f32 = 0.02;
/// The first timestamp of a window is at most this far in (Whisper's `max_initial_timestamp`).
const FIRST_WITHIN: f32 = 1.0;
/// A window is silence when the model says so this surely and is this unsure of its text.
const NO_SPEECH: f32 = 0.6;
const UNSURE: f32 = -1.0;
/// The same few tokens over and over this many times is the model going round in circles.
const LOOPS: usize = 4;

/// A segment within its window: seconds from the window's start.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub start: f32,
    pub end: f32,
    pub text: String,
}

/// What a window gave.
#[derive(Debug, Clone, Default)]
pub struct Window {
    pub segments: Vec<Piece>,
    /// How many seconds of the window are done: the next one starts there.
    pub advance: f32,
}

fn softmax_at(logits: &[f32], at: usize) -> f32 {
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let sum: f32 = logits.iter().map(|l| (l - max).exp()).sum();
    logits.get(at).map_or(0.0, |l| (l - max).exp() / sum)
}

fn argmax(logits: &[f32]) -> Option<(usize, f32)> {
    logits.iter().copied().enumerate().filter(|(_, l)| !l.is_nan()).max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Whisper's rules for the next token, applied to `logits` in place. `written` is what was
/// written in this window so far (after the prompt).
pub fn allow(logits: &mut [f32], written: &[u32], tokens: &Tokens, suppressed: &[bool]) {
    let ts = tokens.timestamp_begin as usize;
    let eot = tokens.eot as usize;
    let forbid = |logits: &mut [f32], range: std::ops::Range<usize>| {
        if let Some(part) = logits.get_mut(range.start.min(range.end)..range.end) {
            part.fill(f32::NEG_INFINITY);
        }
    };
    let len = logits.len();
    for (l, s) in logits.iter_mut().zip(suppressed) {
        if *s {
            *l = f32::NEG_INFINITY;
        }
    }
    // Everything between the end-of-text token and the timestamps is a control token.
    forbid(logits, eot + 1..ts);
    let is_ts = |t: &u32| *t as usize >= ts;
    let last = written.last().is_some_and(is_ts);
    let before = written.len() < 2 || written.iter().rev().nth(1).is_some_and(is_ts);
    if last {
        if before {
            // Two timestamps, or a window's first: text comes next.
            forbid(logits, ts..len);
        } else {
            // A timestamp closed a segment: another opens the next, or the text ends.
            forbid(logits, 0..eot);
        }
    }
    // Time does not go back; and a new segment does not start where it would be empty.
    if let Some(&latest) = written.iter().rev().find(|t| is_ts(t)) {
        let from = if last && !before { latest as usize } else { latest as usize + 1 };
        forbid(logits, ts..from.min(len));
    }
    if written.is_empty() {
        // A window starts with a timestamp, near its beginning.
        forbid(logits, 0..ts);
        forbid(logits, (ts + (FIRST_WITHIN / TICK) as usize + 1).min(len)..len);
    }
    // When a timestamp is likelier than any text, it is a timestamp.
    let max = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if max.is_finite() {
        let mass = |part: &[f32]| part.iter().map(|l| (l - max).exp()).sum::<f32>();
        let times = logits.get(ts..).map_or(0.0, mass);
        let best_text = logits.get(..ts).map_or(0.0, |p| p.iter().map(|l| (l - max).exp()).fold(0.0, f32::max));
        if times > best_text {
            forbid(logits, 0..ts);
        }
    }
}

/// Whether the end of `written` is the same run of text tokens [`LOOPS`] times over.
fn going_in_circles(written: &[u32], tokens: &Tokens) -> Option<usize> {
    let text: Vec<(usize, u32)> = written.iter().copied().enumerate().filter(|(_, t)| *t < tokens.timestamp_begin).collect();
    (2..=12).find_map(|run| {
        let need = run * LOOPS;
        let tail = text.get(text.len().checked_sub(need)?..)?;
        let first = tail.get(..run)?;
        tail.chunks(run).all(|c| c.iter().map(|(_, t)| t).eq(first.iter().map(|(_, t)| t))).then(|| tail.get(run).map(|(i, _)| *i)).flatten()
    })
}

/// The tokens of a window as segments, and how far the window is done.
pub fn pieces(written: &[u32], tokens: &Tokens, seconds: f32, decode: &dyn Fn(&[u32]) -> String) -> Window {
    let ts = tokens.timestamp_begin;
    let time = |t: u32| ((t - ts) as f32 * TICK).min(seconds);
    let mut out = Window { segments: Vec::new(), advance: seconds };
    let (mut start, mut text) = (0.0f32, Vec::new());
    // Where the last closed segment ended, when a timestamp closed it.
    let mut closed = None;
    let push = |start: f32, end: f32, text: &mut Vec<u32>, out: &mut Window| {
        let said = decode(text).trim().to_string();
        text.clear();
        if !said.is_empty() {
            out.segments.push(Piece { start, end: end.max(start), text: said });
        }
    };
    for (i, &t) in written.iter().enumerate() {
        if t < ts {
            text.push(t);
            continue;
        }
        if text.is_empty() {
            start = time(t);
        } else {
            push(start, time(t), &mut text, &mut out);
            start = time(t);
            // A pair of timestamps: the speech goes on, and the next window starts here. A
            // single one at the very end means the window was heard to its end.
            closed = written.get(i + 1).is_some_and(|n| *n >= ts).then(|| time(t));
        }
    }
    if text.is_empty() {
        if let Some(at) = closed.filter(|at| *at > 0.0) {
            out.advance = at;
        }
    } else {
        // The text ran to the end of the window without a closing time.
        push(start, seconds, &mut text, &mut out);
    }
    out
}

/// Transcribes one window (at most [`WINDOW`] samples). `language` is the language token; when
/// none, the model decides from this window and it is set.
pub fn window(model: &mut Model, samples: &[f32], language: &mut Option<u32>, cancelled: &dyn Fn() -> bool) -> Result<Window> {
    let seconds = samples.len().min(WINDOW) as f32 / RATE as f32;
    let mel = crate::mel_of(model, samples)?;
    let audio: Tensor = model.encoder.forward(&mel, true)?;
    let tokens = model.tokens.clone();
    model.decoder.reset();
    let first = model.decoder.step(tokens.sot, &audio)?;
    let silent = tokens.no_speech.map_or(0.0, |t| softmax_at(&first, t as usize));
    let lang = match *language {
        Some(l) => l,
        None => {
            // The likeliest language token after <|startoftranscript|>.
            let best = tokens
                .languages
                .iter()
                .map(|(t, _)| (*t, first.get(*t as usize).copied().unwrap_or(f32::NEG_INFINITY)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            best.map(|(t, _)| t).ok_or_else(|| Error::Model("the model knows no language".into()))?
        }
    };
    model.decoder.step(lang, &audio)?;
    let mut logits = model.decoder.step(tokens.transcribe, &audio)?;
    let mut written: Vec<u32> = Vec::new();
    let mut sure = 0.0f32;
    // Half of what the decoder holds, as Whisper does: the other half is for a prompt.
    let most = (model.decoder.room() / 2).max(1);
    let mut cut = None;
    while written.len() < most {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        allow(&mut logits, &written, &tokens, &model.suppressed);
        let Some((next, _)) = argmax(&logits) else { break };
        sure += softmax_at(&logits, next).max(f32::MIN_POSITIVE).ln();
        if next as u32 == tokens.eot {
            break;
        }
        written.push(next as u32);
        if let Some(at) = going_in_circles(&written, &tokens) {
            cut = Some(at);
            break;
        }
        logits = model.decoder.step(next as u32, &audio)?;
    }
    let sure = sure / (written.len() + 1) as f32;
    if silent > NO_SPEECH && sure < UNSURE {
        return Ok(Window { segments: Vec::new(), advance: seconds });
    }
    // The language is settled by the first window in which something was said.
    if language.is_none() && written.iter().any(|t| *t < tokens.timestamp_begin) {
        *language = Some(lang);
    }
    let tokenizer = &model.tokenizer;
    let decode = |t: &[u32]| tokenizer.decode(t, true).unwrap_or_default();
    Ok(match cut {
        // Going round in circles: keep what came before, and hear the rest again from there.
        Some(at) => {
            let mut w = pieces(written.get(..at).unwrap_or_default(), &tokens, seconds, &decode);
            w.advance = seconds;
            w
        }
        None => pieces(&written, &tokens, seconds, &decode),
    })
}
