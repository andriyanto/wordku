use std::collections::HashMap;

use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::whisper::{self as whisper, Config};

use super::audio::{Resampler, Stream};
use super::sampling::{allow, pieces};
use super::{Error, RATE, Tokens, decoder::Decoder, mel};

/// A small model's shape: two layers, 64 wide.
fn config() -> Config {
    Config {
        num_mel_bins: 80,
        max_source_positions: 1500,
        d_model: 64,
        encoder_attention_heads: 4,
        encoder_layers: 1,
        vocab_size: 1200,
        max_target_positions: 48,
        decoder_attention_heads: 4,
        decoder_layers: 2,
        suppress_tokens: vec![],
    }
}

/// Weights of that shape, drawn from a fixed seed so that the test is the same every run.
fn weights(c: &Config) -> HashMap<String, Tensor> {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.4
    };
    let mut map = HashMap::new();
    let mut put = |name: String, shape: &[usize]| {
        let n: usize = shape.iter().product();
        let data: Vec<f32> = (0..n).map(|_| next()).collect();
        map.insert(name, Tensor::from_vec(data, shape, &Device::Cpu).unwrap());
    };
    let d = c.d_model;
    let attention = |put: &mut dyn FnMut(String, &[usize]), at: &str| {
        for part in ["q_proj", "v_proj", "out_proj"] {
            put(format!("{at}.{part}.weight"), &[d, d]);
            put(format!("{at}.{part}.bias"), &[d]);
        }
        put(format!("{at}.k_proj.weight"), &[d, d]);
    };
    let norm = |put: &mut dyn FnMut(String, &[usize]), at: &str| {
        put(format!("{at}.weight"), &[d]);
        put(format!("{at}.bias"), &[d]);
    };
    for (side, layers, cross) in [("encoder", c.encoder_layers, false), ("decoder", c.decoder_layers, true)] {
        for i in 0..layers {
            let at = format!("model.{side}.layers.{i}");
            attention(&mut put, &format!("{at}.self_attn"));
            norm(&mut put, &format!("{at}.self_attn_layer_norm"));
            if cross {
                attention(&mut put, &format!("{at}.encoder_attn"));
                norm(&mut put, &format!("{at}.encoder_attn_layer_norm"));
            }
            put(format!("{at}.fc1.weight"), &[d * 4, d]);
            put(format!("{at}.fc1.bias"), &[d * 4]);
            put(format!("{at}.fc2.weight"), &[d, d * 4]);
            put(format!("{at}.fc2.bias"), &[d]);
            norm(&mut put, &format!("{at}.final_layer_norm"));
        }
        norm(&mut put, &format!("model.{side}.layer_norm"));
    }
    put("model.encoder.conv1.weight".into(), &[d, c.num_mel_bins, 3]);
    put("model.encoder.conv1.bias".into(), &[d]);
    put("model.encoder.conv2.weight".into(), &[d, d, 3]);
    put("model.encoder.conv2.bias".into(), &[d]);
    put("model.decoder.embed_tokens.weight".into(), &[c.vocab_size, d]);
    put("model.decoder.embed_positions.weight".into(), &[c.max_target_positions, d]);
    map
}

/// The decoder written here gives what candle's gives, token for token: the same weights, the
/// same audio, and a sentence long enough that what is kept between tokens matters.
#[test]
fn the_decoder_agrees_with_candles() {
    let c = config();
    let vb = VarBuilder::from_tensors(weights(&c), DType::F32, &Device::Cpu);
    let mut theirs = whisper::model::Whisper::load(&vb, c.clone()).unwrap();
    let mut ours = Decoder::load(&vb.pp("model.decoder"), &c).unwrap();
    // "Audio": what an encoder could have given, 40 frames of it.
    let audio: Vec<f32> = (0..40 * c.d_model).map(|i| ((i * 37 % 101) as f32 / 101.0 - 0.5) * 0.8).collect();
    let audio = Tensor::from_vec(audio, (1, 40, c.d_model), &Device::Cpu).unwrap();
    let sentence: Vec<u32> = (0..30).map(|i| (i * 131 + 7) % c.vocab_size as u32).collect();
    for round in 0..2 {
        // The second round is a new window: nothing of the first may be left.
        ours.reset();
        let mut worst = 0f32;
        for (i, &token) in sentence.iter().enumerate() {
            let mine = ours.step(token, &audio).unwrap();
            let given = Tensor::new(&sentence[..=i], &Device::Cpu).unwrap().unsqueeze(0).unwrap();
            let out = theirs.decoder.forward(&given, &audio, true).unwrap();
            let want: Vec<f32> = theirs.decoder.final_linear(&out.i((..1, i..)).unwrap()).unwrap().flatten_all().unwrap().to_vec1().unwrap();
            assert_eq!(mine.len(), want.len());
            let scale = want.iter().fold(0f32, |m, v| m.max(v.abs())).max(1.0);
            for (a, b) in mine.iter().zip(&want) {
                worst = worst.max((a - b).abs() / scale);
            }
            // And the likeliest token is the same one.
            let best = |v: &[f32]| v.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i);
            assert_eq!(best(&mine), best(&want), "round {round}, token {i}");
        }
        assert!(worst < 2e-4, "round {round}: the two differ by {worst}");
    }
    assert_eq!(ours.room(), c.max_target_positions - sentence.len());
    // More than it holds, or a token it does not have, is refused, not a crash.
    assert!(ours.step(c.vocab_size as u32, &audio).is_err());
    for _ in 0..c.max_target_positions {
        let _ = ours.step(1, &audio);
    }
    assert!(ours.step(1, &audio).is_err());
}

