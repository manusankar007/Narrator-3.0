//! Library models, folder/album scanner, cover-art worker, and playback progress helpers.
use crate::chapters::read_chapters;
use lofty::{
    config::{ParseOptions, ParsingMode},
    file::TaggedFile,
    picture::PictureType,
    prelude::*,
    probe::Probe,
    tag::ItemKey,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    sync::mpsc,
};

pub const EXTS: [&str; 7] = ["mp3", "m4a", "m4b", "aac", "flac", "ogg", "wav"];

#[derive(Serialize, Deserialize, Clone)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub genre: String,
    pub dur: f32,
    #[serde(default)]
    pub start: f32,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub author: String,
    #[serde(default)]
    pub album_artist: String,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub year: Option<u32>,
    pub tracks: Vec<Track>,
}

impl Entry {
    pub fn effective_album_artist(&self) -> &str {
        if !self.album_artist.trim().is_empty() {
            &self.album_artist
        } else if !self.author.trim().is_empty() {
            &self.author
        } else {
            "Unknown artist"
        }
    }

    pub fn effective_genre(&self) -> &str {
        if !self.genre.trim().is_empty() {
            &self.genre
        } else {
            "Unknown genre"
        }
    }
}

/// Removes tracks whose files no longer exist on disk and drops entries with no remaining tracks.
/// Returns the number of entries removed.
pub fn prune_missing_entries(entries: &mut Vec<Entry>) -> usize {
    let before = entries.len();
    for entry in entries.iter_mut() {
        entry.tracks.retain(|t| t.path.exists());
    }
    entries.retain(|e| !e.tracks.is_empty());
    before.saturating_sub(entries.len())
}

