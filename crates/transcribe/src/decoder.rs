//! The text half of a Whisper model, written out in plain arithmetic.
//!
//! candle's own decoder is given the whole sentence again for every new token, so a sentence of
//! n tokens costs n² steps, and each of its small steps goes through the tensor machinery. Here
//! a token is one row of numbers taken through the layers: every layer keeps the keys and values
//! of the tokens before it (and of the audio, which is the same for the whole window), and the
//! sums are plain loops over slices. The weights and the result are the same as candle's: a test
//! compares the two.

use candle_core::{Module, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::whisper::Config;

type R<T> = candle_core::Result<T>;

/// The sum of the products of two rows, eight at a time so that it is done in wide registers.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let (a8, a_rest) = a.as_chunks::<8>();
    let (b8, b_rest) = b.as_chunks::<8>();
    let mut lanes = [0f32; 8];
    for (x, y) in a8.iter().zip(b8) {
        for ((lane, x), y) in lanes.iter_mut().zip(x).zip(y) {
            *lane += x * y;
        }
    }
    let tail: f32 = a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum();
    lanes.iter().sum::<f32>() + tail
}

/// A table of weights, a row an output, with what is added to each.
struct Linear {
    weights: Vec<f32>,
    bias: Option<Vec<f32>>,
    inputs: usize,
}

impl Linear {
    fn load(vb: &VarBuilder, outputs: usize, inputs: usize, bias: bool) -> R<Self> {
        let weights = vb.get((outputs, inputs), "weight")?.flatten_all()?.to_vec1()?;
        let bias = if bias { Some(vb.get(outputs, "bias")?.to_vec1()?) } else { None };
        Ok(Self { weights, bias, inputs })
    }

    fn apply(&self, x: &[f32], out: &mut Vec<f32>) {
        out.clear();
        out.extend(self.weights.chunks_exact(self.inputs).map(|row| dot(row, x)));
        if let Some(bias) = &self.bias {
            for (o, b) in out.iter_mut().zip(bias) {
                *o += b;
            }
        }
    }

    /// The same for many rows at once, through candle (the audio's 1500 rows a window).
    fn tensor(&self, outputs: usize) -> R<candle_nn::Linear> {
        let weights = Tensor::from_slice(&self.weights, (outputs, self.inputs), &candle_core::Device::Cpu)?;
        let bias = match &self.bias {
            Some(b) => Some(Tensor::from_slice(b, outputs, &candle_core::Device::Cpu)?),
            None => None,
        };
        Ok(candle_nn::Linear::new(weights, bias))
    }
}

struct Norm {
    weight: Vec<f32>,
    bias: Vec<f32>,
}

impl Norm {
    fn load(vb: &VarBuilder, size: usize) -> R<Self> {
        Ok(Self { weight: vb.get(size, "weight")?.to_vec1()?, bias: vb.get(size, "bias")?.to_vec1()? })
    }

    fn apply(&self, x: &[f32], out: &mut Vec<f32>) {
        let n = x.len().max(1) as f32;
        let mean = x.iter().sum::<f32>() / n;
        let var = x.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n;
        let scale = 1.0 / (var + 1e-5).sqrt();
        out.clear();
        out.extend(x.iter().zip(&self.weight).zip(&self.bias).map(|((v, w), b)| (v - mean) * scale * w + b));
    }
}

struct Attention {
    query: Linear,
    key: Linear,
    value: Linear,
    out: Linear,
    heads: usize,
    size: usize,
    /// Keys and values of what is attended to, a row of `size` each.
    keys: Vec<f32>,
    values: Vec<f32>,
}

impl Attention {
    fn load(vb: &VarBuilder, size: usize, heads: usize) -> R<Self> {
        Ok(Self {
            query: Linear::load(&vb.pp("q_proj"), size, size, true)?,
            key: Linear::load(&vb.pp("k_proj"), size, size, false)?,
            value: Linear::load(&vb.pp("v_proj"), size, size, true)?,
            out: Linear::load(&vb.pp("out_proj"), size, size, true)?,
            heads,
            size,
            keys: Vec::new(),
            values: Vec::new(),
        })
    }

