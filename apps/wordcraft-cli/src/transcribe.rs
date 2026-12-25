//! `wordku-cli transcribe`: what is said in an audio file, as text, worked out on this computer.

use std::io::Write;
use std::path::{Path, PathBuf};

use wordcraft_transcribe::models::{self, Tier};
use wordcraft_transcribe::{Model, Options, Progress, Segment};

use super::{Failure, OptionArg, OptionSpec, escape_text, find_option_arg, positionals, validate_options, write_stdout};

pub(super) const OPTIONS: &[OptionSpec] = &[
    OptionSpec { name: "--model", takes_value: true },
    OptionSpec { name: "--language", takes_value: true },
    OptionSpec { name: "--models", takes_value: true },
    OptionSpec { name: "--seconds", takes_value: true },
    OptionSpec { name: "--download", takes_value: false },
    OptionSpec { name: "--times", takes_value: false },
];

fn value<'a>(args: &'a [String], name: &str) -> Result<Option<&'a str>, String> {
    match find_option_arg(args, name) {
        OptionArg::Absent => Ok(None),
        OptionArg::Duplicate => Err(format!("transcribe: {name} given more than once")),
        OptionArg::MissingValue => Err(format!("transcribe: {name} needs a value")),
        OptionArg::Value(v) => Ok(Some(v)),
    }
}

/// `1:02:03` or `2:03`.
pub(super) fn clock(seconds: f32) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Megabytes, for a person.
fn megabytes(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(1 << 20))
}

/// Fetches the model's files with the update crate's download: resumed where it stopped,
/// through the system's proxy, and checked against the pinned SHA-256 before it is kept.
fn download(spec: &models::Spec, root: &Path) -> Result<PathBuf, String> {
    let http = wordcraft_update::Http::new(&format!("WordKu/{}", env!("CARGO_PKG_VERSION")))?;
    let stop = wordcraft_update::http::Stop::default();
    eprintln!("Downloading {} ({}) from huggingface.co/{} …", spec.name, megabytes(spec.size()), spec.repository);
    let mut shown = u64::MAX;
    models::install(spec, root, &mut |url, dest, fetching| {
        http.download(url, dest, fetching.file.size, fetching.file.sha256, &stop, &mut |t| {
            let (wordcraft_update::http::Transfer::Bytes { done, .. } | wordcraft_update::http::Transfer::Reconnecting { done, .. }) = t;
            let percent = (fetching.before + done).saturating_mul(100) / fetching.total.max(1);
            if percent != shown {
                shown = percent;
                eprint!("\r  {percent}%");
                let _ = std::io::stderr().flush();
            }
        })
    })
    .inspect(|_| eprintln!("\r  done."))
    .inspect_err(|_| eprintln!())
}

/// The lines written for a transcript: the text of each segment, with its time when asked.
pub(super) fn lines(segments: &[Segment], times: bool) -> Vec<String> {
    segments.iter().map(|s| if times { format!("[{}] {}", clock(s.start), s.text) } else { s.text.clone() }).collect()
}

pub(super) fn run(rest: &[String], file: Option<&Path>) -> Result<(), Failure> {
    validate_options("transcribe", rest, OPTIONS)?;
    let paths = positionals(rest, OPTIONS);
    let audio = match (file, paths.first()) {
        (Some(path), _) => path.to_path_buf(),
        (None, Some(text)) => PathBuf::from(text),
        (None, None) => return Err(super::missing_argument()),
    };
    let tier = match value(rest, "--model")? {
        None => Tier::Medium,
        Some(id) => Tier::from_id(id).ok_or("transcribe: --model is light, medium or heavy")?,
    };
    let language = value(rest, "--language")?.filter(|l| *l != "auto").map(str::to_string);
    let limit = match value(rest, "--seconds")? {
        None => None,
        Some(s) => Some(s.parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0).ok_or("transcribe: --seconds is a number of seconds above 0")?),
    };
    let root = match value(rest, "--models")? {
        Some(dir) => PathBuf::from(dir),
        None => models::default_root().ok_or("transcribe: there is no folder to keep models in; name one with --models")?,
    };
    // The file first: a mistyped name is said before a model of hundreds of megabytes is asked for.
    std::fs::File::open(&audio).map_err(|e| escape_text(&format!("{}: {e}", audio.display()), false))?;
    let spec = tier.spec();
    let folder = if spec.installed(&root) {
        spec.folder(&root)
    } else if rest.iter().any(|a| a == "--download") {
        download(spec, &root)?
    } else {
        return Err(format!(
            "The {} model ({}, {}) is not on this computer yet. Run the command again with --download to fetch it from huggingface.co/{} into {}.",
            tier.id(),
            spec.name,
            megabytes(spec.size()),
            spec.repository,
            root.display()
        )
        .into());
    };
    let mut model = Model::load(&folder).map_err(|e| escape_text(&format!("The model could not be loaded ({e})."), false))?;
    let options = Options { language, limit, ..Default::default() };
    let started = std::time::Instant::now();
    let mut progress = |p: Progress| {
        match p.total {
            Some(total) => eprint!("\r  {} of {}", clock(p.done), clock(total)),
            None => eprint!("\r  {}", clock(p.done)),
        }
        let _ = std::io::stderr().flush();
    };
    let transcript = wordcraft_transcribe::transcribe(&mut model, &audio, &options, &mut progress).map_err(|e| {
        eprintln!();
        escape_text(&e.to_string(), false)
    })?;
    eprintln!(
        "\r  {} of audio in {}; language: {}{}",
        clock(transcript.seconds),
        clock(started.elapsed().as_secs_f32()),
        if transcript.language.is_empty() { "none heard" } else { &transcript.language },
        match transcript.skipped_packets {
            0 => String::new(),
            1 => "; 1 damaged piece of the file was left out".to_string(),
            n => format!("; {n} damaged pieces of the file were left out"),
        }
    );
    let times = rest.iter().any(|a| a == "--times");
    write_stdout(|o| lines(&transcript.segments, times).iter().try_for_each(|l| writeln!(o, "{l}")))
}