/// Reads audio tags/properties, falling back to content-based probing with relaxed parsing
/// when extension-based detection fails (e.g. mismatched extensions or non-standard headers).
fn read_tagged_file(path: &Path) -> Option<TaggedFile> {
    if let Ok(tf) = lofty::read_from_path(path) {
        return Some(tf);
    }
    Probe::open(path)
        .ok()?
        .options(ParseOptions::new().parsing_mode(ParsingMode::Relaxed))
        .guess_file_type()
        .ok()?
        .read()
        .ok()
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Bookmark {
    pub file: usize,
    pub secs: u64,
    pub note: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Book {
    pub index: usize,
    pub secs: u64,
    pub speed: Option<f32>,
    pub bookmarks: Vec<Bookmark>,
}

struct CoverJob {
    id: String,
    first_track: Option<PathBuf>,
    want_backdrop: bool,
}

/// Decoded RGBA8 pixels, ready for `Context::add_image`.
pub struct RgbaImg {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

impl RgbaImg {
    fn from_rgba(w: u32, h: u32, raw: &[u8]) -> Self {
        Self { size: [w as usize, h as usize], rgba: raw.to_vec() }
    }
}

pub struct CoverResult {
    pub id: String,
    pub cover: Option<RgbaImg>,
    pub backdrop: Option<RgbaImg>,
    pub accent: Option<[u8; 3]>,
}

fn extract_dominant_color(img: &image::RgbaImage) -> Option<[u8; 3]> {
    let mut buckets = [(0u64, 0u64, 0u64, 0u64); 12];
    for (idx, p) in img.pixels().enumerate() {
        if idx % 4 != 0 || p[3] < 200 {
            continue;
        }
        let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        if max < 40.0 || min > 225.0 || delta < 28.0 {
            continue;
        }
        let sat = delta / max;
        if sat < 0.25 {
            continue;
        }
        let hue = if (max - r).abs() < 1e-3 {
            ((g - b) / delta).rem_euclid(6.0)
        } else if (max - g).abs() < 1e-3 {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        let bi = ((hue * 2.0) as usize).min(11);
        buckets[bi].0 += p[0] as u64;
        buckets[bi].1 += p[1] as u64;
        buckets[bi].2 += p[2] as u64;
        buckets[bi].3 += 1;
    }
    buckets
        .iter()
        .filter(|b| b.3 > 0)
        .max_by_key(|b| b.3)
        .map(|b| [(b.0 / b.3) as u8, (b.1 / b.3) as u8, (b.2 / b.3) as u8])
}

pub struct CoverWorker {
    tx: mpsc::Sender<CoverJob>,
    rx: mpsc::Receiver<CoverResult>,
    in_flight: HashSet<String>,
}

impl CoverWorker {
    pub fn new(waker: Option<rust_glass::Waker>) -> Self {
        let (job_tx, job_rx) = mpsc::channel::<CoverJob>();
        let (res_tx, res_rx) = mpsc::channel::<CoverResult>();

        std::thread::spawn(move || {
            while let Ok(job) = job_rx.recv() {
                let bytes = extract_cover_bytes(&job.id, job.first_track.as_deref());
                let (cover, backdrop, accent) = if let Some(b) = bytes {
                    if let Ok(img) = image::load_from_memory(&b) {
                        let c = img.thumbnail(320, 320).to_rgba8();
                        let acc = extract_dominant_color(&c);
                        let c_img = RgbaImg::from_rgba(c.width(), c.height(), c.as_raw());
                        let bg_img = if job.want_backdrop {
                            let bg = img.thumbnail(48, 48).blur(5.0).to_rgba8();
                            Some(RgbaImg::from_rgba(bg.width(), bg.height(), bg.as_raw()))
                        } else {
                            None
                        };
                        (Some(c_img), bg_img, acc)
                    } else {
                        (None, None, None)
                    }
                } else {
                    (None, None, None)
                };

                if res_tx
                    .send(CoverResult {
                        id: job.id,
                        cover,
                        backdrop,
                        accent,
                    })
                    .is_err()
                {
                    break;
                }
                if let Some(w) = &waker {
                    w.wake();
                }
            }
        });

        Self {
            tx: job_tx,
            rx: res_rx,
            in_flight: HashSet::new(),
        }
    }

    pub fn request(&mut self, e: &Entry, want_backdrop: bool) {
        let key = if want_backdrop {
            format!("bg:{}", e.id)
        } else {
            e.id.clone()
        };
        if self.in_flight.insert(key) {
            let _ = self.tx.send(CoverJob {
                id: e.id.clone(),
                first_track: e.tracks.first().map(|t| t.path.clone()),
                want_backdrop,
            });
        }
    }

    pub fn try_recv(&self) -> Option<CoverResult> {
        self.rx.try_recv().ok()
    }

    pub fn invalidate(&mut self, id: &str) {
        self.in_flight.remove(id);
        self.in_flight.remove(&format!("bg:{id}"));
    }

    pub fn clear_in_flight(&mut self) {
        self.in_flight.clear();
    }
}

pub fn fmt(secs: f32) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub fn progress(e: &Entry, b: &Book, pos: f32) -> f32 {
    let total: f32 = e.tracks.iter().map(|t| t.dur).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let before: f32 = e.tracks.iter().take(b.index).map(|t| t.dur).sum();
    ((before + if pos > 0.0 { pos } else { b.secs as f32 }) / total).clamp(0.0, 1.0)
}

pub fn remaining_secs(e: &Entry, b: &Book, pos: f32, speed: f32) -> f32 {
    let total: f32 = e.tracks.iter().map(|t| t.dur).sum();
    let before: f32 = e.tracks.iter().take(b.index).map(|t| t.dur).sum();
    let elapsed = before + if pos > 0.0 { pos } else { b.secs as f32 };
    ((total - elapsed).max(0.0)) / speed.max(0.25)
}

fn is_audio(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map_or(false, |e| EXTS.contains(&e.to_lowercase().as_str()))
}

fn nat_key(p: &Path) -> String {
    let s = p
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let (mut o, mut n) = (String::new(), String::new());
    for c in s.chars() {
        if c.is_ascii_digit() {
            n.push(c);
        } else {
            if !n.is_empty() {
                o.push_str(&format!("{:0>8}", n));
                n.clear();
            }
            o.push(c);
        }
    }
    if !n.is_empty() {
        o.push_str(&format!("{:0>8}", n));
    }
    o
}

fn make_entry(dir: &Path, files: Vec<(PathBuf, Option<TaggedFile>)>) -> Entry {
    let mut tracks = vec![];
    let mut title = None::<String>;
    let mut author = None::<String>;
    let mut album_artist = None::<String>;
    let mut album_genre = None::<String>;
    let mut year = None::<u32>;

    for (i, (f, tf)) in files.iter().enumerate() {
        let mut t = None::<String>;
        let mut tr_artist = None::<String>;
        let mut tr_genre = None::<String>;
        let mut d = 0.0;

        if let Some(tf) = tf {
            d = tf.properties().duration().as_secs_f32();
            if let Some(tag) = tf.primary_tag().or_else(|| tf.first_tag()) {
                t = tag.title().map(|s| s.to_string());
                tr_artist = tag.artist().map(|s| s.to_string());
                tr_genre = tag.genre().map(|s| s.to_string());
                let aa = tag.get_string(&ItemKey::AlbumArtist).map(|s| s.to_string());

                if i == 0 {
                    title = tag.album().map(|s| s.to_string());
                    author = tr_artist.clone();
                    album_artist = aa.or_else(|| tr_artist.clone());
                    album_genre = tr_genre.clone();
                    year = tag.year();
                } else {
                    if album_artist.is_none() {
                        album_artist = aa;
                    }
                    if album_genre.is_none() {
                        album_genre = tr_genre.clone();
                    }
                    if year.is_none() {
                        year = tag.year();
                    }
                }
            }
        }

        let name = t.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
            f.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
        });
        let song_artist = tr_artist
            .filter(|s| !s.trim().is_empty())
            .or_else(|| author.clone())
            .unwrap_or_else(|| "Unknown artist".into());
        let song_genre = tr_genre
            .filter(|s| !s.trim().is_empty())
            .or_else(|| album_genre.clone())
            .unwrap_or_else(|| "Unknown genre".into());

        let is_m4 = matches!(
            f.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_lowercase())
                .as_deref(),
            Some("m4b") | Some("m4a")
        );
        let ch = if is_m4 { read_chapters(f) } else { vec![] };
        if ch.len() > 1 {
            for (k, (st, ct)) in ch.iter().enumerate() {
                let end = ch.get(k + 1).map_or(d, |n| n.0);
                let title = if ct.trim().is_empty() {
                    format!("Chapter {}", k + 1)
                } else {
                    ct.clone()
                };
                tracks.push(Track {
                    path: f.clone(),
                    title,
                    artist: song_artist.clone(),
                    genre: song_genre.clone(),
                    dur: (end - st).max(0.0),
                    start: *st,
                });
            }
        } else {
            tracks.push(Track {
                path: f.clone(),
                title: name,
                artist: song_artist,
                genre: song_genre,
                dur: d,
                start: 0.0,
            });
        }
    }

    let resolved_author = author
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Unknown artist".into());
    let resolved_album_artist = album_artist
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| resolved_author.clone());
    let resolved_genre = album_genre
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Unknown genre".into());

    let fallback_title = if files.len() == 1 {
        files[0].0
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default()
    } else {
        dir.file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default()
    };

    Entry {
        id: dir.to_string_lossy().to_string(),
        title: title
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(fallback_title),
        author: resolved_author,
        album_artist: resolved_album_artist,
        genre: resolved_genre,
        year,
        tracks,
    }
}

