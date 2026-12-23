//! Persistent settings and library cache. Same files and field names as the egui build
//! (`narrator/state.json`, `narrator/library.json`), so an existing install carries over.
use crate::library::{Book, Entry, prune_missing_entries};
use crate::equalizer::EqConfig;
use crate::theme::ThemePreset;
use crate::transcribe::Model;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum UpdateMode {
    #[default]
    Manual,
    Auto,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub last: Option<String>,
    pub speed: f32,
    pub seek_secs: u32,
    pub volume: f32,
    pub viz_enabled: bool,
    pub theme: ThemePreset,
    pub accent: [u8; 3],
    pub auto_accent: bool,
    pub roots: Vec<PathBuf>,
    #[serde(skip_serializing)]
    pub library: Vec<Entry>,
    pub recent: Vec<String>,
    pub books: HashMap<String, Book>,
    pub eq: EqConfig,
    pub whisper_model: Model,
    pub auto_transcribe: bool,
    pub update_mode: UpdateMode,
}

impl Default for Saved {
    fn default() -> Self {
        let preset = ThemePreset::SlateNight;
        Saved {
            last: None,
            speed: 1.0,
            seek_secs: 30,
            volume: 1.0,
            viz_enabled: false,
            theme: preset,
            accent: preset.default_accent(),
            auto_accent: false,
            roots: vec![],
            library: vec![],
            recent: vec![],
            books: HashMap::new(),
            eq: EqConfig::default(),
            whisper_model: Model::default(),
            auto_transcribe: true,
            update_mode: UpdateMode::Manual,
        }
    }
}

pub fn config_file(dir: &str, name: &str) -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join(dir).join(name))
}

/// Directory holding all of Narrator's files.
pub fn data_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("narrator")
}

/// Writes `contents` via a temp file and rename, so a crash never leaves a truncated file.
pub fn write_atomic(path: &std::path::Path, contents: impl AsRef<[u8]>) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)
}

fn write(path: Option<PathBuf>, json: Result<String, serde_json::Error>) {
    if let (Some(p), Ok(json)) = (path, json) {
        let _ = write_atomic(&p, json);
    }
}

pub fn save_state(s: &Saved) {
    write(config_file("narrator", "state.json"), serde_json::to_string_pretty(s));
}

pub fn save_library(l: &[Entry]) {
    write(config_file("narrator", "library.json"), serde_json::to_string(l));
}

pub fn load_saved() -> (Saved, Vec<Entry>) {
    let mut saved = Saved::default();
    for d in ["narrator", "audiobook-reader"] {
        if let Some(s) = config_file(d, "state.json")
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<Saved>(&s).ok())
        {
            saved = s;
            break;
        }
    }
    let mut library = config_file("narrator", "library.json")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<Vec<Entry>>(&s).ok())
        .unwrap_or_else(|| std::mem::take(&mut saved.library));
    if saved.roots.iter().all(|r| r.exists()) && prune_missing_entries(&mut library) > 0 {
        save_library(&library);
    }
    if ![5, 10, 15, 20, 30].contains(&saved.seek_secs) {
        saved.seek_secs = 30;
    }
    // Vocabulary feature was removed; clean up any legacy saved file on disk.
    let _ = std::fs::remove_file(data_dir().join("vocab.json"));
    let _ = std::fs::remove_file(data_dir().join("vocab.bad"));
    (saved, library)
}
