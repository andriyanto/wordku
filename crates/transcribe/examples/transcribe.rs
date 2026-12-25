//! Transcribes an audio file with a model on disk, and says how long each part took.
//!
//! `cargo run --release -p wordcraft-transcribe --example transcribe -- <model folder> <audio file> [language] [skip seconds] [seconds]`
//!
//! The model folder holds `config.json`, `tokenizer.json` and `model.safetensors` of an
//! `openai/whisper-…` repository. The language is Whisper's code (`id`, `en`, `ms`) or `auto`.

use std::path::Path;
use std::time::Instant;

use wordcraft_transcribe::{Model, Options, RATE, audio::Stream, transcribe_stream};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let (Some(dir), Some(file)) = (args.get(1), args.get(2)) else {
        return Err("usage: transcribe <model folder> <audio file> [language|auto] [skip seconds] [seconds]".into());
    };
    let language = args.get(3).filter(|l| l.as_str() != "auto").cloned();
    let skip: f32 = args.get(4).map_or(Ok(0.0), |s| s.parse())?;
    let limit: Option<f32> = args.get(5).map(|s| s.parse()).transpose()?;
    let started = Instant::now();
    let mut model = Model::load(Path::new(dir))?;
    let loaded = started.elapsed();
    let mut stream = Stream::open(Path::new(file))?;
    let mut left = (skip * RATE as f32) as usize;
    while left > 0 {
        stream.fill(RATE)?;
        let take = stream.buffer().len().min(left);
        if take == 0 {
            break;
        }
        stream.consume(take);
        left -= take;
    }
    let started = Instant::now();
    let options = Options { language, limit, ..Default::default() };
    let transcript = transcribe_stream(&mut model, &mut stream, &options, &mut |_| {})?;
    let took = started.elapsed().as_secs_f32();
    for s in &transcript.segments {
        println!("[{:7.2} - {:7.2}] {}", skip + s.start, skip + s.end, s.text);
    }
    eprintln!(
        "language {} | audio {:.0} s | model loaded in {:.1} s | transcribed in {:.1} s ({:.2} of real time) | {} damaged pieces left out",
        transcript.language,
        transcript.seconds,
        loaded.as_secs_f32(),
        took,
        took / transcript.seconds.max(0.001),
        transcript.skipped_packets
    );
    Ok(())
}