pub fn entry_from_file(path: &Path) -> Option<Entry> {
    if !path.is_file() || !is_audio(path) {
        return None;
    }
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut entry = make_entry(dir, vec![(path.to_path_buf(), read_tagged_file(path))]);
    entry.id = path.to_string_lossy().to_string();
    Some(entry)
}

pub fn walk(dir: &Path, out: &mut Vec<Entry>) {
    walk_depth(dir, out, 0);
}

fn walk_depth(dir: &Path, out: &mut Vec<Entry>, depth: usize) {
    // Depth cap: a symlink loop would otherwise recurse until the stack overflows.
    if depth > 24 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let (mut files, mut dirs) = (vec![], vec![]);
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            dirs.push(p)
        } else if is_audio(&p) {
            files.push(p)
        }
    }
    files.sort_by_key(|p| nat_key(p));

    if !files.is_empty() {
        let mut groups: BTreeMap<String, Vec<(PathBuf, Option<TaggedFile>)>> = BTreeMap::new();
        for f in files {
            let tf = read_tagged_file(&f);
            let is_container = matches!(
                f.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .as_deref(),
                Some("m4b") | Some("m4a")
            );
            let album_key = tf.as_ref()
                .and_then(|tf| {
                    tf.primary_tag()
                        .or_else(|| tf.first_tag())
                        .and_then(|t| t.album().map(|s| s.trim().to_string()))
                })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    if is_container {
                        f.file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| "Unknown Album".into())
                    } else {
                        dir.file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| "Unknown Album".into())
                    }
                });
            groups.entry(album_key).or_default().push((f, tf));
        }

        let multi = groups.len() > 1;
        for (album_name, group_files) in groups {
            let mut entry = make_entry(dir, group_files);
            if multi {
                entry.id = format!("{}::{}", dir.to_string_lossy(), album_name);
            }
            out.push(entry);
        }
    }

    for d in dirs {
        walk_depth(&d, out, depth + 1);
    }
}

pub fn extract_cover_bytes(entry_id: &str, first_track: Option<&Path>) -> Option<Vec<u8>> {
    let is_multi_in_folder = entry_id.contains("::");
    let folder = entry_id.split("::").next().unwrap_or(entry_id);

    if let Some(track_path) = first_track {
        if let Some(tf) = read_tagged_file(track_path) {
            if let Some(tag) = tf.primary_tag().or_else(|| tf.first_tag()) {
                let pics = tag.pictures();
                if let Some(pic) = pics
                    .iter()
                    .find(|p| p.pic_type() == PictureType::CoverFront)
                    .or_else(|| pics.first())
                {
                    return Some(pic.data().to_vec());
                }
            }
        }
    }

    if !is_multi_in_folder {
        // Single-file entries use the file path as id, so look beside the file.
        let folder_path = if Path::new(folder).is_file() {
            Path::new(folder)
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default()
        } else {
            PathBuf::from(folder)
        };
        for n in ["cover.jpg", "folder.jpg", "cover.png", "folder.png", "cover.jpeg"] {
            if let Ok(b) = std::fs::read(folder_path.join(n)) {
                return Some(b);
            }
        }
    }
    None
}