/// The filter bank is Whisper's: each filter a triangle of unit area, the first starting at
/// 0 Hz, the peaks going up to 8 kHz, and the published first weights.
#[test]
fn the_mel_filters_are_whispers() {
    let f = mel::filters(80);
    assert_eq!(f.len(), 80 * mel::BINS);
    let rows: Vec<&[f32]> = f.chunks(mel::BINS).collect();
    let peak = |row: &[f32]| row.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i).unwrap();
    let peaks: Vec<usize> = rows.iter().map(|r| peak(r)).collect();
    assert!(peaks.windows(2).all(|w| w[0] <= w[1]) && peaks[0] <= 2 && peaks[79] >= 190, "{peaks:?}");
    assert!(f.iter().all(|w| *w >= 0.0 && w.is_finite()));
    // The first filter peaks at its second bin (40 Hz) with the weight librosa gives, 0.0249.
    assert!((rows[0][1] - 0.024_86).abs() < 1e-4, "{}", rows[0][1]);
    assert_eq!(rows[0][0], 0.0);
    // 128 filters (the large models) are made the same way.
    assert_eq!(mel::filters(128).len(), 128 * mel::BINS);
}

/// A tone of `hz` for `seconds` at `rate`.
fn tone(hz: f32, rate: u32, seconds: f32) -> Vec<f32> {
    (0..(rate as f32 * seconds) as usize).map(|i| (i as f32 * hz * std::f32::consts::TAU / rate as f32).sin() * 0.5).collect()
}

fn resampled(input: &[f32], rate: u32, piece: usize) -> Vec<f32> {
    let mut r = Resampler::new(rate);
    let mut out = Vec::new();
    for part in input.chunks(piece) {
        r.push(part, &mut out);
    }
    r.finish(&mut out);
    out
}

/// How loud a signal is at `hz` (16 kHz samples).
fn level(samples: &[f32], hz: f32) -> f32 {
    let (mut re, mut im) = (0f32, 0f32);
    for (i, s) in samples.iter().enumerate() {
        let a = i as f32 * hz * std::f32::consts::TAU / RATE as f32;
        re += s * a.cos();
        im += s * a.sin();
    }
    2.0 * (re * re + im * im).sqrt() / samples.len() as f32
}

/// Other sample rates come to 16 kHz with the speech kept and what is above 8 kHz taken out
/// (it would fold down into the speech), the same whether the file comes in large pieces or
/// small ones.
#[test]
fn other_rates_come_to_16_khz() {
    for rate in [8_000u32, 22_050, 44_100, 48_000] {
        let out = resampled(&tone(440.0, rate, 1.0), rate, 4096);
        assert!((out.len() as i64 - RATE as i64).abs() < 40, "{rate}: {} samples for a second", out.len());
        let middle = &out[2000..14000];
        assert!((level(middle, 440.0) - 0.5).abs() < 0.02, "{rate}: a 440 Hz tone keeps its level: {}", level(middle, 440.0));
        // In pieces of any size, the same samples.
        let small = resampled(&tone(440.0, rate, 1.0), rate, 37);
        assert_eq!(out.len(), small.len(), "{rate}");
        assert!(out.iter().zip(&small).all(|(a, b)| (a - b).abs() < 1e-5), "{rate}: pieces change nothing");
    }
    // 12 kHz in a 48 kHz file is above what 16 kHz can carry: it is gone, not folded to 4 kHz.
    let out = resampled(&tone(12_000.0, 48_000, 1.0), 48_000, 4096);
    assert!(level(&out[2000..14000], 4_000.0) < 0.01, "{}", level(&out[2000..14000], 4_000.0));
    // 16 kHz passes as it is.
    let same = tone(300.0, 16_000, 0.25);
    assert_eq!(resampled(&same, 16_000, 999), same);
}

