//! UI-free application logic: library, current book, playback, bookmarks, sleep timer, persistence.
//! Ported from the `App` methods of the egui build (`open_entry`, `play_index`, `tick`, `apply`).
use crate::engine::Engine;
use crate::library::{Book, Bookmark, Entry, entry_from_file, fmt, prune_missing_entries, walk};
use crate::state::{Saved, load_saved, save_library, save_state};
use crate::readalong::RaAct;
use crate::tag_editor::{CoverAction, EditScope, TagSaveRequest, write_m4b_chapters, write_tags_batch};
use crate::transcribe::{self, Status, TrackJob, Transcriber};
use crate::vocab::{self, VocAct, Vocab, VocabItem};
use std::{
    path::Path,
    sync::mpsc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub struct Session {
    pub engine: Engine,
    pub saved: Saved,
    pub library: Vec<Entry>,
    pub entry: Option<Entry>,
    pub book: Book,
    /// Length of the current track/chapter in seconds, when known.
    pub total: Option<f32>,
    pub wants_play: bool,
    pub sleep_at: Option<Instant>,
    pub sleep_minutes: Option<u64>,
    pub vocab: Vocab,
    pub transcriber: Transcriber,
    /// The book the running (or last) transcription job belongs to.
    pub job_book: String,
    /// Messages for the UI to show as toasts.
    pub toasts: Vec<String>,
    /// Set when a library scan replaced `library`; the UI drops its cover caches and clears this.
    pub library_replaced: bool,
    /// Fixed position for screenshots and tests; `None` in normal use.
    pub pos_override: Option<f32>,
    base: f32,
    same_file_next: bool,
    /// Pause once playback passes this position (used to play a single saved phrase).
    play_until: Option<(f32, Instant)>,
    picker_rx: Option<mpsc::Receiver<Option<std::path::PathBuf>>>,
    last_save: Instant,
    scan_rx: Option<mpsc::Receiver<Vec<Entry>>>,
    waker: Option<rust_glass::Waker>,
}

fn nanos() -> usize {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as usize)
}

impl Session {
    pub fn new() -> Self {
        let (saved, library) = load_saved();
        let mut engine = Engine::new(&saved.eq);
        engine.set_volume(saved.volume);
        engine.set_speed(saved.speed);
        let mut s = Self {
            engine,
            saved,
            library,
            entry: None,
            book: Book::default(),
            total: None,
            wants_play: false,
            sleep_at: None,
            sleep_minutes: None,
            vocab: Vocab::load(),
            transcriber: Transcriber::new(),
            job_book: String::new(),
            toasts: vec![],
            library_replaced: false,
            pos_override: None,
            base: 0.0,
            same_file_next: false,
            play_until: None,
            picker_rx: None,
            last_save: Instant::now(),
            scan_rx: None,
            waker: None,
        };
        if !s.engine.has_output() {
            s.toast("No audio output device found.");
        }
        s
    }

