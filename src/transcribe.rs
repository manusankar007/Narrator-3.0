//! Offline English transcription (whisper.cpp via whisper-rs) with word-level timestamps.
//! Audio is processed in 3-minute slices (with a few seconds of padding) so partial
//! transcripts appear quickly, can start at the playback position, and survive cancelling.
// Without the `whisper` feature the model download and inference code is compiled out.
#![allow(unused_imports, dead_code)]
use rodio::{Decoder, Source};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
#[cfg(feature = "whisper")]
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

/// Handle that wakes the UI when the background job has news.
pub type Wake = Option<rust_glass::Waker>;

fn wake(w: &Wake) {
    if let Some(w) = w {
        w.wake();
    }
}

pub const SLICE: f32 = 180.0;
const PAD: f32 = 3.0;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum Model {
    Tiny,
    #[default]
    Base,
    Small,
}

impl Model {
    pub const ALL: [Model; 3] = [Model::Tiny, Model::Base, Model::Small];
    pub fn file(self) -> &'static str {
        match self {
            Model::Tiny => "ggml-tiny.en.bin",
            Model::Base => "ggml-base.en.bin",
            Model::Small => "ggml-small.en.bin",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Model::Tiny => "Tiny (75 MB, fastest)",
            Model::Base => "Base (142 MB, recommended)",
            Model::Small => "Small (466 MB, most accurate)",
        }
    }
    fn url(self) -> String {
        format!(
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{}",
            self.file()
        )
    }
}

pub use crate::state::{data_dir, write_atomic};

