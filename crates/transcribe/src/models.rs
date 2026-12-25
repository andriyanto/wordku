//! The models offered, and putting one on the computer.
//!
//! Three sizes of OpenAI's Whisper, each pinned to one revision of its repository on Hugging
//! Face with the size and SHA-256 of every file: what is on the computer is exactly what was
//! tried here, whatever a server or a network in between sends. The models are not in this
//! repository or in the installer; one is fetched when the user asks for it.
//!
//! This module does not reach the network itself: [`install`] is given the function that
//! fetches one file (the apps give it their verified, resumable download).

use std::path::{Path, PathBuf};

/// How much model: more hears better and takes longer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier {
    Light,
    Medium,
    Heavy,
}

impl Tier {
    pub const ALL: [Tier; 3] = [Tier::Light, Tier::Medium, Tier::Heavy];

    /// The name in commands and settings.
    pub fn id(self) -> &'static str {
        match self {
            Tier::Light => "light",
            Tier::Medium => "medium",
            Tier::Heavy => "heavy",
        }
    }

    pub fn from_id(id: &str) -> Option<Tier> {
        Tier::ALL.into_iter().find(|t| t.id() == id)
    }

    pub fn spec(self) -> &'static Spec {
        match self {
            Tier::Light => &LIGHT,
            Tier::Medium => &MEDIUM,
            Tier::Heavy => &HEAVY,
        }
    }
}

/// A file of a model.
#[derive(Debug, PartialEq, Eq)]
pub struct File {
    pub name: &'static str,
    pub size: u64,
    /// Lowercase hexadecimal SHA-256.
    pub sha256: &'static str,
}

/// A model: where it comes from and what its files are.
#[derive(Debug, PartialEq, Eq)]
pub struct Spec {
    pub tier: Tier,
    /// The model's own name (`whisper-small`): also its folder's name.
    pub name: &'static str,
    /// The repository on huggingface.co, and the commit of it that is taken.
    pub repository: &'static str,
    pub revision: &'static str,
    /// SPDX identifier of the licence its repository states.
    pub licence: &'static str,
    pub files: [File; 3],
}

impl Spec {
    /// Bytes to fetch for all of it.
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }

    /// Where a file is fetched from.
    pub fn url(&self, file: &File) -> String {
        format!("https://huggingface.co/{}/resolve/{}/{}", self.repository, self.revision, file.name)
    }

    /// The model's folder under `root` (the folder all models are kept in).
    pub fn folder(&self, root: &Path) -> PathBuf {
        root.join(self.name)
    }

    /// Whether every file is in the model's folder under `root`, each of its size. (Its checksum
    /// was checked when it was fetched; reading gigabytes again for every use is not worth it.)
    pub fn installed(&self, root: &Path) -> bool {
        let folder = self.folder(root);
        self.files.iter().all(|f| std::fs::metadata(folder.join(f.name)).is_ok_and(|m| m.is_file() && m.len() == f.size))
    }
}

const TOKENIZER: &str = "27fc476bfe7f17299480be2273fc0608e4d5a99aba2ab5dec5374b4482d1a566";

static LIGHT: Spec = Spec {
    tier: Tier::Light,
    name: "whisper-base",
    repository: "openai/whisper-base",
    revision: "e37978b90ca9030d5170a5c07aadb050351a65bb",
    licence: "Apache-2.0",
    files: [
        File { name: "config.json", size: 1983, sha256: "a153c53883a6799b6f056b4a8d1a515c9926d03994682ba88a7616618d7da0c1" },
        File { name: "tokenizer.json", size: 2_480_466, sha256: TOKENIZER },
        File { name: "model.safetensors", size: 290_403_936, sha256: "07cadb9f25677c8d50df603e66a98fbd842cce45047139baeb16e6219a1e807b" },
    ],
};

static MEDIUM: Spec = Spec {
    tier: Tier::Medium,
    name: "whisper-small",
    repository: "openai/whisper-small",
    revision: "973afd24965f72e36ca33b3055d56a652f456b4d",
    licence: "Apache-2.0",
    files: [
        File { name: "config.json", size: 1967, sha256: "e6a2b489da1b5aed65a8eb8d1e7466fa867ad5643a8bc138ba708bd56b2875c4" },
        File { name: "tokenizer.json", size: 2_480_466, sha256: TOKENIZER },
        File { name: "model.safetensors", size: 966_995_080, sha256: "1d7734884874f1a1513ed9aa760a4f8e97aaa02fd6d93a3a85d27b2ae9ca596b" },
    ],
};

static HEAVY: Spec = Spec {
    tier: Tier::Heavy,
    name: "whisper-large-v3-turbo",
    repository: "openai/whisper-large-v3-turbo",
    revision: "41f01f3fe87f28c78e2fbf8b568835947dd65ed9",
    licence: "MIT",
    files: [
        File { name: "config.json", size: 1256, sha256: "c5b526b3e3cd64cd8940dabb45e8ba726629e22d8ed389c29b552f9140daf04a" },
        File { name: "tokenizer.json", size: 2_710_337, sha256: "297b13372ac43916285644fb9687add3cc62ee2a1adb60da3dc25cc94c1871fd" },
        File { name: "model.safetensors", size: 1_617_824_864, sha256: "542566a422ae4f3fd23f1ba11add198fca01bbf82e66e6a2857b3f608b1eb9d1" },
    ],
};

/// Where models are kept unless told otherwise: with the app's local data, not with settings
/// that follow the user from computer to computer (a model is gigabytes). Windows
/// `%LOCALAPPDATA%\WordKu\models`, macOS `~/Library/Application Support/WordKu/models`, otherwise
/// `$XDG_DATA_HOME/wordku/models` or `~/.local/share/wordku/models`. `WORDCRAFT_PROFILE_DIR`
/// moves it with the rest of the profile, for isolated runs.
pub fn default_root() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(profile) = var("WORDCRAFT_PROFILE_DIR") {
        return Some(profile.join("models"));
    }
    let app = if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support/WordKu"))
    } else if cfg!(windows) {
        var("LOCALAPPDATA").map(|a| a.join("WordKu"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share"))).map(|d| d.join("wordku"))
    };
    app.map(|a| a.join("models"))
}

/// A file being fetched: which, and how far the whole model is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fetching<'a> {
    pub file: &'a File,
    /// Bytes of the model that are on the computer before this file.
    pub before: u64,
    pub total: u64,
}

/// Puts the model's files in its folder under `root`, the small ones first, skipping those
/// already there. `fetch` is given a file's address, where to put it, and its size and SHA-256,
/// and must leave at that place a file of exactly that checksum or fail; what it says when it
/// fails is passed on.
pub fn install(spec: &Spec, root: &Path, fetch: &mut dyn FnMut(&str, &Path, Fetching) -> Result<(), String>) -> Result<PathBuf, String> {
    let folder = spec.folder(root);
    std::fs::create_dir_all(&folder).map_err(|e| format!("The models' folder could not be made ({e})."))?;
    let total = spec.size();
    let mut before = 0;
    for file in &spec.files {
        let dest = folder.join(file.name);
        let there = std::fs::metadata(&dest).is_ok_and(|m| m.is_file() && m.len() == file.size);
        if !there {
            fetch(&spec.url(file), &dest, Fetching { file, before, total })?;
            if !std::fs::metadata(&dest).is_ok_and(|m| m.is_file() && m.len() == file.size) {
                return Err(format!("{} did not arrive whole.", file.name));
            }
        }
        before += file.size;
    }
    Ok(folder)
}