    /// `x` looks at the rows kept in `keys` and `values`: for each head, the values weighed by
    /// how well their keys answer the query.
    fn attend(&self, x: &[f32], work: &mut Work, out: &mut Vec<f32>) {
        let per = self.size / self.heads;
        // Whisper scales queries and keys by per^-1/4 each: together, per^-1/2.
        let scale = (per as f32).powf(-0.5);
        self.query.apply(x, &mut work.query);
        work.mixed.clear();
        work.mixed.resize(self.size, 0.0);
        for head in 0..self.heads {
            let span = head * per..(head + 1) * per;
            let Some(query) = work.query.get(span.clone()) else { continue };
            work.scores.clear();
            work.scores.extend(self.keys.chunks_exact(self.size).map(|row| row.get(span.clone()).map_or(0.0, |k| dot(query, k) * scale)));
            let max = work.scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let mut total = 0.0;
            for s in &mut work.scores {
                *s = (*s - max).exp();
                total += *s;
            }
            let Some(mixed) = work.mixed.get_mut(span.clone()) else { continue };
            for (score, row) in work.scores.iter().zip(self.values.chunks_exact(self.size)) {
                let w = score / total;
                if let Some(value) = row.get(span.clone()) {
                    for (m, v) in mixed.iter_mut().zip(value) {
                        *m += w * v;
                    }
                }
            }
        }
        self.out.apply(&work.mixed, out);
    }
}

/// Rows reused from token to token, so that a step allocates nothing.
#[derive(Default)]
struct Work {
    normed: Vec<f32>,
    query: Vec<f32>,
    row: Vec<f32>,
    mixed: Vec<f32>,
    scores: Vec<f32>,
    out: Vec<f32>,
    wide: Vec<f32>,
}

struct Block {
    own: Attention,
    own_norm: Norm,
    audio: Attention,
    audio_norm: Norm,
    wide: Linear,
    narrow: Linear,
    norm: Norm,
    /// Whether the audio's keys and values are worked out for this window.
    heard: bool,
}

impl Block {
    fn load(vb: &VarBuilder, size: usize, heads: usize) -> R<Self> {
        Ok(Self {
            own: Attention::load(&vb.pp("self_attn"), size, heads)?,
            own_norm: Norm::load(&vb.pp("self_attn_layer_norm"), size)?,
            audio: Attention::load(&vb.pp("encoder_attn"), size, heads)?,
            audio_norm: Norm::load(&vb.pp("encoder_attn_layer_norm"), size)?,
            wide: Linear::load(&vb.pp("fc1"), size * 4, size, true)?,
            narrow: Linear::load(&vb.pp("fc2"), size, size * 4, true)?,
            norm: Norm::load(&vb.pp("final_layer_norm"), size)?,
            heard: false,
        })
    }

    fn step(&mut self, x: &mut [f32], audio: &Tensor, work: &mut Work) -> R<()> {
        // The token looks at itself and at every token before it.
        self.own_norm.apply(x, &mut work.normed);
        self.own.key.apply(&work.normed, &mut work.row);
        self.own.keys.extend_from_slice(&work.row);
        self.own.value.apply(&work.normed, &mut work.row);
        self.own.values.extend_from_slice(&work.row);
        let normed = std::mem::take(&mut work.normed);
        let mut out = std::mem::take(&mut work.out);
        self.own.attend(&normed, work, &mut out);
        add(x, &out);
        // Then at the audio: its keys and values are worked out once a window, all rows at once.
        if !self.heard {
            let size = self.audio.size;
            self.audio.keys = self.audio.key.tensor(size)?.forward(audio)?.flatten_all()?.to_vec1()?;
            self.audio.values = self.audio.value.tensor(size)?.forward(audio)?.flatten_all()?.to_vec1()?;
            self.heard = true;
        }
        let mut normed = normed;
        self.audio_norm.apply(x, &mut normed);
        self.audio.attend(&normed, work, &mut out);
        add(x, &out);
        // Then through the wide layer and back.
        self.norm.apply(x, &mut normed);
        self.wide.apply(&normed, &mut work.wide);
        for v in &mut work.wide {
            *v = gelu(*v);
        }
        self.narrow.apply(&work.wide, &mut out);
        add(x, &out);
        work.normed = normed;
        work.out = out;
        Ok(())
    }
}