/// A WAV file: 16-bit, `channels` channels, each frame the same sample on every channel.
fn wav(samples: &[f32], rate: u32, channels: u16) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|s| std::iter::repeat_n(((s * 32767.0) as i16).to_le_bytes(), channels as usize).flatten()).collect();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

fn file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("wordku-transcribe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn all_of(stream: &mut Stream) -> Vec<f32> {
    let mut out = Vec::new();
    loop {
        stream.fill(RATE).unwrap();
        if stream.buffer().is_empty() {
            return out;
        }
        out.extend_from_slice(stream.buffer());
        let n = stream.buffer().len();
        stream.consume(n);
    }
}

/// A file is read by what is in it, whatever its name says; stereo at 44.1 kHz comes out as one
/// channel at 16 kHz, and the file's length is known before it is read.
#[test]
fn a_file_is_read_as_whisper_hears_it() {
    // Named .mp3, like a phone's recording that is something else inside.
    let path = file("named.mp3", &wav(&tone(440.0, 44_100, 2.0), 44_100, 2));
    let mut stream = Stream::open(&path).unwrap();
    assert!((stream.seconds().unwrap() - 2.0).abs() < 0.01);
    let samples = all_of(&mut stream);
    assert!((samples.len() as i64 - 2 * RATE as i64).abs() < 200, "{}", samples.len());
    assert!((level(&samples[4000..28000], 440.0) - 0.5).abs() < 0.03);
    assert_eq!(stream.skipped(), 0);
    // A little at a time: what is asked for is there, and taking it makes room.
    let mut stream = Stream::open(&path).unwrap();
    stream.fill(1000).unwrap();
    assert!(stream.buffer().len() >= 1000);
    stream.consume(1000);
    stream.consume(usize::MAX);
    assert!(stream.buffer().is_empty());
}