pub fn model_path(m: Model) -> PathBuf {
    data_dir().join("models").join(m.file())
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Transcript {
    pub done: Vec<u32>,
    pub words: Vec<(f32, f32, String)>, // start, end (chapter-relative seconds), word
}

impl Transcript {
    pub fn slices(dur: f32) -> u32 {
        ((dur / SLICE).ceil() as u32).max(1)
    }
    pub fn is_complete(&self, dur: f32) -> bool {
        self.done.len() as u32 >= Self::slices(dur)
    }
    pub fn covers(&self, t: f32) -> bool {
        self.done.contains(&((t.max(0.0) / SLICE) as u32))
    }
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

pub fn track_key(path: &Path, start: f32) -> String {
    format!(
        "{:016x}",
        fnv(&format!("{}|{}", path.display(), (start * 1000.0) as i64))
    )
}

fn transcript_path(key: &str) -> PathBuf {
    data_dir().join("transcripts").join(format!("{key}.json"))
}

pub fn load(key: &str) -> Transcript {
    std::fs::read_to_string(transcript_path(key))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(key: &str, t: &Transcript) {
    let p = transcript_path(key);
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = p.with_extension("tmp");
    if let Ok(json) = serde_json::to_string(t) {
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

#[derive(Clone)]
pub struct TrackJob {
    pub key: String,
    pub path: PathBuf,
    pub start: f32,
    pub dur: f32,
}

#[derive(Default, Clone)]
pub struct Status {
    pub active: bool,
    pub phase: String,
    pub frac: f32,
    pub error: Option<String>,
    pub version: u64, // bumped whenever new transcript text is saved
}

pub struct Transcriber {
    status: Arc<Mutex<Status>>,
    cancel: Mutex<Arc<AtomicBool>>,
    handle: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl Transcriber {
    pub fn new() -> Self {
        Self {
            status: Arc::new(Mutex::new(Status::default())),
            cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            handle: Mutex::new(None),
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

   pub fn cancel(&self) {
        if let Ok(c) = self.cancel.lock() {
            c.store(true, Ordering::Relaxed);
        }
        if let Ok(mut s) = self.status.lock() {
            if s.active {
                s.active = false;
                s.phase = "Stopped".into();
            }
        }
    }

    /// Starts (or restarts) a background job. Tracks are processed starting at `hint.0`,
    /// beginning with the slice that contains `hint.1` seconds.
    pub fn start(
        &self,
        model: Model,
        jobs: Vec<TrackJob>,
        hint: (usize, f32),
        ctx: Wake,
    ) {
        self.cancel();
        let flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut c) = self.cancel.lock() {
            *c = flag.clone();
        }
        let st = self.status.clone();
        if let Ok(mut s) = st.lock() {
            *s = Status {
                active: true,
                phase: "Starting...".into(),
                version: s.version,
                ..Default::default()
            };
        }
        let prev = self.handle.lock().ok().and_then(|mut h| h.take());
        let handle = std::thread::spawn(move || {
            // Wait for a cancelled predecessor to finish its current slice, so two whisper
            // models never run (or save the same transcript) at the same time.
            if let Some(p) = prev {
                let _ = p.join();
            }
            if flag.load(Ordering::Relaxed) {
                return;
            }
            let res = run(model, &jobs, hint, &st, &flag, &ctx);
            if flag.load(Ordering::Relaxed) {
                return; // superseded by a newer job, which owns the status now
            }
            if let Ok(mut s) = st.lock() {
                s.active = false;
                s.frac = 1.0;
                match res {
                    Ok(()) => s.phase = "Transcription complete".into(),
                    Err(e) => s.error = Some(e),
                }
            }
            wake(&ctx);
        });
        if let Ok(mut h) = self.handle.lock() {
            *h = Some(handle);
        }
    }
}

fn update(
    st: &Mutex<Status>,
    cancel: &AtomicBool,
    ctx: &Wake,
    f: impl FnOnce(&mut Status),
) {
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(mut s) = st.lock() {
        f(&mut s);
    }
    wake(&ctx);
}

#[cfg(feature = "whisper")]
fn ensure_model(
    m: Model,
    st: &Mutex<Status>,
    cancel: &AtomicBool,
    ctx: &Wake,
) -> Result<PathBuf, String> {
    let path = model_path(m);
    if path.metadata().map_or(false, |md| md.len() > 10_000_000) {
        return Ok(path);
    }
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    let resp = ureq::get(&m.url()).call().map_err(|_| {
        "Couldn't download the speech model. Check your internet connection, then press Transcribe to retry.".to_string()
    })?;
    let total: u64 = resp
        .header("Content-Length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut reader = resp.into_reader();
    let tmp = path.with_extension("part");
    let mut f = File::create(&tmp).map_err(|e| e.to_string())?;
    let (mut buf, mut got, mut last) = (vec![0u8; 64 * 1024], 0u64, 0u64);
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(f);
            let _ = std::fs::remove_file(&tmp);
            return Err("cancelled".into());
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Download interrupted: {e}"))?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        if got - last > 512 * 1024 {
            last = got;
            update(st, cancel, ctx, |s| {
                s.phase = format!(
                    "Downloading {} model: {} / {} MB",
                    m.file(),
                    got / 1_000_000,
                    total / 1_000_000
                );
                s.frac = if total > 0 {
                    got as f32 / total as f32
                } else {
                    0.0
                };
            });
        }
    }
    drop(f);
    if got < 10_000_000 || (total > 0 && got < total) {
        let _ = std::fs::remove_file(&tmp);
        return Err("Model download was incomplete".into());
    }
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(path)
}

fn resample_16k(mono: &[f32], sr: u32) -> Vec<f32> {
    let ratio = sr as f64 / 16000.0;
    let out_len = (mono.len() as f64 / ratio) as usize;
    (0..out_len)
        .map(|i| {
            let a = (i as f64 * ratio) as usize;
            let b = (((i + 1) as f64 * ratio) as usize)
                .min(mono.len())
                .max(a + 1);
            let s = &mono[a.min(mono.len() - 1)..b.min(mono.len())];
            s.iter().sum::<f32>() / s.len().max(1) as f32
        })
        .collect()
}

/// Decodes `len` seconds starting `from` seconds into the file, as 16 kHz mono.
pub fn decode_16k(path: &Path, from: f32, len: f32) -> Result<Vec<f32>, String> {
    let mut d = Decoder::try_from(File::open(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let (ch, sr) = (d.channels().max(1) as usize, d.sample_rate());
    if from > 0.1 {
        if d.try_seek(Duration::from_secs_f32(from)).is_err() {
            let skip = (from * sr as f32) as usize * ch;
            for _ in d.by_ref().take(skip) {}
        }
    }
    let frames = (len * sr as f32) as usize;
    let mut mono = Vec::with_capacity(frames);
    let (mut acc, mut c) = (0.0f32, 0usize);
    for s in d.by_ref().take(frames * ch) {
        acc += s;
        c += 1;
        if c == ch {
            mono.push(acc / ch as f32);
            acc = 0.0;
            c = 0;
        }
    }
    if mono.len() < sr as usize / 4 {
        return Ok(vec![]);
    }
    Ok(resample_16k(&mono, sr))
}

#[cfg(feature = "whisper")]
/// Runs whisper on 16 kHz audio and returns words with times offset by `offset` seconds.
pub fn transcribe_audio(
    state: &mut whisper_rs::WhisperState,
    audio: &[f32],
    offset: f32,
    threads: i32,
) -> Result<Vec<(f32, f32, String)>, String> {
    let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    p.set_language(Some("en"));
    p.set_translate(false);
    p.set_n_threads(threads);
    p.set_no_context(true);
    p.set_suppress_blank(true);
    p.set_no_speech_thold(0.6);
    p.set_print_special(false);
    p.set_print_progress(false);
    p.set_print_realtime(false);
    p.set_print_timestamps(false);
    p.set_token_timestamps(true);
    p.set_max_len(1); // one word per segment
    p.set_split_on_word(true);
    state.full(p, audio).map_err(|e| e.to_string())?;
    let n = state.full_n_segments().map_err(|e| e.to_string())?;
    let mut segs = Vec::new();
    for i in 0..n {
        let text = state
            .full_get_segment_text_lossy(i)
            .map_err(|e| e.to_string())?;
        let t0 = state.full_get_segment_t0(i).map_err(|e| e.to_string())?;
        let t1 = state.full_get_segment_t1(i).map_err(|e| e.to_string())?;
        segs.push((text, t0, t1));
    }
    Ok(merge_segments(&segs, offset))
}

/// Turns whisper's one-word segments (text, start/end in centiseconds) into timed words.
/// Fragments without a leading space are glued to the previous word, and sound
/// annotations such as "[MUSIC]" or "(laughs)" are dropped.
pub fn merge_segments(segs: &[(String, i64, i64)], offset: f32) -> Vec<(f32, f32, String)> {
    let mut out: Vec<(f32, f32, String)> = Vec::new();
    let mut in_annotation = false;
    for (raw, c0, c1) in segs {
        let w = raw.trim();
        if w.is_empty() {
            continue;
        }
        if in_annotation {
            // Whisper can split "[BLANK_AUDIO]" into several fragments; swallow them all
            // instead of gluing the tail onto the previous real word.
            if raw.starts_with(' ') && !w.starts_with(|c: char| matches!(c, ']' | ')')) {
                in_annotation = false;
            } else {
                if w.contains(']') || w.contains(')') || w.contains('*') || w.contains('♪') {
                    in_annotation = false;
                }
                continue;
            }
        }
        if w.starts_with('[') || w.starts_with('(') || w.starts_with('♪') || w.starts_with('*') {
            let closed = w.len() > 1
                && (w.ends_with(']') || w.ends_with(')') || w.ends_with('*') || w.ends_with('♪'));
            in_annotation = !closed;
            continue;
        }
        let t0 = *c0 as f32 / 100.0 + offset;
        let t1 = (*c1 as f32 / 100.0 + offset).max(t0);
        match out.last_mut() {
            Some(prev) if !raw.starts_with(' ') => {
                prev.2.push_str(w);
                prev.1 = t1.max(prev.1);
            }
            _ => out.push((t0, t1, w.to_string())),
        }
    }
    out
}

/// Adds the words of slice `k` (seconds `s0..s1`) to the transcript, keeping only words
/// whose midpoint lies inside the slice, so padded overlaps never duplicate a word.
fn add_slice(
    tr: &mut Transcript,
    words: Vec<(f32, f32, String)>,
    k: u32,
    s0: f32,
    s1: f32,
    last: bool,
) {
    tr.words.extend(words.into_iter().filter(|w| {
        let mid = (w.0 + w.1) / 2.0;
        mid >= s0 && (mid < s1 || last)
    }));
    tr.words.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if !tr.done.contains(&k) {
        tr.done.push(k);
    }
}

#[cfg(feature = "whisper")]
fn run(
    model: Model,
    jobs: &[TrackJob],
    hint: (usize, f32),
    st: &Mutex<Status>,
    cancel: &AtomicBool,
    ctx: &Wake,
) -> Result<(), String> {
    let mp = ensure_model(model, st, cancel, ctx)?;
    update(st, cancel, ctx, |s| s.phase = "Loading model...".into());
    let wctx = WhisperContext::new_with_params(
        mp.to_str().ok_or("Bad model path")?,
        WhisperContextParameters::default(),
    )
    .map_err(|e| format!("Could not load model: {e}"))?;
    let mut state = wctx.create_state().map_err(|e| e.to_string())?;
    let threads =
        std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).max(1)) as i32;
    let order: Vec<usize> = (hint.0.min(jobs.len())..jobs.len())
        .chain(0..hint.0.min(jobs.len()))
        .collect();
    for (n, &ji) in order.iter().enumerate() {
        let job = &jobs[ji];
        if job.dur <= 1.0 {
            continue;
        }
        let mut tr = load(&job.key);
        let total = Transcript::slices(job.dur);
        let first = if ji == hint.0 {
            ((hint.1 / SLICE) as u32).min(total - 1)
        } else {
            0
        };
        for k in (first..total).chain(0..first) {
            if cancel.load(Ordering::Relaxed) {
                return Ok(());
            }
            if tr.done.contains(&k) {
                continue;
            }
            let (done, order_len) = (tr.done.len(), order.len());
            update(st, cancel, ctx, |s| {
                s.phase = format!("Transcribing chapter {} of {}", n + 1, order_len);
                s.frac = done as f32 / total as f32;
            });
            let (s0, s1) = (k as f32 * SLICE, ((k + 1) as f32 * SLICE).min(job.dur));
            let (a0, a1) = ((s0 - PAD).max(0.0), (s1 + PAD).min(job.dur));
            let audio = decode_16k(&job.path, job.start + a0, a1 - a0)?;
            let last = k + 1 == total;
            if !audio.is_empty() {
                let words = transcribe_audio(&mut state, &audio, a0, threads)?;
                add_slice(&mut tr, words, k, s0, s1, last);
            } else if !tr.done.contains(&k) {
                tr.done.push(k);
            }
            save(&job.key, &tr);
            update(st, cancel, ctx, |s| s.version += 1);
        }
    }
    Ok(())
}

#[cfg(not(feature = "whisper"))]
fn run(
    _model: Model,
    _jobs: &[TrackJob],
    _hint: (usize, f32),
    _st: &Mutex<Status>,
    _cancel: &AtomicBool,
    _ctx: &Wake,
) -> Result<(), String> {
    Err("This build has no speech recognition. Rebuild with the `whisper` feature to transcribe.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_math() {
        assert_eq!(Transcript::slices(180.0), 1);
        assert_eq!(Transcript::slices(180.1), 2);
        let t = Transcript {
            done: vec![0],
            words: vec![],
        };
        assert!(t.covers(10.0) && !t.covers(200.0));
        assert!(t.is_complete(100.0) && !t.is_complete(400.0));
    }

    #[test]
    fn merges_fragments_and_drops_annotations() {
        let segs: Vec<(String, i64, i64)> = [
            (" Hello", 0, 30),
            (",", 30, 35),
            (" world", 40, 80),
            ("[MUSIC]", 90, 100),
            (" I", 110, 120),
            ("'m", 120, 135),
            (" (laughs)", 140, 150),
            (" here.", 160, 200),
        ]
        .iter()
        .map(|(t, a, b)| (t.to_string(), *a, *b))
        .collect();
        let w = merge_segments(&segs, 10.0);
        let text: Vec<&str> = w.iter().map(|x| x.2.as_str()).collect();
        assert_eq!(text, vec!["Hello,", "world", "I'm", "here."]);
        assert!((w[0].0 - 10.0).abs() < 1e-4 && (w[0].1 - 10.35).abs() < 1e-4);
        assert!((w[2].1 - 11.35).abs() < 1e-4);
    }

    #[test]
    fn slices_never_duplicate_padded_words() {
        let mut tr = Transcript::default();
        let word = |t: f32, s: &str| (t, t + 0.3, s.to_string());
        // slice 0 covers 0..180 but was decoded with padding up to 183; slice 1 starts at 177
        add_slice(
            &mut tr,
            vec![word(10.0, "a"), word(179.0, "b"), word(181.0, "c")],
            0,
            0.0,
            180.0,
            false,
        );
        add_slice(
            &mut tr,
            vec![word(179.0, "b"), word(181.0, "c"), word(300.0, "d")],
            1,
            180.0,
            360.0,
            true,
        );
        let text: Vec<&str> = tr.words.iter().map(|w| w.2.as_str()).collect();
        assert_eq!(text, vec!["a", "b", "c", "d"]);
        assert_eq!(tr.done, vec![0, 1]);
    }

    #[test]
    fn resampling_keeps_length_and_level() {
        let v = resample_16k(&vec![0.5; 48000], 48000);
        assert!((v.len() as i64 - 16000).abs() < 2);
        assert!((v[100] - 0.5).abs() < 1e-6);
    }

    /// Needs NARRATOR_TEST_MODEL (ggml .bin) and NARRATOR_TEST_AUDIO (any audio file):
    /// cargo test --release whisper_pipeline -- --ignored --nocapture
    #[cfg(feature = "whisper")]
#[test]
    #[ignore]
    fn whisper_pipeline() {
        let (model, audio) = (
            std::env::var("NARRATOR_TEST_MODEL").unwrap(),
            std::env::var("NARRATOR_TEST_AUDIO").unwrap(),
        );
        let pcm = decode_16k(Path::new(&audio), 0.0, 30.0).unwrap();
        println!("decoded {:.1}s of 16 kHz audio", pcm.len() as f32 / 16000.0);
        let ctx =
            WhisperContext::new_with_params(&model, WhisperContextParameters::default()).unwrap();
        let mut state = ctx.create_state().unwrap();
        let t = std::time::Instant::now();
        let words = transcribe_audio(&mut state, &pcm, 0.0, 4).unwrap();
        println!("{} words in {:?}", words.len(), t.elapsed());
        for w in words.iter().take(40) {
            println!("{:6.2} - {:6.2}  {}", w.0, w.1, w.2);
        }
        assert!(
            words.windows(2).all(|p| p[0].0 <= p[1].0 + 0.01),
            "timestamps must be ordered"
        );
    }
}
    