fn add(x: &mut [f32], y: &[f32]) {
    for (a, b) in x.iter_mut().zip(y) {
        *a += b;
    }
}

/// The smooth step the model was trained with (the tanh form, as candle's `gelu`).
fn gelu(x: f32) -> f32 {
    0.5 * x * (1.0 + ((2.0 / std::f32::consts::PI).sqrt() * (x + 0.044_715 * x * x * x)).tanh())
}

/// The decoder of a Whisper model.
pub struct Decoder {
    /// A row a token: also what turns the last layer's output back into tokens.
    tokens: Vec<f32>,
    /// A row a place in the sentence.
    places: Vec<f32>,
    blocks: Vec<Block>,
    norm: Norm,
    size: usize,
    /// How many tokens were given since [`Self::reset`].
    given: usize,
    most: usize,
    vocab: usize,
    work: Work,
}

impl Decoder {
    /// From the weights under `model.decoder`.
    pub fn load(vb: &VarBuilder, config: &Config) -> R<Self> {
        let (size, heads, most) = (config.d_model, config.decoder_attention_heads, config.max_target_positions);
        Ok(Self {
            tokens: vb.pp("embed_tokens").get((config.vocab_size, size), "weight")?.flatten_all()?.to_vec1()?,
            places: vb.get((most, size), "embed_positions.weight")?.flatten_all()?.to_vec1()?,
            blocks: (0..config.decoder_layers).map(|i| Block::load(&vb.pp(format!("layers.{i}")), size, heads)).collect::<R<_>>()?,
            norm: Norm::load(&vb.pp("layer_norm"), size)?,
            size,
            given: 0,
            most,
            vocab: config.vocab_size,
            work: Work::default(),
        })
    }

    /// A new window: nothing was given yet, and the audio is another.
    pub fn reset(&mut self) {
        self.given = 0;
        for b in &mut self.blocks {
            b.own.keys.clear();
            b.own.values.clear();
            b.heard = false;
        }
    }

    /// How many more tokens can be given.
    pub fn room(&self) -> usize {
        self.most.saturating_sub(self.given)
    }

    /// Gives the next token, with the encoder's output for the window (1, frames, size), and
    /// returns how likely each token of the vocabulary is to follow (unnormalised).
    pub fn step(&mut self, token: u32, audio: &Tensor) -> R<Vec<f32>> {
        let size = self.size;
        let row = |table: &[f32], i: usize| table.get(i * size..(i + 1) * size).map(<[f32]>::to_vec);
        let (Some(mut x), Some(place)) = (row(&self.tokens, token as usize), row(&self.places, self.given)) else {
            candle_core::bail!("the decoder was given more than it can hold");
        };
        if self.given >= self.most || token as usize >= self.vocab || audio.dims().last() != Some(&size) {
            candle_core::bail!("the decoder was given what it cannot take");
        }
        add(&mut x, &place);
        let mut work = std::mem::take(&mut self.work);
        for b in &mut self.blocks {
            b.step(&mut x, audio, &mut work)?;
        }
        self.given += 1;
        self.norm.apply(&x, &mut work.normed);
        let logits = project(&self.tokens, &work.normed, size);
        self.work = work;
        Ok(logits)
    }
}

/// How well `x` answers each row of the vocabulary's table: the table is large (tens of millions
/// of numbers), so its rows are shared out over the processor's cores.
fn project(table: &[f32], x: &[f32], size: usize) -> Vec<f32> {
    let rows = table.len() / size.max(1);
    let mut out = vec![0f32; rows];
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get).clamp(1, 8);
    let share = rows.div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        for (part, rows) in out.chunks_mut(share).zip(table.chunks(share * size)) {
            scope.spawn(move || {
                for (o, row) in part.iter_mut().zip(rows.chunks_exact(size)) {
                    *o = dot(row, x);
                }
            });
        }
    });
    out
}