/// What is not audio is said to be so; a file cut short gives what it has; neither crashes.
#[test]
fn what_is_not_audio_is_refused_and_a_cut_file_is_read_to_its_cut() {
    for (name, bytes) in [
        ("empty.wav", Vec::new()),
        ("text.mp3", b"This is a letter, not a recording.\n".repeat(200)),
        ("noise.m4a", (0..40_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()),
    ] {
        match Stream::open(&file(name, &bytes)) {
            Err(Error::Audio(said)) => assert!(said.contains("cannot be read as audio"), "{name}: {said}"),
            Err(e) => panic!("{name}: {e}"),
            // Noise that happens to look like a format's start: reading it must still end.
            Ok(mut stream) => {
                let _ = stream.fill(RATE);
            }
        }
    }
    assert!(matches!(Stream::open(std::path::Path::new("/no/such/recording.m4a")), Err(Error::Io(_))));
    assert!(Stream::open(&std::env::temp_dir()).is_err());
    // A WAV whose header promises two seconds and whose data stops after half a second.
    let whole = wav(&tone(440.0, 16_000, 2.0), 16_000, 1);
    let mut stream = Stream::open(&file("cut.wav", &whole[..44 + 16_000])).unwrap();
    let samples = all_of(&mut stream);
    assert!((7_000..=8_100).contains(&samples.len()), "{}", samples.len());
    // A header that claims a sample rate of zero, or a thousand channels.
    let mut bad = wav(&tone(440.0, 16_000, 0.1), 16_000, 1);
    bad[24..28].copy_from_slice(&0u32.to_le_bytes());
    assert!(Stream::open(&file("rate0.wav", &bad)).is_err());
}

fn tokens() -> Tokens {
    // As in Whisper's vocabulary, scaled down: text below 100, then the control tokens, then
    // the timestamps from 110.
    Tokens {
        sot: 101,
        eot: 100,
        transcribe: 105,
        no_timestamps: 109,
        timestamp_begin: 110,
        no_speech: Some(108),
        languages: vec![(102, "en".into()), (103, "id".into())],
    }
}

fn allowed(written: &[u32]) -> Vec<bool> {
    let mut logits = vec![0f32; 1611];
    // Text and the end likelier than all the timestamps together, so that the last rule does
    // not decide.
    logits[..=100].fill(8.0);
    allow(&mut logits, written, &tokens(), &vec![false; 1611]);
    logits.iter().map(|l| l.is_finite()).collect()
}

/// Whisper's rules for what may follow: a window starts with a time near its beginning, times
/// come in pairs around text and never go back, and control tokens are never written.
#[test]
fn the_timestamp_rules_are_whispers() {
    let ts = 110;
    // The first token: a timestamp within the first second, nothing else.
    let a = allowed(&[]);
    assert!(a[ts] && a[ts + 50] && !a[ts + 51] && !a[5] && !a[100]);
    // After the opening time: text (or the end), no second time yet.
    let a = allowed(&[110]);
    assert!(a[5] && a[100] && !a[ts] && !a[ts + 10]);
    // After text: more text, the end, or a time later than the opening one.
    let a = allowed(&[115, 5, 6]);
    assert!(a[7] && a[100] && a[ts + 6] && a[ts + 500] && !a[ts + 5] && !a[ts + 4]);
    // After the time that closes a segment: another time (the same, or later) or the end.
    let a = allowed(&[110, 5, 160]);
    assert!(!a[5] && a[100] && a[ts + 50] && a[ts + 51] && !a[ts + 49]);
    // After a pair: text, and no time at all before it.
    let a = allowed(&[110, 5, 160, 160]);
    assert!(a[5] && !a[ts + 50] && !a[ts + 60]);
    // The control tokens between the end-of-text token and the times are never written.
    for written in [&[][..], &[110], &[110, 5], &[110, 5, 160]] {
        let a = allowed(written);
        assert!((101..110).all(|t| !a[t]), "{written:?}");
    }
    // When the times together are likelier than the best text, it is a time.
    let mut logits = vec![0f32; 1611];
    logits[5] = 3.0;
    allow(&mut logits, &[110, 4], &tokens(), &vec![false; 1611]);
    assert!(!logits[5].is_finite() && logits[ts + 100].is_finite());
    // The model's own list of tokens it may not write.
    let mut logits = vec![0f32; 1611];
    logits[..100].fill(8.0);
    let mut suppressed = vec![false; 1611];
    suppressed[7] = true;
    allow(&mut logits, &[110], &tokens(), &suppressed);
    assert!(!logits[7].is_finite() && logits[8].is_finite());
}

/// A window's tokens become timed segments, and say where the next window starts: at the end
/// of the last whole segment when the speech goes on, at the window's end otherwise.
#[test]
fn a_windows_tokens_become_segments() {
    let t = tokens();
    let decode = |ids: &[u32]| ids.iter().map(|i| format!("w{i}")).collect::<Vec<_>>().join(" ");
    let at = |seconds: f32| 110 + (seconds / 0.02).round() as u32;
    // Two segments, and the speech goes on after 12.4 s (a pair of times at the end).
    let w = pieces(&[at(0.0), 1, 2, at(5.0), at(5.0), 3, at(12.4), at(12.4)], &t, 30.0, &decode);
    let got: Vec<(f32, f32, &str)> = w.segments.iter().map(|s| (s.start, s.end, s.text.as_str())).collect();
    assert_eq!(got, [(0.0, 5.0, "w1 w2"), (5.0, 12.4, "w3")]);
    assert!((w.advance - 12.4).abs() < 1e-3);
    // One time at the very end: the window was heard to its end.
    let w = pieces(&[at(0.0), 1, at(29.0)], &t, 30.0, &decode);
    assert_eq!((w.segments.len(), w.advance), (1, 30.0));
    // Text that runs to the end without a closing time ends with the window.
    let w = pieces(&[at(2.0), 1, 2, 3], &t, 30.0, &decode);
    assert_eq!((w.segments[0].start, w.segments[0].end, w.advance), (2.0, 30.0, 30.0));
    // A short last window: no time is past its end.
    let w = pieces(&[at(0.0), 1, at(20.0)], &t, 7.5, &decode);
    assert_eq!((w.segments[0].end, w.advance), (7.5, 7.5));
    // Nothing said: no segment, and the window is done.
    let w = pieces(&[], &t, 30.0, &decode);
    assert!(w.segments.is_empty() && w.advance == 30.0);
    let w = pieces(&[at(0.0), at(0.0)], &t, 30.0, &decode);
    assert!(w.segments.is_empty() && w.advance == 30.0, "an empty pair does not hold the window in place");
}

/// A configuration that is not a Whisper model's is refused before anything is allocated.
#[test]
fn a_damaged_configuration_is_refused() {
    let vb = VarBuilder::from_tensors(HashMap::new(), DType::F32, &Device::Cpu);
    for change in [
        (|c: &mut Config| c.d_model = usize::MAX) as fn(&mut Config),
        |c| c.d_model = 0,
        |c| c.decoder_layers = 1_000_000,
        |c| c.decoder_attention_heads = 0,
        |c| c.decoder_attention_heads = 5,
        |c| c.vocab_size = usize::MAX,
        |c| c.max_target_positions = 0,
        |c| c.max_source_positions = 7,
        |c| c.num_mel_bins = 100_000,
    ] {
        let mut c = config();
        change(&mut c);
        assert!(super::check(&c).is_err(), "{c:?}");
    }
    assert!(super::check(&config()).is_ok());
    // And a folder that holds no model says which file is missing.
    let dir = std::env::temp_dir().join(format!("wordku-transcribe-none-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    match super::Model::load(&dir) {
        Err(Error::Model(said)) => assert!(said.starts_with("config.json"), "{said}"),
        _ => panic!("an empty folder is not a model"),
    }
    let _ = vb;
}

/// The three models are pinned: a commit and, for every file, a size and a checksum; a file is
/// fetched from its repository at that commit, over HTTPS.
#[test]
fn the_models_are_pinned() {
    use super::models::Tier;
    for tier in Tier::ALL {
        let spec = tier.spec();
        assert_eq!((spec.tier, Tier::from_id(tier.id())), (tier, Some(tier)));
        assert!(spec.revision.len() == 40 && spec.revision.bytes().all(|b| b.is_ascii_hexdigit()), "{}", spec.name);
        assert_eq!(spec.files.each_ref().map(|f| f.name), ["config.json", "tokenizer.json", "model.safetensors"]);
        for f in &spec.files {
            assert!(
                f.size > 0 && f.sha256.len() == 64 && f.sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "{} {}",
                spec.name,
                f.name
            );
            assert_eq!(spec.url(f), format!("https://huggingface.co/{}/resolve/{}/{}", spec.repository, spec.revision, f.name));
        }
        // The licences the repositories state are on the allowlist.
        assert!(["Apache-2.0", "MIT"].contains(&spec.licence));
    }
    assert!(Tier::Light.spec().size() < Tier::Medium.spec().size() && Tier::Medium.spec().size() < Tier::Heavy.spec().size());
    assert_eq!(Tier::from_id("huge"), None);
}

/// A model is put in its own folder, file by file; what is there already is not fetched again,
/// a fetch that fails stops it with what the fetch said, and a file that arrives short is not
/// taken for the model.
#[test]
fn a_model_is_installed_file_by_file() {
    use super::models::{Tier, install};
    let root = std::env::temp_dir().join(format!("wordku-transcribe-models-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let spec = Tier::Light.spec();
    assert!(!spec.installed(&root));
    // A fetch that writes a file of the right size (sparse: nothing of that size is written).
    let whole = |dest: &std::path::Path, size: u64| std::fs::File::create(dest).and_then(|f| f.set_len(size)).map_err(|e| e.to_string());
    // The big file fails the first time: the two small ones stay.
    let mut asked = Vec::new();
    let failed = install(spec, &root, &mut |url, dest, f| {
        asked.push((url.to_string(), f.before, f.total));
        if f.file.name == "model.safetensors" { Err("the connection was lost".into()) } else { whole(dest, f.file.size) }
    });
    assert_eq!(failed, Err("the connection was lost".into()));
    assert_eq!(asked.len(), 3);
    assert!(asked[0].0.ends_with("/config.json") && asked[0].1 == 0 && asked[2].1 == 1983 + 2_480_466 && asked[2].2 == spec.size());
    assert!(!spec.installed(&root));
    // Again: only the big file is asked for.
    let mut asked = Vec::new();
    let folder = install(spec, &root, &mut |_, dest, f| {
        asked.push(f.file.name);
        whole(dest, f.file.size)
    })
    .unwrap();
    assert_eq!(asked, ["model.safetensors"]);
    assert_eq!(folder, root.join("whisper-base"));
    assert!(spec.installed(&root) && !Tier::Medium.spec().installed(&root));
    // All there: nothing is fetched.
    install(spec, &root, &mut |_, _, _| Err("nothing should be fetched".into())).unwrap();
    // A file that came short is not the model.
    std::fs::File::create(folder.join("config.json")).unwrap().set_len(10).unwrap();
    assert!(!spec.installed(&root));
    let short = install(spec, &root, &mut |_, dest, _| whole(dest, 11));
    assert_eq!(short, Err("config.json did not arrive whole.".into()));
    let _ = std::fs::remove_dir_all(&root);
}