    /// Called once the window exists: lets background scans wake the UI, and resumes the last book.
    pub fn start(&mut self, waker: Option<rust_glass::Waker>, open_arg: Option<&Path>) {
        self.waker = waker;
        if self.library.is_empty() && !self.saved.roots.is_empty() {
            self.start_scan();
        }
        let opened = open_arg.is_some_and(|p| self.open_path(p));
        if !opened {
            if let Some(id) = self.saved.last.clone() {
                if let Some(e) = self.library.iter().find(|e| e.id == id).cloned() {
                    self.open_entry(e, false);
                }
            }
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toasts.push(msg.into());
    }

    pub fn effective_speed(&self) -> f32 {
        self.book.speed.unwrap_or(self.saved.speed)
    }

    // ---- library ----

    pub fn start_scan(&mut self) {
        if self.saved.roots.is_empty() {
            self.library.clear();
            self.library_replaced = true;
            save_library(&self.library);
            return;
        }
        let roots = self.saved.roots.clone();
        let waker = self.waker.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut out = vec![];
            for r in &roots {
                walk(r, &mut out);
            }
            prune_missing_entries(&mut out);
            out.sort_by_key(|e| e.title.to_lowercase());
            let _ = tx.send(out);
            if let Some(w) = waker {
                w.wake();
            }
        });
        self.scan_rx = Some(rx);
    }

    pub fn scanning(&self) -> bool {
        self.scan_rx.is_some()
    }

    pub fn add_root(&mut self, dir: &Path) {
        if !self.saved.roots.iter().any(|r| r == dir) {
            self.saved.roots.push(dir.to_path_buf());
            self.persist_state();
        }
        self.start_scan();
        self.toast(format!("Scanning {}...", dir.display()));
    }

    pub fn remove_root(&mut self, i: usize) {
        if i < self.saved.roots.len() {
            self.saved.roots.remove(i);
            self.persist_state();
            self.start_scan();
        }
    }

    fn drop_current(&mut self) {
        self.engine.stop();
        self.entry = None;
        self.wants_play = false;
    }

    pub fn prune_library_now(&mut self) {
        let removed = prune_missing_entries(&mut self.library);
        self.saved.recent.retain(|id| self.library.iter().any(|e| &e.id == id));
        if self.entry.as_ref().is_some_and(|cur| !self.library.iter().any(|e| e.id == cur.id)) {
            self.drop_current();
        }
        save_library(&self.library);
        self.persist_state();
        self.toast(if removed > 0 { format!("Removed {removed} missing item(s).") } else { "No missing files found.".into() });
    }

    pub fn remove_entry(&mut self, id: &str) {
        self.library.retain(|e| e.id != id);
        self.saved.recent.retain(|x| x != id);
        if self.entry.as_ref().is_some_and(|e| e.id == id) {
            self.drop_current();
        }
        save_library(&self.library);
        self.persist_state();
        self.toast("Removed from library.");
    }

    // ---- opening and playing ----

    pub fn open_id(&mut self, id: &str) {
        if let Some(e) = self.library.iter().find(|e| e.id == id).cloned() {
            self.open_entry(e, true);
        }
    }

    pub fn open_entry(&mut self, e: Entry, autoplay: bool) {
        self.persist_state();
        let b = self.saved.books.get(&e.id).cloned().unwrap_or_default();
        let (i, secs) = if b.index < e.tracks.len() { (b.index, b.secs) } else { (0, 0) };
        self.book = b;
        self.book.index = i;
        self.saved.recent.retain(|x| x != &e.id);
        self.saved.recent.insert(0, e.id.clone());
        self.saved.recent.truncate(12);
        self.entry = Some(e);
        self.play_index(i, secs as f32, autoplay);
    }

    pub fn open_path(&mut self, path: &Path) -> bool {
        let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let target = canon(path);
        for e in &self.library {
            if let Some(track_idx) = e.tracks.iter().position(|t| canon(&t.path) == target) {
                let e = e.clone();
                let chaptered = e.tracks.iter().filter(|t| canon(&t.path) == target).count() > 1;
                self.open_entry(e, true);
                if !chaptered {
                    self.play_index(track_idx, 0.0, true);
                }
                return true;
            }
        }
        if let Some(e) = entry_from_file(path) {
            self.open_entry(e, true);
            return true;
        }
        false
    }

    pub fn play_index(&mut self, i: usize, start: f32, autoplay: bool) {
        self.play_until = None;
        self.pos_override = None;
        let Some((path, known, cstart)) =
            self.entry.as_ref().and_then(|e| e.tracks.get(i)).map(|t| (t.path.clone(), t.dur, t.start))
        else {
            return;
        };
        if !path.exists() {
            self.toast("Audio file missing on disk.");
            self.prune_library_now();
            return;
        }
        self.same_file_next =
            self.entry.as_ref().and_then(|e| e.tracks.get(i + 1)).is_some_and(|next| next.path == path);
        let target = cstart + start.max(0.0);
        let speed = self.effective_speed();
        self.engine.set_speed(speed);

        // Same file already loaded (chapters of one m4b): just seek.
        if self.engine.loaded() && self.engine.path.as_deref() == Some(path.as_path()) && !self.engine.finished() {
            self.engine.seek(target);
            if autoplay {
                self.engine.play();
            } else {
               self.engine.pause();  
            }
            self.base = cstart;
            if known > 0.0 {
                self.total = Some(known);
            }
            self.wants_play = autoplay;
            self.book.index = i;
            return;
        }
        if let Err(e) = self.engine.open(&path, target, autoplay) {
            self.toast(format!("Can't play {}: {e}", path.display()));
            return;
        }
        if known > 0.0 {
            self.total = Some(known);
        } else {
            self.total = self.engine.total;
        }
        self.base = cstart;
        self.wants_play = autoplay;
        self.book.index = i;
    }

    // ---- transport ----

    /// Position within the current track/chapter, in seconds.
    pub fn pos(&self) -> f32 {
        if let Some(p) = self.pos_override {
            return p;
        }
        if self.engine.loaded() { (self.engine.pos() - self.base).max(0.0) } else { 0.0 }
    }

    pub fn is_playing(&self) -> bool {
        self.engine.is_playing()
    }

    pub fn toggle(&mut self) {
        if !self.engine.loaded() {
            return;
        }
        if self.engine.is_paused() {
            self.engine.play();
            self.wants_play = true;
        } else {
            self.engine.pause();
            self.wants_play = false;
        }
    }

    pub fn seek_to(&mut self, secs: f32) {
        let mut secs = secs.max(0.0);
        if let Some(t) = self.total {
            secs = secs.min((t - 0.05).max(0.0));
        }
        self.engine.seek(secs + self.base);
    }

    pub fn skip(&mut self, delta: f32) {
        let p = self.pos();
        self.seek_to(p + delta);
    }

    pub fn next_track(&mut self) {
        let n = self.entry.as_ref().map_or(0, |e| e.tracks.len());
        if self.book.index + 1 < n {
            self.play_index(self.book.index + 1, 0.0, true);
        } else {
            self.wants_play = false;
            self.toast("Finished the last track.");
        }
    }

    pub fn prev_track(&mut self) {
        if self.pos() > 3.0 || self.book.index == 0 {
            self.seek_to(0.0);
        } else {
            let w = self.wants_play;
            self.play_index(self.book.index - 1, 0.0, w);
        }
    }

    pub fn goto_track(&mut self, i: usize) {
        let w = self.wants_play;
        self.play_index(i, 0.0, w);
    }

    pub fn shuffle(&mut self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        // The egui build derived this from `Instant::now().elapsed()`, which is ~0, so it always
        // picked the first item. Use real clock nanoseconds instead.
        let n = nanos();
        if let Some(e) = self.library.iter().find(|e| e.id == ids[n % ids.len()]).cloned() {
            let track = if e.tracks.is_empty() { 0 } else { (n / 7) % e.tracks.len() };
            self.open_entry(e, true);
            self.play_index(track, 0.0, true);
        }
    }

    /// Pauses and forgets that playback was wanted (the Stop media key).
    pub fn stop_playback(&mut self) {
        self.engine.pause();
        self.wants_play = false;
    }

    pub fn set_speed(&mut self, v: f32) {
        self.saved.speed = v;
        if self.entry.is_some() {
            self.book.speed = Some(v);
        }
        self.engine.set_speed(v);
    }

    pub fn set_volume(&mut self, v: f32) {
        self.saved.volume = v;
        self.engine.set_volume(v);
    }

    pub fn set_sleep(&mut self, minutes: Option<u64>) {
        self.sleep_minutes = minutes;
        self.sleep_at = minutes.map(|m| Instant::now() + Duration::from_secs(m * 60));
        match minutes {
            Some(m) => self.toast(format!("Sleep timer set for {m} min.")),
            None => self.toast("Sleep timer off."),
        }
    }

    // ---- bookmarks ----

    pub fn add_bookmark(&mut self) {
        let Some(e) = &self.entry else { return };
        let secs = self.pos() as u64;
        if self.book.bookmarks.iter().any(|b| b.file == self.book.index && b.secs == secs) {
            self.toast("Bookmark already exists.");
            return;
        }
        let name = e.tracks.get(self.book.index).map(|t| t.title.clone()).unwrap_or_else(|| format!("Track {}", self.book.index + 1));
        self.book.bookmarks.push(Bookmark { file: self.book.index, secs, note: format!("{} ({})", name, fmt(secs as f32)) });
        self.persist_state();
        self.toast("Bookmark added.");
    }

    pub fn go_bookmark(&mut self, i: usize) {
        if let Some(b) = self.book.bookmarks.get(i).cloned() {
            if self.entry.as_ref().is_none_or(|e| b.file >= e.tracks.len()) {
                self.toast("Bookmark track no longer exists.");
                return;
            }
            let w = self.wants_play;
            self.play_index(b.file, b.secs as f32, w);
        }
    }

    pub fn del_bookmark(&mut self, i: usize) {
        if i < self.book.bookmarks.len() {
            self.book.bookmarks.remove(i);
            self.persist_state();
        }
    }

    // ---- saved phrases ----

    pub fn play_phrase(&mut self, book_id: &str, track: usize, t0: f32, t1: f32) {
        if self.entry.as_ref().map(|e| e.id.as_str()) != Some(book_id) {
            match self.library.iter().find(|e| e.id == book_id).cloned() {
                Some(e) => self.open_entry(e, false),
                None => {
                    self.toast("That book is no longer in the library.");
                    return;
                }
            }
        }
        self.play_index(track, (t0 - 0.15).max(0.0), true);
        self.play_until = Some((t1 + 0.15, Instant::now()));
    }

    pub fn voc_act(&mut self, a: VocAct) {
        match a {
            VocAct::Play(id) => {
                if let Some(it) = self.vocab.items.iter().find(|i| i.id == id).cloned() {
                    self.play_phrase(&it.book_id, it.track, it.t0, it.t1);
                }
            }
            VocAct::Delete(id) => self.vocab.remove(id),
            VocAct::Review(id, knew) => self.vocab.review(id, knew),
        }
    }

    // ---- read-along and transcription ----

    pub fn transcription_status(&self) -> Status {
        self.transcriber.status()
    }

    /// (transcript key, chapter title, chapter length, saved phrase ranges) for the current chapter.
    pub fn ra_info(&self) -> Option<(String, String, f32, Vec<(f32, f32)>)> {
        let e = self.entry.as_ref()?;
        let t = e.tracks.get(self.book.index)?;
        let saved = self
            .vocab
            .items
            .iter()
            .filter(|v| v.book_id == e.id && v.track == self.book.index)
            .map(|v| (v.t0, v.t1))
            .collect();
        let dur = if t.dur > 0.0 { t.dur } else { self.total.unwrap_or(0.0) };
        Some((transcribe::track_key(&t.path, t.start), t.title.clone(), dur, saved))
    }

    pub fn start_transcription(&mut self) {
        let Some(e) = &self.entry else { return };
        let book_id = e.id.clone();
        let jobs: Vec<TrackJob> = e
            .tracks
            .iter()
            .map(|t| TrackJob { key: transcribe::track_key(&t.path, t.start), path: t.path.clone(), start: t.start, dur: t.dur })
            .collect();
        if jobs.iter().all(|j| j.dur <= 1.0 || transcribe::load(&j.key).is_complete(j.dur)) {
            return;
        }
        let hint = (self.book.index, self.pos());
        self.job_book = book_id;
        self.transcriber.start(self.saved.whisper_model, jobs, hint, self.waker.clone());
    }

    /// Called when read-along is opened: starts transcribing if the user wants that.
    pub fn read_along_opened(&mut self) {
        let same_book = self.entry.as_ref().is_some_and(|e| e.id == self.job_book);
        if self.saved.auto_transcribe && !(self.transcriber.status().active && same_book) {
            self.start_transcription();
        }
    }

    /// Applies everything except `RaAct::Close`, which only the view can act on.
    pub fn apply_ra(&mut self, a: RaAct) {
        match a {
            RaAct::Seek(t) => self.seek_to(t),
            RaAct::Save { text, context, t0, t1 } => {
                if let Some(e) = &self.entry {
                    self.vocab.add(VocabItem {
                        id: vocab::now_ms(),
                        text,
                        context,
                        book_id: e.id.clone(),
                        book_title: e.title.clone(),
                        track: self.book.index,
                        t0,
                        t1,
                        added: vocab::now(),
                        level: 0,
                        due: 0,
                        right: 0,
                        wrong: 0,
                    });
                    self.toast("Saved to vocabulary.");
                }
            }
            RaAct::PlayPhrase(t0, t1) => {
                self.seek_to(t0);
                self.engine.play();
                self.wants_play = true;
                self.play_until = Some((t1, Instant::now()));
            }
            RaAct::Transcribe => self.start_transcription(),
            RaAct::Cancel => self.transcriber.cancel(),
            RaAct::Close => {}
        }
    }

    // ---- equalizer and tags ----

    /// Pushes the saved EQ settings to the audio thread and writes them to disk.
    pub fn eq_changed(&mut self) {
        self.engine.eq.sync(&self.saved.eq);
        self.persist_state();
    }

    /// Writes tags (and for chaptered files, chapter titles) and updates the library to match.
    /// Returns the entry id and whether the cover changed. Playback of an affected file is
    /// stopped while it is written and resumed at the same position afterwards.
    pub fn save_metadata(&mut self, req: TagSaveRequest) -> Result<(String, bool), String> {
        let entry_id = match &req.scope {
            EditScope::Album { entry_id } | EditScope::Track { entry_id, .. } => entry_id.clone(),
        };
        let lib_idx = self.library.iter().position(|e| e.id == entry_id).ok_or("Album not found in library.")?;
        let target_paths: Vec<std::path::PathBuf> = match &req.scope {
            EditScope::Album { .. } => self.library[lib_idx].tracks.iter().map(|t| t.path.clone()).collect(),
            EditScope::Track { track_idx, .. } => {
                self.library[lib_idx].tracks.get(*track_idx).map(|t| vec![t.path.clone()]).unwrap_or_default()
            }
        };

        let mut resume: Option<(usize, f32, bool)> = None;
        if let Some(cur) = self.engine.path.clone() {
            if target_paths.iter().any(|p| *p == cur) {
                resume = Some((self.book.index, self.pos(), self.wants_play));
                self.engine.stop();
            }
        }

        let chapter_res = match &req.scope {
            EditScope::Track { track_idx, is_chaptered: true, .. } if !req.title.trim().is_empty() => {
                match self.library[lib_idx].tracks.get(*track_idx).map(|t| t.path.clone()) {
                    Some(target) => {
                        let chapters: Vec<(f32, f32, String)> = self.library[lib_idx]
                            .tracks
                            .iter()
                            .enumerate()
                            .filter(|(_, t)| t.path == target)
                            .map(|(i, t)| {
                                let title = if i == *track_idx { req.title.trim().to_string() } else { t.title.clone() };
                                (t.start, t.start + t.dur, title)
                            })
                            .collect();
                        write_m4b_chapters(&target, &chapters)
                    }
                    None => Ok(()),
                }
            }
            _ => Ok(()),
        };
        let res = chapter_res.and_then(|_| write_tags_batch(&target_paths, &req));

        if res.is_ok() {
            let entry = &mut self.library[lib_idx];
            if !req.album.trim().is_empty() {
                entry.title = req.album.trim().to_string();
            }
            if !req.album_artist.trim().is_empty() {
                entry.album_artist = req.album_artist.trim().to_string();
                entry.author = req.album_artist.trim().to_string();
            }
            if !req.genre.trim().is_empty() {
                entry.genre = req.genre.trim().to_string();
            }
            entry.year = req.year;
            match &req.scope {
                EditScope::Album { .. } => {
                    for t in &mut entry.tracks {
                        if !req.genre.trim().is_empty() {
                            t.genre = req.genre.trim().to_string();
                        }
                    }
                }
                EditScope::Track { track_idx, .. } => {
                    if let Some(t) = entry.tracks.get_mut(*track_idx) {
                        if !req.title.trim().is_empty() {
                            t.title = req.title.trim().to_string();
                        }
                        if !req.artist.trim().is_empty() {
                            t.artist = req.artist.trim().to_string();
                        }
                        if !req.genre.trim().is_empty() {
                            t.genre = req.genre.trim().to_string();
                        }
                    }
                }
            }
            if self.entry.as_ref().map(|e| e.id.as_str()) == Some(entry_id.as_str()) {
                self.entry = Some(self.library[lib_idx].clone());
            }
            save_library(&self.library);
        }
        if let Some((idx, secs, was_playing)) = resume {
            self.play_index(idx, secs, was_playing);
        }
        res.map(|()| (entry_id, !matches!(req.cover_action, CoverAction::Unchanged)))
    }

    // ---- folder picker (runs off the UI thread so the window never freezes) ----

    pub fn pick_folder(&mut self) {
        if self.picker_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let _ = tx.send(rfd::FileDialog::new().set_title("Add a library folder").pick_folder());
            if let Some(w) = waker {
                w.wake();
            }
        });
        self.picker_rx = Some(rx);
    }

    pub fn picking(&self) -> bool {
        self.picker_rx.is_some()
    }

    // ---- persistence and per-frame upkeep ----

    pub fn persist_state(&mut self) {
        if let Some(e) = &self.entry {
            self.book.secs = self.pos() as u64;
            self.saved.books.insert(e.id.clone(), self.book.clone());
            self.saved.last = Some(e.id.clone());
        }
        save_state(&self.saved);
        self.last_save = Instant::now();
    }

    /// Per-frame upkeep: scan results, auto-advance, sleep timer, periodic save.
    pub fn tick(&mut self) {
      if let Some(r) = &self.scan_rx {
            match r.try_recv() {
                Ok(lib) => {
                    self.library = lib;
                    self.scan_rx = None;
                    self.library_replaced = true;
                    save_library(&self.library);
                    self.persist_state();
                    self.toast(format!("Library updated: {} item(s).", self.library.len()));
                }
                Err(mpsc::TryRecvError::Disconnected) => self.scan_rx = None,
                Err(mpsc::TryRecvError::Empty) => {}
                }
        }
        if let Some(r) = &self.picker_rx {
            match r.try_recv() {
                Ok(dir) => {
                    self.picker_rx = None;
                    if let Some(d) = dir {
                        self.add_root(&d);
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => self.picker_rx = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some((end, since)) = self.play_until {
            if since.elapsed() > Duration::from_millis(400) && self.pos() >= end {
                self.engine.pause();
                self.wants_play = false;
                self.play_until = None;
            }
        }
        if self.engine.finished() && self.wants_play {
            self.next_track();
        }
        if self.same_file_next && self.wants_play {
            if let Some(t) = self.total {
                if t > 1.0 && self.pos() >= t - 0.1 {
                    self.next_track();
                }
            }
        }
        if let Some(t) = self.sleep_at {
            if Instant::now() >= t {
                self.engine.pause();
                self.wants_play = false;
                self.sleep_at = None;
                self.sleep_minutes = None;
                self.toast("Sleep timer ended. Playback paused.");
            }
        }
        if self.is_playing() && self.last_save.elapsed() > Duration::from_secs(5) {
            self.persist_state();
        }
    }
}

/// Opens a folder in the system file manager.
pub fn open_in_file_manager(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    let cmd = "explorer";
    #[cfg(target_os = "macos")]
    let cmd = "open";
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let cmd = "xdg-open";
    std::process::Command::new(cmd).arg(path).spawn().map(|_| ())
}

/// Opens a web URL in the system default browser.
pub fn open_url(url: &str) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        return std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .map(|_| ());
    }
    #[cfg(target_os = "macos")]
    {
        return std::process::Command::new("open").arg(url).spawn().map(|_| ());
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn().map(|_| ())
    }
}
