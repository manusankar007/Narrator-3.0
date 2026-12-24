//! rust-glass UI for Narrator. All behavior lives in `session`; this file only draws and
//! forwards user intent. Top-bar + split-pane library layout with native rust-glass panels.
use crate::{
    eq_view::{self, EqUi},
    hotkeys::{Hotkeys, MediaKey},
    kit::{BAR_H, MARGIN, ellipsize, upload_logo},
    library::{CoverWorker, EXTS, fmt, progress, remaining_secs},
    mesh_grid::MeshGrid,
    mini::MiniMode,
    readalong::ReadAlong,
    session::{Session, open_in_file_manager, open_url},
    state::UpdateMode,
    tag_editor::{CoverAction, TagEditorState, read_extended_tags},
    tag_view::{self, TagAct},
    theme::{
        ACCENT_SWATCHES, ThemePreset, accent_color, apply_theme, clamp_accent_for_theme,
        contrast_text, paint_backdrop,
    },
    transcribe::{self, Model},
    updater::{self, RestartPlan, UpdateEvent, UpdateState},
    viz::Visualizer,
    window::WindowCtl,
};
use rust_glass::{
    Quality,
    context::HostCommand,
    input::Key,
    prelude::*,
    text::{TextStyle, Weight},
};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};

const SPEEDS: [f32; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
const SEEK_STEPS: [u32; 5] = [5, 10, 15, 20, 30];
const V_ALBUMS: usize = 0;
const V_ARTISTS: usize = 1;
const V_GENRES: usize = 2;
const V_FOLDERS: usize = 3;
const V_READ_ALONG: usize = 4;
const V_NOW_PLAYING: usize = 5;
const V_SETTINGS: usize = 6;

const SIDEBAR_W: f32 = 204.0;
const SEARCH_H: f32 = 48.0;
const QUEUE_W: f32 = 320.0;
const CARD_TEXT: f32 = 42.0;

const ARTIST_MODES: [&str; 3] = ["Album artists", "Song artists", "All artists"];
const SORT_LABELS: [&str; 3] = ["By album artist", "By title", "By year"];

/// Quantizes non-scrubbing slider positions so steady playback only steps when the thumb
/// moves noticeably, avoiding continuous 60+ FPS glass thumb spring repaints.
fn slider_display_pos(pos: f32, total: f32, width_pt: f32, scrub: Option<f32>) -> f32 {
    if let Some(v) = scrub {
        return v;
    }
    let step = (total / (width_pt * 0.5).max(1.0)).max(1.0);
    if total > 0.0 {
        ((pos / step).floor() * step).min(total)
    } else {
        pos
    }
}

pub struct Narrator {
    s: Session,
    worker: Option<CoverWorker>,
    logo: Option<ImageId>,
    covers: HashMap<String, Option<ImageId>>,
    backs: HashMap<String, Option<ImageId>>,
    accents: HashMap<String, [u8; 3]>,
    nav: usize,
    search: String,
    sort: usize,
    artist_mode: usize,
    artist_asc: bool,
    artist_sel: Option<String>,
    genre_sel: Option<String>,
    queue_open: bool,
    scrub: Option<f32>,
    ra: ReadAlong,
    eq_ui: EqUi,
    tag: TagEditorState,
    playback_menu_open: bool,
    np_right_tab: usize,
    cover_rx: Option<mpsc::Receiver<Result<Option<(Vec<u8>, u32, u32, Vec<u8>)>, String>>>,
    waker: Option<rust_glass::Waker>,
    hk: Option<Hotkeys>,
    viz: Visualizer,
    mesh: MeshGrid,
    mini_viz: bool,
    mini: MiniMode,
    win: Option<WindowCtl>,
    pub shortcuts_fired: u32,
    folder_root: usize,
    folder_dir: Option<PathBuf>,
    folder_filter: String,
    folder_asc: bool,
    folder_cache: Option<(PathBuf, Vec<PathBuf>, Vec<PathBuf>)>,
    applied: Option<(ThemePreset, [u8; 3])>,
    pending_open: Option<PathBuf>,
    update_state: UpdateState,
    update_rx: Option<mpsc::Receiver<UpdateEvent>>,
    about_detail: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq)]
enum CardAct {
    Open,
    Edit,
}

fn card(
    ui: &mut Ui,
    w: f32,
    cover: Option<ImageId>,
    title: &str,
    sub: &str,
    prog: f32,
    is_cur: bool,
    accent: Color,
) -> Response {
    let r = ui.allocate_response(vec2(w, w + CARD_TEXT), Sense::Click);
    let art = rect(r.rect.min.x, r.rect.min.y, w, w);
    let t1 = ellipsize(ui, title, &TextStyle::new(13.0).weight(Weight::Semibold), w);
    let t2 = ellipsize(ui, sub, &TextStyle::new(11.5), w);
    let badge_lbl = is_cur.then(|| ui.layout_text("Playing", &TextStyle::new(10.0).weight(Weight::Semibold)));
    let (tc, sc, fill) = (
        ui.surface.text_color(),
        ui.surface.secondary_color(),
        ui.surface.fill_color(),
    );
    let mut p = ui.painter();
    match cover {
        Some(img) => p.image(art, Corner::Radius(12.0), img, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE),
        None => {
            p.fill(art, Corner::Radius(12.0), fill);
            p.icon(art.center(), (w * 0.3).min(42.0), Icon::Music, sc);
        }
    }
    if r.hovered {
        p.fill(art, Corner::Radius(12.0), Color::BLACK.alpha(0.18));
        p.icon(art.center(), 24.0, Icon::Play, Color::WHITE);
    }
    if let Some(bl) = &badge_lbl {
        let badge = rect(art.max.x - 52.0, art.min.y + 6.0, 46.0, 18.0);
        p.fill(badge, Corner::Radius(9.0), accent);
        p.text(
            vec2(badge.center().x - bl.size.x / 2.0, badge.center().y - bl.size.y / 2.0),
            bl,
            contrast_text(accent),
        );
    }
    if prog > 0.0 {
        let bar = rect(art.min.x + 6.0, art.max.y - 10.0, w - 12.0, 3.5);
        p.fill(bar, Corner::Radius(2.0), Color::BLACK.alpha(0.45));
        p.fill(
            rect(bar.min.x, bar.min.y, bar.width() * prog.clamp(0.0, 1.0), 3.5),
            Corner::Radius(2.0),
            accent,
        );
    }
    p.text(vec2(r.rect.min.x, art.max.y + 6.0), &t1, if is_cur { accent } else { tc });
    p.text(vec2(r.rect.min.x, art.max.y + 23.0), &t2, sc);
    r
}

fn monogram_row(ui: &mut Ui, w: f32, name: &str, selected: bool, acc: Color) -> bool {
    let r = ui.allocate_response(vec2(w, 38.0), Sense::Click);
    let initial: String = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .unwrap_or('?')
        .to_uppercase()
        .collect();
    let badge_t = ui.layout_text(&initial, &TextStyle::new(12.5).weight(Weight::Semibold));
    let label_t = ellipsize(ui, name, &TextStyle::new(13.5), (w - 46.0).max(40.0));
    let (tc, fill) = (ui.surface.text_color(), ui.surface.fill_color());
    let badge_col = if selected { acc } else { acc.alpha(0.75) };
    let mut p = ui.painter();
    if selected {
        p.fill(r.rect, Corner::Radius(10.0), acc.alpha(0.22));
    } else if r.hovered {
        p.fill(r.rect, Corner::Radius(10.0), fill);
    }
    let b = rect(r.rect.min.x + 6.0, r.rect.center().y - 13.0, 26.0, 26.0);
    p.fill(b, Corner::Radius(13.0), badge_col);
    p.text(
        vec2(b.center().x - badge_t.size.x / 2.0, b.center().y - badge_t.size.y / 2.0),
        &badge_t,
        contrast_text(badge_col),
    );
    p.text(
        vec2(r.rect.min.x + 40.0, r.rect.center().y - label_t.size.y / 2.0),
        &label_t,
        if selected { acc } else { tc },
    );
    r.clicked
}

impl Narrator {
    pub fn new() -> Self {
        Self {
            s: Session::new(),
            worker: None,
            logo: None,
            covers: HashMap::new(),
            backs: HashMap::new(),
            accents: HashMap::new(),
            nav: V_ALBUMS,
            search: String::new(),
            sort: 0,
            artist_mode: 0,
            artist_asc: true,
            artist_sel: None,
            genre_sel: None,
            queue_open: true,
            scrub: None,
            ra: ReadAlong::default(),
            eq_ui: EqUi::default(),
            tag: TagEditorState::default(),
            playback_menu_open: false,
            np_right_tab: 0,
            cover_rx: None,
            waker: None,
            hk: None,
            viz: Visualizer::new(),
            mesh: MeshGrid::new(),
            mini_viz: false,
            mini: MiniMode::default(),
            win: None,
            shortcuts_fired: 0,
            folder_root: 0,
            folder_dir: None,
            folder_filter: String::new(),
            folder_asc: true,
            folder_cache: None,
            applied: None,
            pending_open: std::env::args_os().nth(1).map(PathBuf::from),
            update_state: UpdateState::Idle,
            update_rx: None,
            about_detail: None,
        }
    }

    pub fn eq_gains(&self) -> ([f32; 10], String) {
        (self.s.saved.eq.gains, self.s.saved.eq.active_profile.clone())
    }

    pub fn viz_mode(&self) -> usize {
        self.viz.mode
    }

    pub fn load_demo(&mut self, view: usize) {
        use crate::library::{Entry, Track};
        let names = [
            "The Hobbit", "Dune", "Piranesi", "Meditations", "Kafka on the Shore",
            "Project Hail Mary", "Sapiens", "Neuromancer", "The Odyssey", "Circe",
            "Middlemarch", "Walden",
        ];
        let authors = [
            "J.R.R. Tolkien", "Frank Herbert", "Susanna Clarke",
            "Marcus Aurelius", "Haruki Murakami", "Andy Weir",
        ];
        self.s.library = names.iter().enumerate().map(|(i, n)| Entry {
            id: format!("demo{i}"),
            title: n.to_string(),
            author: authors[i % authors.len()].into(),
            album_artist: String::new(),
            genre: if i % 3 == 0 { "Fantasy".into() } else { "Fiction".into() },
            year: Some(1950 + i as u32 * 5),
            tracks: (0..8).map(|k| Track {
                path: PathBuf::from(format!("/demo/{i}/{k}.mp3")),
                title: format!("Chapter {}: The Road Goes Ever On", k + 1),
                artist: String::new(),
                genre: String::new(),
                dur: 1500.0 + k as f32 * 60.0,
                start: 0.0,
            }).collect(),
        }).collect();
        self.s.saved.recent = vec!["demo1".into(), "demo2".into(), "demo0".into()];
        self.s.entry = self.s.library.get(1).cloned();
        self.s.book.index = 2;
        self.s.book.bookmarks.push(crate::library::Bookmark {
            file: 2,
            secs: 600,
            note: "Chapter 3 (10:00)".into(),
        });
        self.s.total = Some(1620.0);
        self.s.saved.roots = vec![PathBuf::from("/tmp/demo_music")];
        if view == 3 {
            self.folder_dir = Some(PathBuf::from("/tmp/demo_music/Fantasy/Dune"));
        }
        if view == 8 {
            let text = "The caravan reached the edge of the dunes just before dawn. Mara counted the water skins twice, because Dr. Helm never trusted a number he had not heard himself.";
            let words: Vec<(f32, f32, String)> = text
                .split_whitespace()
                .enumerate()
                .map(|(i, w)| (i as f32 * 0.42 + 0.3, i as f32 * 0.42 + 0.65, w.to_string()))
                .collect();
            let key = crate::transcribe::track_key(std::path::Path::new("/demo/1/2.mp3"), 0.0);
            crate::transcribe::save(&key, &crate::transcribe::Transcript { words, done: vec![0] });
            self.s.pos_override = Some(9.0);
            if std::env::var("RA_SELECT").is_ok() {
                self.ra.select(12, 14);
            }
        }
        if view == 9 {
            self.s.saved.eq = crate::equalizer::EqConfig {
                enabled: true,
                active_profile: "Rock".into(),
                gains: crate::equalizer::PRESETS[6].1,
                custom_presets: vec![],
            };
            self.eq_ui.open = true;
        }
        if view == 10 {
            self.edit_track("demo1", 2);
        }
        if view == 11 || view == 13 {
            self.mini.want = true;
            self.mini_viz = view == 13;
        }
        if view == 12 || view == 13 {
            let mut bands = [0.0f32; crate::shader::BANDS];
            for (i, b) in bands.iter_mut().enumerate() {
                let t = i as f32 / crate::shader::BANDS as f32;
                *b = (1.0 - t).powf(1.4) * 0.95 + 0.25 * (t * 20.0).sin().abs() * (1.0 - t);
            }
            self.viz.set_demo(bands, 0.75, 6.3);
            self.viz.mode = std::env::var("VIZ_MODE").ok().and_then(|m| m.parse().ok()).unwrap_or(0);
            self.s.saved.viz_enabled = true;
        }
        self.nav = match view {
            12 => V_NOW_PLAYING,
            7 | 8 => V_READ_ALONG,
            0 | 1 | 2 | 3 | 4 | 5 | 6 => view,
            _ => V_ALBUMS,
        };
    }

    fn accent(&self) -> [u8; 3] {
        if self.s.saved.auto_accent {
            if let Some(&raw) = self.s.entry.as_ref().and_then(|e| self.accents.get(&e.id)) {
                return clamp_accent_for_theme(raw, self.s.saved.theme.is_dark());
            }
        }
        self.s.saved.accent
    }

    fn drop_images(&mut self, ctx: &mut Context) {
        for (_, img) in self.covers.drain().chain(self.backs.drain()) {
            if let Some(img) = img {
                ctx.remove_image(img);
            }
        }
        self.accents.clear();
        if let Some(w) = &mut self.worker {
            w.clear_in_flight();
        }
    }

    fn receive_covers(&mut self, ctx: &mut Context) {
        let Some(w) = &self.worker else { return };
        while let Some(res) = w.try_recv() {
            if !self.covers.contains_key(&res.id) {
                let img = res.cover.map(|c| ctx.add_image(c.size[0] as u32, c.size[1] as u32, c.rgba));
                self.covers.insert(res.id.clone(), img);
            }
            if let Some(a) = res.accent {
                self.accents.insert(res.id.clone(), a);
            }
            if let Some(b) = res.backdrop {
                let img = ctx.add_image(b.size[0] as u32, b.size[1] as u32, b.rgba);
                if let Some(Some(old)) = self.backs.insert(res.id, Some(img)) {
                    ctx.remove_image(old);
                }
            }
        }
    }

    fn sort_indices(&self, idxs: &mut [usize]) {
        let lib = &self.s.library;
        match self.sort {
            1 => idxs.sort_by_key(|&i| lib[i].title.to_lowercase()),
            2 => idxs.sort_by(|&a, &b| {
                lib[b]
                    .year
                    .unwrap_or(0)
                    .cmp(&lib[a].year.unwrap_or(0))
                    .then_with(|| lib[a].title.to_lowercase().cmp(&lib[b].title.to_lowercase()))
            }),
            _ => idxs.sort_by_key(|&i| {
                (lib[i].effective_album_artist().to_lowercase(), lib[i].title.to_lowercase())
            }),
        }
    }

    fn entry_card(&mut self, ui: &mut Ui, i: usize, w: f32) -> Option<CardAct> {
        let e = &self.s.library[i];
        if !self.covers.contains_key(&e.id) {
            if let Some(wk) = &mut self.worker {
                wk.request(e, false);
            }
        }
        let cover = self.covers.get(&e.id).copied().flatten();
        let is_cur = self.s.entry.as_ref().is_some_and(|cur| cur.id == e.id);
        let prog = if is_cur {
            progress(e, &self.s.book, self.s.pos())
        } else {
            self.s.saved.books.get(&e.id).map_or(0.0, |b| progress(e, b, 0.0))
        };
        let acc = accent_color(self.accent());
        let r = card(ui, w, cover, &e.title, e.effective_album_artist(), prog, is_cur, acc);
        if r.secondary_clicked {
            Some(CardAct::Edit)
        } else if r.clicked {
            Some(CardAct::Open)
        } else {
            None
        }
    }

    fn album_grid(&mut self, ui: &mut Ui, idxs: &[usize], target_w: f32) -> Option<(String, CardAct)> {
        let gap = ui.spacing;
        let avail = ui.available_width();
        let cols = (((avail + gap) / (target_w + gap)).floor() as usize).max(1);
        let cw = ((avail - (cols - 1) as f32 * gap) / cols as f32).floor().max(84.0);
        let rows = idxs.len().div_ceil(cols);
        let mut clicked = None;
        ScrollArea::new().insets(0.0, 0.0).show_rows(ui, cw + CARD_TEXT, rows, |ui, range| {
            for r in range {
                ui.horizontal(|ui| {
                    for k in 0..cols {
                        let Some(&i) = idxs.get(r * cols + k) else { break };
                        if let Some(act) = self.entry_card(ui, i, cw) {
                            clicked = Some((self.s.library[i].id.clone(), act));
                        }
                    }
                });
            }
        });
        clicked
    }

    fn album_header(&mut self, ui: &mut Ui, idxs: &[usize]) {
        let acc = accent_color(self.accent());
        let n = idxs.len();
        let (mut do_shuffle, mut cycle_sort) = (false, false);
        ui.horizontal(|ui| {
            let count = ui.layout_text(&n.to_string(), &TextStyle::new(15.5).weight(Weight::Semibold));
            let r = ui.allocate_response(vec2(count.size.x + 2.0, 28.0), Sense::Hover);
            ui.painter().text(
                vec2(r.rect.min.x, r.rect.center().y - count.size.y / 2.0),
                &count,
                acc,
            );
            ui.strong(if n == 1 { "Album" } else { "Albums" });
            if ui.button("Shuffle").clicked() {
                do_shuffle = true;
            }
            if ui.button(SORT_LABELS[self.sort]).clicked() {
                cycle_sort = true;
            }
        });
        if do_shuffle {
            let ids: Vec<String> = idxs.iter().map(|&i| self.s.library[i].id.clone()).collect();
            self.s.shuffle(&ids);
            self.queue_open = true;
        }
        if cycle_sort {
            self.sort = (self.sort + 1) % SORT_LABELS.len();
        }
    }

    fn card_hit(&mut self, (id, act): (String, CardAct)) {
        match act {
            CardAct::Open => {
                self.s.open_id(&id);
                self.queue_open = true;
            }
            CardAct::Edit => self.edit_album(&id),
        }
    }

    // ---- mini mode, media keys, shortcuts ----

    fn enter_mini(&mut self) {
        self.eq_ui.open = false;
        self.tag.open = false;
        self.mini.want = true;
    }

    fn media_keys(&mut self) {
        let keys = self.hk.as_ref().map(|h| h.poll()).unwrap_or_default();
        for k in keys {
            match k {
                MediaKey::PlayPause => self.s.toggle(),
                MediaKey::Next => self.s.next_track(),
                MediaKey::Prev => self.s.prev_track(),
                MediaKey::Stop => self.s.stop_playback(),
            }
        }
    }

    fn shortcuts(&mut self, ctx: &mut Context) {
        if ctx.ime_area.is_some() {
            return;
        }
        if ctx.input.take_key(Key::Escape) && self.playback_menu_open {
            self.playback_menu_open = false;
            return;
        }
        if ctx.input.take_key(Key::Space) {
            self.s.toggle();
            self.shortcuts_fired += 1;
        }
        if ctx.input.take_key(Key::Left) {
            self.s.skip_back();
            self.shortcuts_fired += 1;
        }
        if ctx.input.take_key(Key::Right) {
            self.s.skip_forward();
            self.shortcuts_fired += 1;
        }
    }

    fn mini_view(&mut self, ctx: &mut Context) {
        let (pos, total) = (self.s.pos(), self.s.total.unwrap_or(0.0));
        let playing = self.s.is_playing();
        let loaded = self.s.entry.is_some();
        let (title, sub, cover) = match &self.s.entry {
            Some(e) => (
                e.tracks
                    .get(self.s.book.index)
                    .map(|t| t.title.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| e.title.clone()),
                e.effective_album_artist().to_string(),
                self.covers.get(&e.id).copied().flatten(),
            ),
            None => ("Nothing playing".into(), String::new(), None),
        };
        let (mut toggle, mut prev, mut next, mut expand, mut skip) = (false, false, false, false, 0.0f32);
        let (mut seek_to, mut scrub) = (None, self.scrub);
        let (mini_viz, _accent) = (self.mini_viz, self.accent());
        let (mut toggle_viz, mut step_viz) = (false, 0i32);
        let mesh = &self.mesh;
        let sub = if mini_viz { format!("#{} {}", mesh.current().id, mesh.current().name) } else { sub };
        let area = rect(10.0, 10.0, ctx.screen.width() - 20.0, ctx.screen.height() - 20.0);
        Panel::new("mini", area).corner(Corner::Radius(24.0)).padding(12.0).show(ctx, |ui| {
            let w = ui.available_width();
            let side = (ui.available_height() - 205.0).clamp(60.0, w.min(300.0));
            let r = ui.allocate_response(vec2(w, side), Sense::Click);
            let art = rect(r.rect.center().x - side / 2.0, r.rect.min.y, side, side);
            if mini_viz {
                mesh.draw(ui, art, playing);
            }
            if mini_viz && r.clicked {
                step_viz = 1;
            } else if mini_viz && r.secondary_clicked {
                step_viz = -1;
            }
            let (sc, fill) = (ui.surface.secondary_color(), ui.surface.fill_color());
            if !mini_viz {
                let mut p = ui.painter();
                match cover {
                    Some(img) => p.image(art, Corner::Radius(14.0), img, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE),
                    None => {
                        p.fill(art, Corner::Radius(14.0), fill);
                        p.icon(art.center(), (side * 0.3).min(48.0), Icon::Music, sc);
                    }
                }
            }
            let t1 = ellipsize(ui, &title, &TextStyle::new(15.5).weight(Weight::Semibold), w);
            let t2 = ellipsize(ui, &sub, &TextStyle::new(12.5), w);
            let tc = ui.surface.text_color();
            let r = ui.allocate_response(vec2(w, t1.size.y + t2.size.y + 4.0), Sense::Hover);
            let mut p = ui.painter();
            p.text(vec2(r.rect.center().x - t1.size.x / 2.0, r.rect.min.y), &t1, tc);
            p.text(vec2(r.rect.center().x - t2.size.x / 2.0, r.rect.min.y + t1.size.y + 4.0), &t2, sc);
            ui.add_enabled(loaded, |ui| {
                ui.horizontal(|ui| {
                    ui.caption(&fmt(scrub.unwrap_or(pos)));
                    let sw = (ui.available_width() - 80.0).max(60.0);
                    let mut v = slider_display_pos(pos, total, sw, scrub);
                    let r = ui.add(Slider::new(&mut v, 0.0..=total.max(1.0)).width(sw));
                    ui.ctx.access_label(r.id, "Position");
                    if r.changed {
                        scrub = Some(v);
                    }
                    if scrub.is_some() && !r.held {
                        seek_to = scrub.take();
                    }
                    ui.caption(&fmt(total));
                });
                ui.horizontal_centered(|ui| {
                    let step = self.s.saved.seek_secs;
                    if ui.icon_button(Icon::Backward).clicked() { prev = true }
                    if ui.button(&format!("-{step}")).clicked() { skip = -(step as f32) }
                    if Self::play_pause_button(ui, playing, 40.0, accent_color(self.accent())) { toggle = true }
                    if ui.button(&format!("+{step}")).clicked() { skip = step as f32 }
                    if ui.icon_button(Icon::Forward).clicked() { next = true }
                });
            });
            ui.horizontal_centered(|ui| {
                if ui.button("Full player").clicked() {
                    expand = true;
                }
                let b = if mini_viz { Button::new("Visualizer").prominent() } else { Button::new("Visualizer") };
                if ui.add(b).clicked() {
                    toggle_viz = true;
                }
            });
        });
        if toggle_viz { self.mini_viz = !self.mini_viz; }
        if step_viz != 0 { self.mesh.step(step_viz); }
        self.scrub = scrub;
        if toggle { self.s.toggle() }
        if prev { self.s.prev_track() }
        if next { self.s.next_track() }
        if skip != 0.0 { self.s.skip(skip) }
        if let Some(t) = seek_to { self.s.seek_to(t) }
        if expand { self.mini.want = false }
    }

    // ---- tag editor and equalizer windows ----

    fn edit_album(&mut self, id: &str) {
        if let Some(e) = self.s.library.iter().find(|e| e.id == id).cloned() {
            let cover = self.covers.get(id).copied().flatten();
            self.tag.open_album(
                e.id.clone(),
                e.title.clone(),
                e.effective_album_artist().to_string(),
                e.effective_genre().to_string(),
                e.year,
                cover,
            );
        }
    }

    fn edit_track(&mut self, id: &str, idx: usize) {
        let Some(e) = self.s.library.iter().find(|e| e.id == id).cloned() else { return };
        let Some(t) = e.tracks.get(idx) else { return };
        let chaptered = e.tracks.iter().filter(|tr| tr.path == t.path).count() > 1;
        let cover = self.covers.get(id).copied().flatten();
        let (track_num, disc_num, composer, comment) = read_extended_tags(&t.path);
        let artist = if t.artist.trim().is_empty() { e.effective_album_artist().to_string() } else { t.artist.clone() };
        let genre = if t.genre.trim().is_empty() { e.effective_genre().to_string() } else { t.genre.clone() };
        self.tag.open_track(
            e.id.clone(), idx, chaptered, t.title.clone(), artist, e.title.clone(),
            e.effective_album_artist().to_string(), genre, e.year, track_num, disc_num,
            composer, comment, cover,
        );
    }

    fn close_tag_editor(&mut self, ctx: &mut Context) {
        if self.tag.preview_owned {
            if let Some(img) = self.tag.preview_tex.take() {
                ctx.remove_image(img);
            }
        }
        self.tag.open = false;
        self.tag.preview_owned = false;
    }

    fn pick_cover(&mut self) {
        if self.cover_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let waker = self.waker.clone();
        std::thread::spawn(move || {
            let res = (|| {
                let Some(p) = rfd::FileDialog::new().add_filter("Images", &["jpg", "jpeg", "png"]).pick_file() else {
                    return Ok(None);
                };
                let bytes = std::fs::read(&p).map_err(|e| format!("Could not read image: {e}"))?;
                let img = image::load_from_memory(&bytes).map_err(|_| "Unsupported or corrupted image file.".to_string())?;
                let rgba = img.thumbnail(320, 320).to_rgba8();
                Ok(Some((bytes, rgba.width(), rgba.height(), rgba.into_raw())))
            })();
            let _ = tx.send(res);
            if let Some(w) = waker {
                w.wake();
            }
        });
        self.cover_rx = Some(rx);
    }

    fn poll_cover(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.cover_rx else { return };
        match rx.try_recv() {
            Ok(res) => {
                self.cover_rx = None;
                match res {
                    Ok(Some((bytes, w, h, rgba))) => {
                        if self.tag.preview_owned {
                            if let Some(old) = self.tag.preview_tex.take() {
                                ctx.remove_image(old);
                            }
                        }
                        self.tag.preview_tex = Some(ctx.add_image(w, h, rgba));
                        self.tag.preview_owned = true;
                        self.tag.cover_action = CoverAction::Replace(bytes);
                        self.tag.error.clear();
                    }
                    Ok(None) => {}
                    Err(e) => self.tag.error = e,
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => self.cover_rx = None,
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    fn windows(&mut self, ctx: &mut Context) {
        let acc = accent_color(self.accent());
        if self.eq_ui.open && eq_view::show(ctx, &mut self.eq_ui, &mut self.s.saved.eq, acc) {
            self.s.eq_changed();
        }
        self.poll_cover(ctx);
        if self.tag.open {
            for act in tag_view::show(ctx, &mut self.tag) {
                match act {
                    TagAct::PickCover => self.pick_cover(),
                    TagAct::Save(req) => match self.s.save_metadata(req) {
                        Ok((id, cover_changed)) => {
                            if cover_changed {
                                for map in [&mut self.covers, &mut self.backs] {
                                    if let Some(Some(img)) = map.remove(&id) {
                                        ctx.remove_image(img);
                                    }
                                }
                                self.accents.remove(&id);
                                if let Some(w) = &mut self.worker {
                                    w.invalidate(&id);
                                }
                            }
                            self.close_tag_editor(ctx);
                            self.s.toast("Metadata saved.");
                        }
                        Err(e) => self.tag.error = e,
                    },
                }
            }
            if !self.tag.open {
                self.close_tag_editor(ctx);
            }
        }
    }

    // ---- sidebar & search header ----

    fn play_pause_button(ui: &mut Ui, playing: bool, size: f32, accent: Color) -> bool {
        let r = ui.allocate_response(vec2(size, size), Sense::Click);
        let c = r.rect.center();
        let icon_pos = if playing { c } else { vec2(c.x + size * 0.03, c.y) };
        let mut p = ui.painter();
        p.fill(
            r.rect,
            Corner::Radius(size * 0.5),
            if r.hovered { accent.alpha(0.88) } else { accent },
        );
        p.icon(
            icon_pos,
            size * 0.34,
            if playing { Icon::Pause } else { Icon::Play },
            contrast_text(accent),
        );
        r.clicked
    }

    fn mute_button(ui: &mut Ui, muted: bool, color: Color) -> bool {
        let r = ui.allocate_response(vec2(28.0, 28.0), Sense::Click);
        let mut p = ui.painter();
        if r.hovered {
            p.fill(r.rect, Corner::Radius(8.0), color.alpha(0.12));
        }
        p.icon(r.rect.center(), 16.0, Icon::Volume, if muted { color.alpha(0.5) } else { color });
        if muted {
            let c = r.rect.center();
            p.line(vec2(c.x - 8.0, c.y - 8.0), vec2(c.x + 8.0, c.y + 8.0), 2.0, color);
        }
        r.clicked
    }

    fn nav_pill(ui: &mut Ui, w: f32, label: &str, icon: Icon, active: bool, acc: Color) -> bool {
        let r = ui.allocate_response(vec2(w, 38.0), Sense::Click);
        let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
        let lt = ui.layout_text(label, &TextStyle::new(13.5).weight(if active { Weight::Semibold } else { Weight::Medium }));
        let mut p = ui.painter();
        if active {
            p.fill(r.rect, Corner::Radius(12.0), acc.alpha(0.22));
            p.fill(
                rect(r.rect.min.x + 2.0, r.rect.min.y + 9.0, 3.0, r.rect.height() - 18.0),
                Corner::Radius(1.5),
                acc,
            );
        } else if r.hovered {
            p.fill(r.rect, Corner::Radius(12.0), tc.alpha(0.07));
        }
        p.icon(vec2(r.rect.min.x + 19.0, r.rect.center().y), 16.0, icon, if active { acc } else { sc });
        p.text(
            vec2(r.rect.min.x + 38.0, r.rect.center().y - lt.size.y / 2.0),
            &lt,
            if active { tc } else { tc.alpha(0.88) },
        );
        r.clicked
    }

    fn sidebar(&mut self, ctx: &mut Context, area: Rect) {
        let (mut go_nav, mut flip_theme, mut do_restart, mut start_drag) =
            (None, false, None::<RestartPlan>, false);
        let dark = self.s.saved.theme.is_dark();
        let active_nav = self.nav;
        let logo = self.logo;
        let acc = accent_color(self.accent());
        let restart_info = match &self.update_state {
            UpdateState::RestartRequired { tag, plan, .. } => Some((tag.clone(), plan.clone())),
            _ => None,
        };

        Panel::new("sidebar", area).corner(Corner::Radius(20.0)).padding(12.0).show(ctx, |ui| {
            let w = ui.available_width();
            let header = ui.allocate_response(vec2(w, 30.0), Sense::Drag);
            start_drag = header.pressed;
            let nt = ui.layout_text("Narrator", &TextStyle::new(16.0).weight(Weight::Semibold));
            let tc = ui.surface.text_color();
            let mut p = ui.painter();
            let text_x = if let Some(l) = logo {
                let logo_rect = rect(header.rect.min.x, header.rect.min.y, 30.0, 30.0);
                p.image(logo_rect, Corner::Radius(7.0), l, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
                header.rect.min.x + 42.0
            } else {
                header.rect.min.x + 2.0
            };
            p.text(
                vec2(text_x, header.rect.center().y - nt.size.y / 2.0),
                &nt,
                tc,
            );
            ui.space(12.0);
            for (id, label, icon) in [
                (V_ALBUMS, "Albums", Icon::Grid),
                (V_ARTISTS, "Artists", Icon::User),
                (V_GENRES, "Genres", Icon::Layers),
                (V_FOLDERS, "Folders", Icon::Folder),
                (V_READ_ALONG, "Read Along", Icon::Eye),
                (V_NOW_PLAYING, "Now Playing", Icon::Play),
            ] {
                if Self::nav_pill(ui, w, label, icon, active_nav == id, acc) {
                    go_nav = Some(id);
                }
                ui.space(3.0);
            }

            // Keep a little breathing room below the footer so the Settings pill clears
            // the sidebar's rounded bottom edge on compact/high-scale displays.
            let bottom_h = if restart_info.is_some() { 138.0 } else { 96.0 };
            let flex_h = (ui.available_height() - bottom_h).max(0.0);
            ui.space(flex_h);

            if let Some((tag, plan)) = &restart_info {
                if ui.prominent_button(&format!("Restart {tag}")).clicked() {
                    do_restart = Some(plan.clone());
                }
                ui.space(4.0);
            }
            if Self::nav_pill(
                ui,
                w,
                if dark { "Light mode" } else { "Dark mode" },
                if dark { Icon::Sun } else { Icon::Moon },
                false,
                acc,
            ) {
                flip_theme = true;
            }
            ui.space(3.0);
            if Self::nav_pill(ui, w, "Settings", Icon::Gear, active_nav == V_SETTINGS, acc) {
                go_nav = Some(V_SETTINGS);
            }
        });

        if start_drag {
            if let Some(win) = &self.win {
                win.drag_window();
            }
        }

        if let Some(plan) = do_restart {
            self.apply_update_restart(ctx, &plan);
        }
        if let Some(v) = go_nav {
            if v != V_NOW_PLAYING {
                self.playback_menu_open = false;
            }
            self.nav = v;
            if v == V_READ_ALONG {
                self.s.read_along_opened();
            }
        }
        if flip_theme {
            self.s.saved.theme = if self.s.saved.theme.is_dark() {
                ThemePreset::WarmPaper
            } else {
                ThemePreset::SlateNight
            };
            self.s.saved.accent = self.s.saved.theme.default_accent();
            self.s.persist_state();
        }
    }

    fn search_header(&mut self, ctx: &mut Context, area: Rect) {
        let page_title = match self.nav {
            V_ALBUMS => "Albums",
            V_ARTISTS => "Artists",
            V_GENRES => "Genres",
            V_FOLDERS => "Folders",
            _ => "",
        };
        let has_entry = self.s.entry.is_some();
        let queue_open = self.queue_open;
        let (mut open_queue, mut edit_cur) = (false, false);
        let cur_id = self.s.entry.as_ref().map(|e| e.id.clone());

        Panel::new("search-hdr", area).corner(Corner::Radius(16.0)).padding(8.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let ht = ui.layout_text(page_title, &TextStyle::new(16.0).weight(Weight::Semibold));
                let tc = ui.surface.text_color();
                let hr = ui.allocate_response(vec2(ht.size.x + 12.0, 30.0), Sense::Hover);
                ui.painter().text(vec2(hr.rect.min.x + 6.0, hr.rect.center().y - ht.size.y / 2.0), &ht, tc);

                let right_w = if has_entry && !queue_open { 170.0 } else if has_entry { 102.0 } else { 0.0 };
                let search_w = (ui.available_width() - right_w - 16.0).clamp(150.0, 340.0);
                let spacer = (ui.available_width() - right_w - search_w - 8.0).max(0.0);
                if spacer > 0.0 {
                    ui.allocate_response(vec2(spacer, 1.0), Sense::Hover);
                }
                ui.vertical(search_w, |ui| {
                    ui.search_field(&mut self.search, "Search title, author, genre...");
                });
                if has_entry && !queue_open && ui.button("Queue").clicked() {
                    open_queue = true;
                }
                if has_entry && ui.button("Edit Tags").clicked() {
                    edit_cur = true;
                }
            });
        });

        if open_queue {
            self.queue_open = true;
        }
        if edit_cur {
            if let Some(id) = cur_id {
                self.edit_album(&id);
            }
        }
    }

    // ---- pages ----

    fn empty_library(&mut self, ui: &mut Ui) {
        ui.space(40.0);
        if let Some(l) = self.logo {
            ui.image(l, vec2(96.0, 96.0), Corner::Radius(0.0));
        }
        ui.heading("Add your music & audiobooks");
        if self.s.scanning() {
            ui.secondary("Scanning your folders...");
            ui.spinner();
        } else {
            ui.secondary("Drop a folder onto this window, or pick one.");
            if ui.add_enabled(!self.s.picking(), |ui| ui.button("Add folder...")).clicked {
                self.s.pick_folder();
            }
        }
    }

    fn split_group_view(&mut self, ctx: &mut Context, area: Rect, artists: bool) {
        if self.s.library.is_empty() {
            Panel::new("empty-lib", area).corner(Corner::Radius(20.0)).padding(16.0).show(ctx, |ui| {
                self.empty_library(ui);
            });
            return;
        }
        let q = self.search.trim().to_lowercase();
        let mut set: BTreeSet<String> = BTreeSet::new();
        for e in &self.s.library {
            if artists {
                match self.artist_mode {
                    1 => {
                        for t in &e.tracks {
                            let a = if t.artist.trim().is_empty() { e.effective_album_artist() } else { &t.artist };
                            set.insert(a.to_string());
                        }
                    }
                    2 => {
                        set.insert(e.effective_album_artist().to_string());
                        for t in &e.tracks {
                            if !t.artist.trim().is_empty() {
                                set.insert(t.artist.clone());
                            }
                        }
                    }
                    _ => {
                        set.insert(e.effective_album_artist().to_string());
                    }
                }
            } else {
                set.insert(e.effective_genre().to_string());
                for t in &e.tracks {
                    if !t.genre.trim().is_empty() {
                        set.insert(t.genre.clone());
                    }
                }
            }
        }
        let mut names: Vec<String> = set
            .into_iter()
            .filter(|n| q.is_empty() || n.to_lowercase().contains(&q))
            .collect();
        names.sort_by(|a, b| {
            let cmp = a.to_lowercase().cmp(&b.to_lowercase());
            if !artists || self.artist_asc { cmp } else { cmp.reverse() }
        });

        let sel = if artists { self.artist_sel.clone() } else { self.genre_sel.clone() };
        let mut idxs: Vec<usize> = self
            .s
            .library
            .iter()
            .enumerate()
            .filter(|(_, e)| match &sel {
                None => true,
                Some(s) if artists => match self.artist_mode {
                    1 | 2 => e.effective_album_artist() == s || e.tracks.iter().any(|t| t.artist == *s),
                    _ => e.effective_album_artist() == s,
                },
                Some(s) => e.effective_genre() == s || e.tracks.iter().any(|t| t.genre == *s),
            })
            .filter(|(_, e)| {
                q.is_empty()
                    || e.title.to_lowercase().contains(&q)
                    || e.effective_album_artist().to_lowercase().contains(&q)
                    || (!artists && e.effective_genre().to_lowercase().contains(&q))
            })
            .map(|(i, _)| i)
            .collect();
        self.sort_indices(&mut idxs);

        let left_w = 240.0_f32.min(area.width() * 0.34);
        let left_rect = rect(area.min.x, area.min.y, left_w, area.height());
        let right_rect = rect(
            area.min.x + left_w + MARGIN,
            area.min.y,
            (area.width() - left_w - MARGIN).max(160.0),
            area.height(),
        );
        let acc = accent_color(self.accent());
        let mut new_sel = sel;
        let (mut cycle_mode, mut flip_asc) = (false, false);

        Panel::new(if artists { "artists-l" } else { "genres-l" }, left_rect)
            .corner(Corner::Radius(20.0))
            .padding(14.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let c = ui.layout_text(&names.len().to_string(), &TextStyle::new(15.5).weight(Weight::Semibold));
                    let r = ui.allocate_response(vec2(c.size.x + 2.0, 28.0), Sense::Hover);
                    ui.painter().text(vec2(r.rect.min.x, r.rect.center().y - c.size.y / 2.0), &c, acc);
                    if artists {
                        if ui.button(ARTIST_MODES[self.artist_mode]).clicked() {
                            cycle_mode = true;
                        }
                        if ui.button(if self.artist_asc { "A-Z" } else { "Z-A" }).clicked() {
                            flip_asc = true;
                        }
                    } else {
                        ui.strong("Genres");
                    }
                });
                ui.space(4.0);
                let w = ui.available_width();
                let all_lbl = if artists { "All artists" } else { "All genres" };
                ScrollArea::new().insets(0.0, 0.0).show_rows(ui, 38.0, names.len() + 1, |ui, range| {
                    for ri in range {
                        if ri == 0 {
                            if monogram_row(ui, w, all_lbl, new_sel.is_none(), acc) {
                                new_sel = None;
                            }
                        } else {
                            let n = &names[ri - 1];
                            let on = new_sel.as_deref() == Some(n.as_str());
                            if monogram_row(ui, w, n, on, acc) {
                                new_sel = Some(n.clone());
                            }
                        }
                    }
                });
            });

        let mut hit = None;
        Panel::new(if artists { "artists-r" } else { "genres-r" }, right_rect)
            .corner(Corner::Radius(20.0))
            .padding(14.0)
            .show(ctx, |ui| {
                self.album_header(ui, &idxs);
                ui.space(6.0);
                if idxs.is_empty() {
                    ui.secondary("No matching albums.");
                } else {
                    hit = self.album_grid(ui, &idxs, 124.0);
                }
            });

        if artists {
            if cycle_mode {
                self.artist_mode = (self.artist_mode + 1) % ARTIST_MODES.len();
                self.artist_sel = None;
            } else {
                self.artist_sel = new_sel;
            }
            if flip_asc {
                self.artist_asc = !self.artist_asc;
            }
        } else {
            self.genre_sel = new_sel;
        }
        if let Some(h) = hit {
            self.card_hit(h);
        }
    }

    fn albums_view(&mut self, ctx: &mut Context, area: Rect) {
        let mut hit = None;
        Panel::new("albums", area).corner(Corner::Radius(20.0)).padding(16.0).show(ctx, |ui| {
            if self.s.library.is_empty() {
                return self.empty_library(ui);
            }
            let q = self.search.trim().to_lowercase();
            if q.is_empty() {
                let recent: Vec<usize> = self
                    .s
                    .saved
                    .recent
                    .iter()
                    .filter_map(|id| self.s.library.iter().position(|e| &e.id == id))
                    .take(5)
                    .collect();
                if !recent.is_empty() {
                    ui.subheading("Continue listening");
                    ui.horizontal(|ui| {
                        for &i in &recent {
                            if let Some(act) = self.entry_card(ui, i, 100.0) {
                                hit = Some((self.s.library[i].id.clone(), act));
                            }
                        }
                    });
                    ui.space(6.0);
                }
            }
            let mut idxs: Vec<usize> = self
                .s
                .library
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    q.is_empty()
                        || e.title.to_lowercase().contains(&q)
                        || e.effective_album_artist().to_lowercase().contains(&q)
                })
                .map(|(i, _)| i)
                .collect();
            self.sort_indices(&mut idxs);
            self.album_header(ui, &idxs);
            ui.space(6.0);
            if idxs.is_empty() {
                ui.secondary("No matches.");
            } else if let Some(h) = self.album_grid(ui, &idxs, 136.0) {
                hit = Some(h);
            }
        });
        if let Some(h) = hit {
            self.card_hit(h);
        }
    }

    fn folder_listing(&mut self, dir: &Path) -> &(PathBuf, Vec<PathBuf>, Vec<PathBuf>) {
        if self.folder_cache.as_ref().is_none_or(|c| c.0 != dir) {
            let (mut dirs, mut files) = (vec![], vec![]);
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        dirs.push(p);
                    } else if p
                        .extension()
                        .and_then(|x| x.to_str())
                        .is_some_and(|x| EXTS.contains(&x.to_lowercase().as_str()))
                    {
                        files.push(p);
                    }
                }
            }
            self.folder_cache = Some((dir.to_path_buf(), dirs, files));
        }
        self.folder_cache.as_ref().unwrap()
    }

    fn folders_view(&mut self, ctx: &mut Context, area: Rect) {
        if self.s.saved.roots.is_empty() {
            Panel::new("folders-empty", area).corner(Corner::Radius(20.0)).padding(16.0).show(ctx, |ui| {
                ui.heading("Folders");
                ui.secondary("No library folders added.");
                if ui.add_enabled(!self.s.picking(), |ui| ui.button("Add folder...")).clicked {
                    self.s.pick_folder();
                }
            });
            return;
        }
        if self.folder_root >= self.s.saved.roots.len() {
            self.folder_root = 0;
            self.folder_dir = None;
        }
        let root = self.s.saved.roots[self.folder_root].clone();
        let cur = match &self.folder_dir {
            Some(d) if d.starts_with(&root) && d.is_dir() => d.clone(),
            _ => root.clone(),
        };
        let q = self.folder_filter.to_lowercase();
        let name_of = |p: &Path| p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let (_, dirs, files) = self.folder_listing(&cur).clone();
        let mut dirs: Vec<PathBuf> = dirs.into_iter().filter(|p| q.is_empty() || name_of(p).to_lowercase().contains(&q)).collect();
        let mut files: Vec<PathBuf> = files.into_iter().filter(|p| q.is_empty() || name_of(p).to_lowercase().contains(&q)).collect();
        dirs.sort_by_key(|p| name_of(p).to_lowercase());
        let asc = self.folder_asc;
        files.sort_by(|a, b| {
            let (ka, kb) = (name_of(a).to_lowercase(), name_of(b).to_lowercase());
            if asc { ka.cmp(&kb) } else { kb.cmp(&ka) }
        });

        enum FolderRow {
            Header(String),
            Dir(PathBuf),
            File(PathBuf),
        }

        let left_w = 264.0_f32.min(area.width() * 0.34);
        let left_rect = rect(area.min.x, area.min.y, left_w, area.height());
        let right_rect = rect(
            area.min.x + left_w + MARGIN,
            area.min.y,
            (area.width() - left_w - MARGIN).max(180.0),
            area.height(),
        );
        let (mut go_dir, mut go_root, mut play, mut flip, mut reveal) = (None, None, None, false, false);
        let acc = accent_color(self.accent());
        let on_acc = contrast_text(acc);
        let playing = self.s.engine.path.clone();

        // Build clickable breadcrumb segments relative to the active root.
        let mut crumbs: Vec<(String, PathBuf)> = vec![(name_of(&root), root.clone())];
        if let Ok(rel) = cur.strip_prefix(&root) {
            let mut acc_path = root.clone();
            for comp in rel.components() {
                acc_path.push(comp.as_os_str());
                crumbs.push((comp.as_os_str().to_string_lossy().to_string(), acc_path.clone()));
            }
        }

        Panel::new("folders-l", left_rect).corner(Corner::Radius(20.0)).padding(14.0).show(ctx, |ui| {
            let w = ui.available_width();
            ui.horizontal(|ui| {
                ui.strong("Folders");
                let count_label = if self.s.saved.roots.len() == 1 {
                    "1 root".to_string()
                } else {
                    format!("{} roots", self.s.saved.roots.len())
                };
                ui.caption(&count_label);
            });
            ui.space(6.0);

            for (i, r_path) in self.s.saved.roots.iter().enumerate() {
                let is_active = i == self.folder_root;
                let resp = ui.allocate_response(vec2(w, 34.0), Sense::Click);
                let label = name_of(r_path);
                let t = ellipsize(ui, &label, &TextStyle::new(13.0).weight(Weight::Medium), (w - 42.0).max(24.0));
                let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
                let mut pt = ui.painter();
                if is_active {
                    pt.fill(resp.rect, Corner::Radius(10.0), acc);
                } else if resp.hovered {
                    pt.fill(resp.rect, Corner::Radius(10.0), tc.alpha(0.08));
                } else {
                    pt.fill(resp.rect, Corner::Radius(10.0), tc.alpha(0.035));
                }
                pt.icon(
                    vec2(resp.rect.min.x + 17.0, resp.rect.center().y),
                    15.0,
                    Icon::Folder,
                    if is_active { on_acc } else { sc },
                );
                pt.text(
                    vec2(resp.rect.min.x + 34.0, resp.rect.center().y - t.size.y / 2.0),
                    &t,
                    if is_active { on_acc } else { tc },
                );
                if resp.clicked {
                    go_root = Some(i);
                }
            }

            ui.space(10.0);
            ui.search_field(&mut self.folder_filter, "Filter folders & files");
            ui.space(8.0);

            ui.caption(if dirs.is_empty() { "No subfolders" } else { "Subfolders" });
            ui.space(2.0);
            let list_w = ui.available_width();
            ScrollArea::new().insets(0.0, 0.0).show_rows(ui, 34.0, dirs.len(), |ui, range| {
                for p in &dirs[range] {
                    let r = ui.allocate_response(vec2(list_w, 34.0), Sense::Click);
                    let t = ellipsize(ui, &name_of(p), &TextStyle::new(13.0), (list_w - 54.0).max(24.0));
                    let chev = ui.layout_text("›", &TextStyle::new(15.0));
                    let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
                    let mut pt = ui.painter();
                    if r.hovered {
                        pt.fill(r.rect, Corner::Radius(10.0), tc.alpha(0.07));
                    }
                    pt.icon(vec2(r.rect.min.x + 15.0, r.rect.center().y), 15.0, Icon::Folder, sc);
                    pt.text(vec2(r.rect.min.x + 32.0, r.rect.center().y - t.size.y / 2.0), &t, tc);
                    pt.text(vec2(r.rect.max.x - chev.size.x - 10.0, r.rect.center().y - chev.size.y / 2.0), &chev, sc.alpha(0.7));
                    if r.clicked {
                        go_dir = Some(p.clone());
                    }
                }
            });
        });

        let mut rows: Vec<FolderRow> = Vec::with_capacity(dirs.len() + files.len() + 2);
        if !dirs.is_empty() {
            rows.push(FolderRow::Header(format!("{} folder{}", dirs.len(), if dirs.len() == 1 { "" } else { "s" })));
            for p in &dirs {
                rows.push(FolderRow::Dir(p.clone()));
            }
        }
        if !files.is_empty() {
            rows.push(FolderRow::Header(format!("{} file{}", files.len(), if files.len() == 1 { "" } else { "s" })));
            for p in &files {
                rows.push(FolderRow::File(p.clone()));
            }
        }

        Panel::new("folders-r", right_rect).corner(Corner::Radius(20.0)).padding(14.0).show(ctx, |ui| {
            let full_w = ui.available_width();
            let controls_w = 136.0;
            let up_w = if cur != root { 54.0 } else { 0.0 };
            let crumb_max_w = (full_w - controls_w - up_w - 8.0).max(80.0);

            ui.horizontal(|ui| {
                let mut used_w = 0.0_f32;
                if cur != root {
                    if ui.button("Up").clicked() {
                        go_dir = cur.parent().map(Path::to_path_buf);
                    }
                    used_w += up_w;
                }

                // Interactive breadcrumb trail constrained to available header width.
                let mut crumb_used = 0.0_f32;
                let n = crumbs.len();
                let show_start = if n > 3 { n - 3 } else { 0 };
                let per_crumb_max = (crumb_max_w / (n - show_start).max(1) as f32).max(64.0);
                if show_start > 0 {
                    let dots = ui.allocate_response(vec2(22.0, 28.0), Sense::Click);
                    let dt = ui.layout_text("…", &TextStyle::new(13.0));
                    let sc = ui.surface.secondary_color();
                    ui.painter().text(
                        vec2(dots.rect.center().x - dt.size.x / 2.0, dots.rect.center().y - dt.size.y / 2.0),
                        &dt,
                        sc,
                    );
                    if dots.clicked {
                        go_dir = Some(crumbs[show_start - 1].1.clone());
                    }
                    crumb_used += 22.0;
                }
                for (idx, (label, path)) in crumbs.iter().enumerate().skip(show_start) {
                    if crumb_used >= crumb_max_w - 20.0 && idx != n - 1 {
                        continue;
                    }
                    if idx > show_start || show_start > 0 {
                        let sep = ui.layout_text("›", &TextStyle::new(13.0));
                        let sr = ui.allocate_response(vec2(sep.size.x + 8.0, 28.0), Sense::Hover);
                        let sc = ui.surface.secondary_color().alpha(0.65);
                        ui.painter().text(
                            vec2(sr.rect.center().x - sep.size.x / 2.0, sr.rect.center().y - sep.size.y / 2.0),
                            &sep,
                            sc,
                        );
                        crumb_used += sr.rect.width();
                    }
                    let is_last = idx == n - 1;
                    let remain = (crumb_max_w - crumb_used).max(48.0).min(if is_last { crumb_max_w - crumb_used + 4.0 } else { per_crumb_max });
                    let style = if is_last { TextStyle::new(13.5).weight(Weight::Semibold) } else { TextStyle::new(13.0) };
                    let shaped = ellipsize(ui, label, &style, remain.max(36.0));
                    let rw = (shaped.size.x + 12.0).min(remain.max(40.0));
                    let cr = ui.allocate_response(vec2(rw, 28.0), Sense::Click);
                    let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
                    let mut pt = ui.painter();
                    if !is_last && cr.hovered {
                        pt.fill(cr.rect, Corner::Radius(8.0), tc.alpha(0.08));
                    }
                    pt.text(
                        vec2(cr.rect.min.x + 6.0, cr.rect.center().y - shaped.size.y / 2.0),
                        &shaped,
                        if is_last { tc } else { sc },
                    );
                    if !is_last && cr.clicked {
                        go_dir = Some(path.clone());
                    }
                    crumb_used += rw;
                }
                used_w += crumb_used;

                let spacer = (full_w - used_w - controls_w).max(4.0);
                ui.allocate_response(vec2(spacer, 1.0), Sense::Hover);
                if ui.button(if asc { "A–Z" } else { "Z–A" }).clicked() {
                    flip = true;
                }
                if ui.button("Open").clicked() {
                    reveal = true;
                }
            });

            ui.space(6.0);
            if rows.is_empty() {
                ui.space(18.0);
                ui.secondary(if q.is_empty() {
                    "This folder has no subfolders or audio files."
                } else {
                    "No folders or audio files match your filter."
                });
            } else {
                let w = ui.available_width();
                ScrollArea::new().insets(0.0, 0.0).show_rows(ui, 40.0, rows.len(), |ui, range| {
                    for row in &rows[range] {
                        let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
                        match row {
                            FolderRow::Header(label) => {
                                let r = ui.allocate_response(vec2(w, 40.0), Sense::Hover);
                                let ht = ui.layout_text(label, &TextStyle::new(11.5).weight(Weight::Semibold));
                                ui.painter().text(
                                    vec2(r.rect.min.x + 8.0, r.rect.max.y - ht.size.y - 6.0),
                                    &ht,
                                    sc,
                                );
                            }
                            FolderRow::Dir(p) => {
                                let r = ui.allocate_response(vec2(w, 40.0), Sense::Click);
                                let t = ellipsize(ui, &name_of(p), &TextStyle::new(13.5).weight(Weight::Medium), (w - 66.0).max(24.0));
                                let chev = ui.layout_text("›", &TextStyle::new(16.0));
                                let mut pt = ui.painter();
                                if r.hovered {
                                    pt.fill(r.rect, Corner::Radius(10.0), tc.alpha(0.07));
                                }
                                pt.icon(vec2(r.rect.min.x + 20.0, r.rect.center().y), 17.0, Icon::Folder, acc.alpha(0.85));
                                pt.text(vec2(r.rect.min.x + 40.0, r.rect.center().y - t.size.y / 2.0), &t, tc);
                                pt.text(vec2(r.rect.max.x - chev.size.x - 12.0, r.rect.center().y - chev.size.y / 2.0), &chev, sc.alpha(0.75));
                                if r.clicked {
                                    go_dir = Some(p.clone());
                                }
                            }
                            FolderRow::File(p) => {
                                let r = ui.allocate_response(vec2(w, 40.0), Sense::Click);
                                let is_cur = playing.as_deref() == Some(p.as_path());
                                let ext = p
                                    .extension()
                                    .and_then(|e| e.to_str())
                                    .map(|e| e.to_ascii_uppercase())
                                    .unwrap_or_default();
                                let badge_w = if ext.is_empty() { 0.0 } else { 44.0 };
                                let t = ellipsize(ui, &name_of(p), &TextStyle::new(13.5), (w - 48.0 - badge_w).max(24.0));
                                let bt = (!ext.is_empty()).then(|| ui.layout_text(&ext, &TextStyle::new(10.0).weight(Weight::Semibold)));
                                let mut pt = ui.painter();
                                if is_cur {
                                    pt.fill(r.rect, Corner::Radius(10.0), acc.alpha(0.18));
                                    pt.fill(rect(r.rect.min.x + 2.0, r.rect.min.y + 8.0, 3.0, r.rect.height() - 16.0), Corner::Radius(1.5), acc);
                                } else if r.hovered {
                                    pt.fill(r.rect, Corner::Radius(10.0), tc.alpha(0.065));
                                }
                                pt.icon(
                                    vec2(r.rect.min.x + 20.0, r.rect.center().y),
                                    15.0,
                                    if is_cur { Icon::Play } else { Icon::Music },
                                    if is_cur { acc } else { sc },
                                );
                                pt.text(
                                    vec2(r.rect.min.x + 40.0, r.rect.center().y - t.size.y / 2.0),
                                    &t,
                                    if is_cur { acc } else { tc },
                                );
                                if let Some(bt) = bt {
                                    let br = rect(r.rect.max.x - 42.0, r.rect.center().y - 10.0, 34.0, 20.0);
                                    let is_book = ext == "M4B" || ext == "M4A";
                                    pt.fill(
                                        br,
                                        Corner::Radius(6.0),
                                        if is_cur {
                                            acc.alpha(0.28)
                                        } else if is_book {
                                            acc.alpha(0.13)
                                        } else {
                                            tc.alpha(0.07)
                                        },
                                    );
                                    pt.text(
                                        vec2(br.center().x - bt.size.x / 2.0, br.center().y - bt.size.y / 2.0),
                                        &bt,
                                        if is_cur || is_book { acc } else { sc },
                                    );
                                }
                                if r.clicked {
                                    play = Some(p.clone());
                                }
                            }
                        }
                    }
                });
            }
        });

        if let Some(i) = go_root {
            self.folder_root = i;
            self.folder_dir = None;
            self.folder_filter.clear();
        }
        if let Some(d) = go_dir {
            self.folder_dir = Some(d);
            self.folder_filter.clear();
        }
        if flip { self.folder_asc = !self.folder_asc; }
        if reveal {
            if let Err(e) = open_in_file_manager(&cur) {
                self.s.toast(format!("Could not open folder: {e}"));
            }
        }
        if let Some(p) = play {
            if self.s.open_path(&p) {
                self.queue_open = true;
            } else {
                self.s.toast(format!("Can't play {}", p.display()));
            }
        }
    }

    fn queue_panel(&mut self, ctx: &mut Context, area: Rect) {
        let Some(e) = self.s.entry.clone() else { return };
        let acc = accent_color(self.accent());
        let cur = self.s.book.index;
        let speed = self.s.effective_speed();
        let prog = progress(&e, &self.s.book, self.s.pos());
        let time_left = remaining_secs(&e, &self.s.book, self.s.pos(), speed);
        let (mut collapse, mut edit_album, mut add_bm) = (false, false, false);
        let (mut goto, mut edit_tr, mut seek_bm, mut del_bm, mut sleep_pick) = (None, None, None, None, None);

        Panel::new("queue", area).corner(Corner::Radius(20.0)).padding(14.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let n = e.tracks.len();
                let c = ui.layout_text(&n.to_string(), &TextStyle::new(15.5).weight(Weight::Semibold));
                let r = ui.allocate_response(vec2(c.size.x + 2.0, 26.0), Sense::Hover);
                ui.painter().text(vec2(r.rect.min.x, r.rect.center().y - c.size.y / 2.0), &c, acc);
                ui.strong(if n == 1 { "Song" } else { "Songs" });
                if ui.button("Edit").clicked() {
                    edit_album = true;
                }
                if ui.button(">").clicked() {
                    collapse = true;
                }
            });
            ui.subheading(&e.title);
            ui.secondary(e.effective_album_artist());
            ui.progress(prog);
            ui.caption(&format!("{} left ({:.0}%)", fmt(time_left), prog * 100.0));
            let mut sl = match self.s.sleep_minutes {
                Some(15) => 1,
                Some(30) => 2,
                Some(60) => 3,
                _ => 0,
            };
            if ui.segmented(&mut sl, &["Off", "15m", "30m", "60m"]).changed {
                sleep_pick = Some([None, Some(15), Some(30), Some(60)][sl]);
            }
            ui.space(4.0);
            let w = ui.available_width();
            let bookmark_count = self.s.book.bookmarks.len();
            let bm_row_h = 44.0;
            let bm_visible_rows = bookmark_count.min(4);
            // Reserve a bounded footer so the playlist can scroll above it without
            // colliding with bookmarks at compact window heights.
            let gap = ui.spacing;
            let rows_h = if bookmark_count == 0 {
                18.0 // "No bookmarks yet." caption
            } else {
                bm_visible_rows as f32 * bm_row_h + (bm_visible_rows - 1) as f32 * gap
            };
            // 4 widget gaps + spacers (8 + 8 + 5) + divider (1) + header row (36) + rows
            let bm_footer_h = 4.0 * gap + 21.0 + 1.0 + 36.0 + rows_h;
            let content_h = ui.available_height();
            let list_h = (content_h - bm_footer_h).max(0.0);
            ui.vertical(w, |ui| {
                ScrollArea::new().height(list_h).show_rows(ui, 36.0, e.tracks.len(), |ui, range| {
                    for i in range {
                        let t = &e.tracks[i];
                        let r = ui.allocate_response(vec2(w, 36.0), Sense::Click);
                        let name = ellipsize(ui, &format!("{}. {}", i + 1, t.title), &TextStyle::new(13.5), w - 76.0);
                        let d = ui.layout_text(&fmt(t.dur), &TextStyle::new(12.0));
                        let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
                        let mut p = ui.painter();
                        if i == cur {
                            p.fill(r.rect, Corner::Radius(8.0), acc.alpha(0.22));
                        } else if r.hovered {
                            p.fill(r.rect, Corner::Radius(8.0), tc.alpha(0.07));
                        }
                        p.text(
                            vec2(r.rect.min.x + 10.0, r.rect.center().y - name.size.y / 2.0),
                            &name,
                            if i == cur { acc } else { tc },
                        );
                        p.text(
                            vec2(r.rect.max.x - 10.0 - d.size.x, r.rect.center().y - d.size.y / 2.0),
                            &d,
                            sc,
                        );
                        if r.secondary_clicked { edit_tr = Some(i); }
                        if r.clicked { goto = Some(i); }
                    }
                });
                ui.space(8.0);
                let divider = ui.allocate_response(vec2(w, 1.0), Sense::Hover);
                let divider_color = ui.surface.secondary_color().alpha(0.24);
                ui.painter().line(
                    divider.rect.center() - vec2(w * 0.5, 0.0),
                    divider.rect.center() + vec2(w * 0.5, 0.0),
                    1.0,
                    divider_color,
                );
                ui.space(8.0);
                ui.horizontal(|ui| {
                    ui.strong(&format!("Bookmarks ({bookmark_count})"));
                    if ui.button("Add").clicked() {
                        add_bm = true;
                    }
                });
                ui.space(5.0);
                if self.s.book.bookmarks.is_empty() {
                    ui.caption("No bookmarks yet.");
                } else {
                    ScrollArea::new().id("bookmarks_scroll").height(rows_h).show_rows(
                        ui,
                        bm_row_h,
                        bookmark_count,
                        |ui, range| {
                            for i in range {
                                let b = &self.s.book.bookmarks[i];
                                let row = ui.allocate_response(vec2(w, bm_row_h), Sense::Hover);
                                let play_rect = rect(row.rect.max.x - 68.0, row.rect.center().y - 14.0, 28.0, 28.0);
                                let trash_rect = rect(row.rect.max.x - 32.0, row.rect.center().y - 14.0, 28.0, 28.0);
                                let go = ui.interact(ui.make_id(("bookmark_go", i)), play_rect, Sense::Click);
                                let trash = ui.interact(ui.make_id(("bookmark_delete", i)), trash_rect, Sense::Click);

                                let (note, time) = b
                                    .note
                                    .rsplit_once(" (")
                                    .and_then(|(note, time)| time.strip_suffix(')').map(|time| (note, Some(time))))
                                    .unwrap_or((&b.note, None));
                                let text_w = (w - 124.0).max(48.0);
                                let title = ellipsize(
                                    ui,
                                    note,
                                    &TextStyle::new(12.5).weight(Weight::Medium),
                                    text_w,
                                );
                                let time = time.map(|time| {
                                    ui.layout_text(&format!("({time})"), &TextStyle::new(10.5))
                                });
                                let title_color = ui.surface.text_color();
                                let row_fill = ui.surface.fill_color();
                                let sc = ui.surface.secondary_color();
                                ui.ctx.access_label(go.id, &format!("Go to bookmark {}", b.note));
                                ui.ctx.access_label(trash.id, &format!("Delete bookmark {}", b.note));

                                let mut p = ui.painter();
                                p.fill(
                                    row.rect,
                                    Corner::Radius(10.0),
                                    if row.hovered { acc.alpha(0.16) } else { acc.alpha(0.09) },
                                );
                                let mark_x = row.rect.min.x + 17.0;
                                let mark_y = row.rect.center().y;
                                let mark = acc;
                                p.line(vec2(mark_x - 6.0, mark_y - 8.0), vec2(mark_x + 6.0, mark_y - 8.0), 1.7, mark);
                                p.line(vec2(mark_x - 6.0, mark_y - 8.0), vec2(mark_x - 6.0, mark_y + 8.0), 1.7, mark);
                                p.line(vec2(mark_x + 6.0, mark_y - 8.0), vec2(mark_x + 6.0, mark_y + 8.0), 1.7, mark);
                                p.line(vec2(mark_x - 6.0, mark_y + 8.0), vec2(mark_x, mark_y + 4.0), 1.7, mark);
                                p.line(vec2(mark_x, mark_y + 4.0), vec2(mark_x + 6.0, mark_y + 8.0), 1.7, mark);
                                let text_x = row.rect.min.x + 34.0;
                                p.text(vec2(text_x, row.rect.center().y - 10.0), &title, title_color);
                                if let Some(time) = time {
                                    p.text(vec2(text_x, row.rect.center().y + 4.0), &time, sc);
                                }
                                p.fill(play_rect, Corner::Radius(14.0), acc);
                                p.icon(play_rect.center(), 13.0, Icon::Play, contrast_text(acc));
                                p.fill(trash_rect, Corner::Radius(14.0), row_fill);
                                p.icon(trash_rect.center(), 14.0, Icon::Trash, sc);
                                if go.clicked { seek_bm = Some(i); }
                                if trash.clicked { del_bm = Some(i); }
                            }
                        },
                    );
                }
            });
        });

        if collapse { self.queue_open = false; }
        if edit_album { self.edit_album(&e.id); }
        if let Some(i) = edit_tr { self.edit_track(&e.id, i); }
        if let Some(i) = goto { self.s.goto_track(i); }
        if add_bm { self.s.add_bookmark(); }
        if let Some(i) = seek_bm { self.s.go_bookmark(i); }
        if let Some(i) = del_bm { self.s.del_bookmark(i); }
        if let Some(m) = sleep_pick { self.s.set_sleep(m); }
    }

    fn now_playing_view(&mut self, ctx: &mut Context, area: Rect) {
        let acc = accent_color(self.accent());
        let right_w = if area.width() >= 760.0 { 308.0 } else { 244.0 };
        let stage_w = (area.width() - right_w - MARGIN).max(260.0);
        let stage_rect = rect(area.min.x, area.min.y, stage_w, area.height());
        let side_rect = rect(stage_rect.max.x + MARGIN, area.min.y, right_w, area.height());

        let loaded = self.s.entry.is_some();
        let playing = self.s.is_playing();
        let (pos, total) = (self.s.pos(), self.s.total.unwrap_or(0.0));
        let speed = self.s.effective_speed();
        let seek_step = self.s.saved.seek_secs;
        let viz_on = self.s.saved.viz_enabled;
        let muted = self.s.is_muted();
        let cur_id = self.s.entry.as_ref().map(|e| e.id.clone());
        let (title, sub, cover, prog, time_left) = match &self.s.entry {
            Some(e) => (
                e.title.clone(),
                format!("{} · {}", e.effective_album_artist(), e.effective_genre()),
                self.covers.get(&e.id).copied().flatten(),
                progress(e, &self.s.book, pos),
                remaining_secs(e, &self.s.book, pos, speed),
            ),
            None => (
                "Nothing playing".into(),
                "Pick an album or audio file to begin".into(),
                None,
                0.0,
                0.0,
            ),
        };
        let (mut toggle, mut prev, mut next, mut skip) = (false, false, false, 0.0f32);
        let (mut seek_to, mut scrub) = (None, self.scrub);
        let (mut toggle_viz, mut step_viz, mut toggle_eq, mut edit_album, mut go_mini) =
            (false, 0i32, false, false, false);
        let (mut toggle_mute, mut vol_change, mut vol_rel) = (false, None::<f32>, false);
        let (mut toggle_pb_menu, mut speed_pick, mut seek_step_pick, mut sleep_pick) =
            (false, None::<f32>, None::<u32>, None::<Option<u64>>);
        let (mut goto, mut edit_tr, mut add_bm, mut seek_bm, mut del_bm) =
            (None, None, false, None, None);

        Panel::new("np-stage", stage_rect).corner(Corner::Radius(20.0)).padding(16.0).show(ctx, |ui| {
            let inner_w = ui.available_width();
            // Header row: book title on left, 3D Viz toggle + Edit Tags on right
            let right_ctrl_w = if loaded { 196.0 } else { 104.0 };
            let title_w = (inner_w - right_ctrl_w - 8.0).max(90.0);
            ui.horizontal(|ui| {
                let t1 = ellipsize(ui, &title, &TextStyle::new(17.5).weight(Weight::Semibold), title_w);
                let t2 = ellipsize(ui, &sub, &TextStyle::new(12.5), title_w);
                let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
                let tr = ui.allocate_response(vec2(title_w, 40.0), Sense::Hover);
                let mut p = ui.painter();
                p.text(vec2(tr.rect.min.x, tr.rect.min.y + 1.0), &t1, tc);
                p.text(vec2(tr.rect.min.x, tr.rect.min.y + 23.0), &t2, sc);
                let spacer = (ui.available_width() - right_ctrl_w).max(0.0);
                if spacer > 0.0 {
                    ui.allocate_response(vec2(spacer, 1.0), Sense::Hover);
                }
                let viz_btn = if viz_on {
                    Button::new("3D Viz ON").prominent()
                } else {
                    Button::new("3D Viz")
                };
                if ui.add(viz_btn).clicked() {
                    toggle_viz = true;
                }
                if loaded && ui.button("Edit Tags").clicked() {
                    edit_album = true;
                }
            });

            if viz_on {
                let cur = self.mesh.current();
                let st = if playing { "Live · click stage to cycle" } else { "Paused · press Play to animate" };
                ui.horizontal(|ui| {
                    if ui.button("<").clicked() { step_viz = -1; }
                    let vnum = format!("{}/16", cur.id);
                    ui.caption(&vnum);
                    if ui.button(">").clicked() { step_viz = 1; }
                    ui.space(6.0);
                    ui.caption(&format!("{} — {}", cur.name, st));
                });
            }
            ui.space(6.0);

            // Hero stage: 3D Viz when enabled, album art ONLY when disabled
            // The visualizer status row uses extra height. Let its stage contract modestly
            // at compact window sizes so the complete transport and utility deck stays visible.
            // Everything from here down: 5 widget gaps + spacers (12 + 10 + 10) + seek slider (32)
            // + time row (18) + play button (56) + utility row (36)
            let deck_h = 5.0 * ui.spacing + 32.0 + 32.0 + 18.0 + 56.0 + 36.0;
            let min_hero_h = if viz_on { 128.0 } else { 160.0 };
            let hero_h = (ui.available_height() - deck_h).max(min_hero_h);
            let hr = ui.allocate_response(vec2(inner_w, hero_h), Sense::Click);
            if viz_on {
                self.mesh.draw(ui, hr.rect, playing);
                if hr.clicked { step_viz = 1; }
                else if hr.secondary_clicked { step_viz = -1; }
            } else {
                let side = (hero_h - 16.0).min(inner_w - 16.0).clamp(120.0, 400.0);
                let art = rect(hr.rect.center().x - side / 2.0, hr.rect.center().y - side / 2.0, side, side);
                let (sc, fill) = (ui.surface.secondary_color(), ui.surface.fill_color());
                let mut p = ui.painter();
                p.fill(art.expand2(vec2(8.0, 8.0)), Corner::Radius(24.0), Color::BLACK.alpha(0.22));
                match cover {
                    Some(img) => p.image(art, Corner::Radius(18.0), img, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE),
                    None => {
                        p.fill(art, Corner::Radius(18.0), fill);
                        p.icon(art.center(), (side * 0.28).min(64.0), Icon::Music, sc);
                    }
                }
            }

            ui.space(12.0);

            // Integrated playback & timeline deck
            ui.add_enabled(loaded, |ui| {
                let mut v = slider_display_pos(pos, total, inner_w, scrub);
                let sr = ui.add(Slider::new(&mut v, 0.0..=total.max(1.0)).width(inner_w));
                ui.ctx.access_label(sr.id, "Position");
                if sr.changed { scrub = Some(v); }
                if scrub.is_some() && !sr.held { seek_to = scrub.take(); }

                // Time display row: elapsed | % & remaining | total
                ui.horizontal(|ui| {
                    let el = ui.layout_text(&fmt(scrub.unwrap_or(pos)), &TextStyle::new(12.0));
                    let tot = ui.layout_text(&fmt(total), &TextStyle::new(12.0));
                    let mid_txt = if loaded {
                        format!("{:.0}% · {} left at {speed}x", prog * 100.0, fmt(time_left))
                    } else {
                        String::new()
                    };
                    let mid = ui.layout_text(&mid_txt, &TextStyle::new(12.0));
                    let sc = ui.surface.secondary_color();
                    let row = ui.allocate_response(vec2(inner_w, 18.0), Sense::Hover);
                    let mut p = ui.painter();
                    p.text(vec2(row.rect.min.x, row.rect.min.y), &el, sc);
                    p.text(vec2(row.rect.center().x - mid.size.x / 2.0, row.rect.min.y), &mid, sc);
                    p.text(vec2(row.rect.max.x - tot.size.x, row.rect.min.y), &tot, sc);
                });

                ui.space(10.0);

                // Row 1: Centered primary transport with concentric Play/Pause button
                ui.horizontal_centered(|ui| {
                    if ui.icon_button(Icon::Backward).clicked() { prev = true; }
                    ui.space(4.0);
                    if ui.button(&format!("-{seek_step}")).clicked() { skip = -(seek_step as f32); }
                    ui.space(6.0);
                    if Self::play_pause_button(ui, playing, 56.0, acc) { toggle = true; }
                    ui.space(6.0);
                    if ui.button(&format!("+{seek_step}")).clicked() { skip = seek_step as f32; }
                    ui.space(4.0);
                    if ui.icon_button(Icon::Forward).clicked() { next = true; }
                });

                ui.space(10.0);

                // Row 2: Balanced utility dock (Mute/Volume | divider | EQ / Playback / Mini)
                ui.horizontal_centered(|ui| {
                    let tc = ui.surface.text_color();
                    if Self::mute_button(ui, muted, tc) {
                        toggle_mute = true;
                    }
                    let mut vol = self.s.saved.volume;
                    let vr = ui.add(Slider::new(&mut vol, 0.0..=1.0).width(108.0));
                    ui.ctx.access_label(vr.id, "Volume");
                    if vr.changed { vol_change = Some(vol); }
                    if vr.released { vol_rel = true; }
                    ui.caption(&format!("{:.0}%", vol * 100.0));

                    let div = ui.allocate_response(vec2(18.0, 22.0), Sense::Hover);
                    let div_col = tc.alpha(0.18);
                    ui.painter().line(
                        vec2(div.rect.center().x, div.rect.min.y + 3.0),
                        vec2(div.rect.center().x, div.rect.max.y - 3.0),
                        1.0,
                        div_col,
                    );

                    let eq_btn = if self.s.saved.eq.enabled { Button::new("EQ").prominent() } else { Button::new("EQ") };
                    if ui.add(eq_btn).clicked() { toggle_eq = true; }
                    let pb_label = if let Some(m) = self.s.sleep_minutes {
                        format!("{speed}x · {m}m")
                    } else {
                        format!("{speed}x ▾")
                    };
                    let pb_btn = if self.playback_menu_open { Button::new(&pb_label).prominent() } else { Button::new(&pb_label) };
                    if ui.add(pb_btn).clicked() {
                        toggle_pb_menu = true;
                    }
                    if ui.icon_button(Icon::Window).clicked() { go_mini = true; }
                });
            });
        });

        // Right Playlist & Bookmarks panel
        Panel::new("np-side", side_rect).corner(Corner::Radius(20.0)).padding(14.0).show(ctx, |ui| {
            let sw = ui.available_width();
            if let Some(e) = self.s.entry.clone() {
                let mut tab = self.np_right_tab;
                let pl_lbl = format!("Playlist ({})", e.tracks.len());
                let bm_lbl = format!("Bookmarks ({})", self.s.book.bookmarks.len());
                if ui.segmented(&mut tab, &[pl_lbl.as_str(), bm_lbl.as_str()]).changed {
                    self.np_right_tab = tab;
                }
                ui.space(6.0);
                let cur_idx = self.s.book.index;
                if self.np_right_tab == 0 {
                    let list_h = ui.available_height().max(96.0);
                    ScrollArea::new().height(list_h).show_rows(ui, 36.0, e.tracks.len(), |ui, range| {
                        for i in range {
                            let t = &e.tracks[i];
                            let r = ui.allocate_response(vec2(sw, 36.0), Sense::Click);
                            let name = ellipsize(ui, &format!("{}. {}", i + 1, t.title), &TextStyle::new(13.0), (sw - 72.0).max(40.0));
                            let d = ui.layout_text(&fmt(t.dur), &TextStyle::new(11.5));
                            let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
                            let mut p = ui.painter();
                            if i == cur_idx {
                                p.fill(r.rect, Corner::Radius(8.0), acc.alpha(0.22));
                            } else if r.hovered {
                                p.fill(r.rect, Corner::Radius(8.0), tc.alpha(0.07));
                            }
                            p.text(vec2(r.rect.min.x + 10.0, r.rect.center().y - name.size.y / 2.0), &name, if i == cur_idx { acc } else { tc });
                            p.text(vec2(r.rect.max.x - 10.0 - d.size.x, r.rect.center().y - d.size.y / 2.0), &d, sc);
                            if r.secondary_clicked { edit_tr = Some(i); }
                            if r.clicked { goto = Some(i); }
                        }
                    });
                } else {
                    if ui.button("Add bookmark").clicked() {
                        add_bm = true;
                    }
                    ui.space(4.0);
                    if self.s.book.bookmarks.is_empty() {
                        ui.caption("No bookmarks yet.");
                    } else {
                        let list_h = ui.available_height().max(80.0);
                        ScrollArea::new().id("np_bm_scroll").height(list_h).show(ui, |ui| {
                            for (i, b) in self.s.book.bookmarks.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    if ui.button("Go").clicked() { seek_bm = Some(i); }
                                    let note_w = (ui.available_width() - 36.0).max(40.0);
                                    let l = ellipsize(ui, &b.note, &TextStyle::new(12.5), note_w);
                                    let r = ui.allocate_response(vec2(note_w, 28.0), Sense::Hover);
                                    let sc = ui.surface.secondary_color();
                                    ui.painter().text(vec2(r.rect.min.x, r.rect.center().y - l.size.y / 2.0), &l, sc);
                                    if ui.icon_button(Icon::Trash).clicked() { del_bm = Some(i); }
                                });
                            }
                        });
                    }
                }
            } else {
                ui.strong("Playlist");
                ui.space(8.0);
                ui.secondary("Open an album or audio file to see its tracks here.");
            }
        });

        // YouTube-style Playback Settings popover inside Now Playing
        if self.playback_menu_open {
            let pop_w = 344.0_f32.min(stage_rect.width() - 24.0);
            let pop_h = 224.0;
            let pop_rect = rect(
                (stage_rect.max.x - 16.0 - pop_w).max(stage_rect.min.x + 12.0),
                (stage_rect.max.y - 68.0 - pop_h).max(stage_rect.min.y + 12.0),
                pop_w,
                pop_h,
            );
            Panel::new("pb-menu", pop_rect).corner(Corner::Radius(16.0)).padding(14.0).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("Playback settings");
                    let gap = (ui.available_width() - 166.0).max(8.0);
                    ui.allocate_response(vec2(gap, 1.0), Sense::Hover);
                    if ui.icon_button(Icon::Close).clicked() {
                        toggle_pb_menu = true;
                    }
                });
                ui.space(6.0);
                ui.caption("Playback speed");
                let mut sp_idx = SPEEDS.iter().position(|s| (*s - speed).abs() < 0.01).unwrap_or(2);
                if ui.segmented(&mut sp_idx, &["0.5x", "0.75x", "1x", "1.25x", "1.5x", "1.75x", "2x"]).changed {
                    speed_pick = Some(SPEEDS[sp_idx]);
                }
                ui.space(8.0);
                ui.caption("Seek forward / backward");
                let mut sk_idx = SEEK_STEPS.iter().position(|&s| s == seek_step).unwrap_or(4);
                if ui.segmented(&mut sk_idx, &["5s", "10s", "15s", "20s", "30s"]).changed {
                    seek_step_pick = Some(SEEK_STEPS[sk_idx]);
                }
                ui.space(8.0);
                ui.caption("Sleep timer");
                let mut sl_idx = match self.s.sleep_minutes {
                    Some(15) => 1,
                    Some(30) => 2,
                    Some(60) => 3,
                    _ => 0,
                };
                if ui.segmented(&mut sl_idx, &["Off", "15m", "30m", "60m"]).changed {
                    sleep_pick = Some([None, Some(15), Some(30), Some(60)][sl_idx]);
                }
            });
        }

        self.scrub = scrub;
        if toggle_viz {
            self.s.saved.viz_enabled = !self.s.saved.viz_enabled;
            self.s.persist_state();
        }
        if step_viz != 0 { self.mesh.step(step_viz); }
        if toggle_eq { self.eq_ui.open = !self.eq_ui.open; }
        if toggle_pb_menu { self.playback_menu_open = !self.playback_menu_open; }
        if edit_album {
            if let Some(id) = cur_id { self.edit_album(&id); }
        }
        if let Some(i) = edit_tr {
            if let Some(id) = self.s.entry.as_ref().map(|e| e.id.clone()) {
                self.edit_track(&id, i);
            }
        }
        if toggle { self.s.toggle(); }
        if prev { self.s.prev_track(); }
        if next { self.s.next_track(); }
        if skip != 0.0 { self.s.skip(skip); }
        if let Some(t) = seek_to { self.s.seek_to(t); }
        if toggle_mute { self.s.toggle_mute(); }
        if let Some(v) = vol_change { self.s.set_volume(v); }
        if vol_rel { self.s.persist_state(); }
        if let Some(s) = speed_pick { self.s.set_speed(s); }
        if let Some(st) = seek_step_pick { self.s.set_seek_secs(st); }
        if let Some(m) = sleep_pick { self.s.set_sleep(m); }
        if let Some(i) = goto { self.s.goto_track(i); }
        if add_bm { self.s.add_bookmark(); }
        if let Some(i) = seek_bm { self.s.go_bookmark(i); }
        if let Some(i) = del_bm { self.s.del_bookmark(i); }
        if go_mini { self.enter_mini(); }
    }

    fn read_along_view(&mut self, ctx: &mut Context, area: Rect) {
        Panel::new("readalong", area).corner(Corner::Radius(20.0)).padding(16.0).show(ctx, |ui| {
            let book_cover = self.s.entry.as_ref().and_then(|e| self.covers.get(&e.id).copied().flatten());
            let book_title = self.s.entry.as_ref().map(|e| e.title.clone()).unwrap_or_else(|| "Read Along".into());
            ui.horizontal(|ui| {
                match book_cover {
                    Some(img) => { ui.image(img, vec2(40.0, 40.0), Corner::Radius(8.0)); }
                    None => {
                        let r = ui.allocate_response(vec2(40.0, 40.0), Sense::Hover);
                        let (sc, fill) = (ui.surface.secondary_color(), ui.surface.fill_color());
                        let mut p = ui.painter();
                        p.fill(r.rect, Corner::Radius(8.0), fill);
                        p.icon(r.rect.center(), 18.0, Icon::Eye, sc);
                    }
                }
                ui.space(6.0);
                ui.heading(&book_title);
            });
            ui.space(4.0);
            if let Some((key, title, dur)) = self.s.ra_info() {
                let (pos, status) = (self.s.pos(), self.s.transcription_status());
                let acc = accent_color(self.accent());
                for act in self.ra.show(ui, &key, &title, pos, dur, &status, acc) {
                    self.s.apply_ra(act);
                }
            } else {
                ui.space(24.0);
                ui.secondary("Open an audiobook to start reading along.");
            }
        });
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.heading("Settings");
        ScrollArea::new().insets(0.0, 0.0).show(ui, |ui| {
            section(ui, "Library", |ui| {
                if self.s.saved.roots.is_empty() {
                    ui.secondary("No folders yet. Add one, or drop it onto the window.");
                }
                let mut remove = None;
                for (i, r) in self.s.saved.roots.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button("Remove").clicked() { remove = Some(i); }
                        ui.label(&r.display().to_string());
                    });
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.s.picking(), |ui| ui.button("Add folder...")).clicked {
                        self.s.pick_folder();
                    }
                    if ui.button("Rescan").clicked() { self.s.start_scan(); }
                    if ui.button("Remove missing files").clicked() { self.s.prune_library_now(); }
                    if self.s.scanning() { ui.spinner(); }
                });
                if let Some(i) = remove { self.s.remove_root(i); }
                ui.caption(&format!("{} item(s) in the library.", self.s.library.len()));
            });
            ui.space(12.0);
            section(ui, "Appearance", |ui| {
                let mut idx = ThemePreset::ALL.iter().position(|p| *p == self.s.saved.theme).unwrap_or(0);
                let labels: Vec<&str> = ThemePreset::ALL.iter().map(|p| p.label()).collect();
                if ui.segmented(&mut idx, &labels).changed {
                    self.s.saved.theme = ThemePreset::ALL[idx];
                    self.s.saved.accent = ThemePreset::ALL[idx].default_accent();
                    self.s.persist_state();
                }
                if ui.toggle(&mut self.s.saved.auto_accent, "Use the cover's color as the accent").changed {
                    self.s.persist_state();
                }
                ui.secondary("Accent");
                ui.horizontal(|ui| {
                    for (name, rgb) in ACCENT_SWATCHES {
                        if ui.add(Button::new(name).tinted(accent_color(rgb))).clicked() {
                            self.s.saved.accent = rgb;
                            self.s.saved.auto_accent = false;
                            self.s.persist_state();
                        }
                    }
                });
            });
            ui.space(12.0);
            section(ui, "Transcription (read-along)", |ui| {
                let mut mi = Model::ALL.iter().position(|m| *m == self.s.saved.whisper_model).unwrap_or(1);
                let labels: Vec<&str> = Model::ALL.iter().map(|m| m.label()).collect();
                if ui.segmented(&mut mi, &labels).changed {
                    self.s.saved.whisper_model = Model::ALL[mi];
                    self.s.persist_state();
                }
                if ui.toggle(&mut self.s.saved.auto_transcribe, "Start transcribing automatically when I open read-along").changed {
                    self.s.persist_state();
                }
                ui.caption(if transcribe::model_path(self.s.saved.whisper_model).exists() {
                    "Model downloaded. Everything runs offline."
                } else {
                    "The model downloads once on first use; after that everything runs offline."
                });
            });
            ui.space(12.0);
            section(ui, "Playback", |ui| {
                ui.secondary("Volume");
                let mut v = self.s.saved.volume;
                let r = ui.slider(&mut v, 0.0..=1.0);
                ui.ctx.access_label(r.id, "Volume");
                if r.changed { self.s.set_volume(v); }
                if r.released { self.s.persist_state(); }
                ui.space(8.0);
                ui.secondary("Seek forward / backward step");
                let mut sk_idx = SEEK_STEPS.iter().position(|&s| s == self.s.saved.seek_secs).unwrap_or(4);
                if ui.segmented(&mut sk_idx, &["5s", "10s", "15s", "20s", "30s"]).changed {
                    self.s.set_seek_secs(SEEK_STEPS[sk_idx]);
                }
            });
            ui.space(12.0);
            section(ui, "Updates", |ui| {
                ui.caption(&format!("Installed version: {}", env!("CARGO_PKG_VERSION")));
                let mut mode_idx = match self.s.saved.update_mode {
                    UpdateMode::Manual => 0,
                    UpdateMode::Auto => 1,
                };
                if ui.segmented(&mut mode_idx, &["Manual", "Auto"]).changed {
                    self.s.saved.update_mode = if mode_idx == 1 { UpdateMode::Auto } else { UpdateMode::Manual };
                    self.s.persist_state();
                    if self.s.saved.update_mode == UpdateMode::Auto
                        && matches!(
                            self.update_state,
                            UpdateState::Idle | UpdateState::UpToDate { .. } | UpdateState::Error(_)
                        )
                    {
                        self.update_state = UpdateState::Checking { auto: true };
                        self.update_rx = Some(updater::check_in_background(
                            env!("CARGO_PKG_VERSION"),
                            true,
                            self.waker.clone(),
                        ));
                    }
                }
                ui.caption(match self.s.saved.update_mode {
                    UpdateMode::Manual => {
                        "Manual: checks when requested; Download & Update updates and restarts automatically."
                    }
                    UpdateMode::Auto => {
                        "Auto: downloads & installs updates automatically in background; waits for your click to restart."
                    }
                });
                ui.space(6.0);
                let state = self.update_state.clone();
                match state {
                    UpdateState::Idle => {
                        ui.secondary("Check GitHub Releases for a newer version of Narrator.");
                        if ui.button("Check for Updates").clicked() {
                            self.update_state = UpdateState::Checking { auto: false };
                            self.update_rx = Some(updater::check_in_background(
                                env!("CARGO_PKG_VERSION"),
                                false,
                                self.waker.clone(),
                            ));
                        }
                    }
                    UpdateState::Checking { auto } => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.secondary(if auto {
                                "Checking for automatic updates..."
                            } else {
                                "Checking GitHub Releases..."
                            });
                        });
                    }
                    UpdateState::UpToDate { tag } => {
                        ui.label(&format!("You're up to date (latest release: {tag})."));
                        ui.horizontal(|ui| {
                            if ui.button("Check Again").clicked() {
                                self.update_state = UpdateState::Checking { auto: false };
                                self.update_rx = Some(updater::check_in_background(
                                    env!("CARGO_PKG_VERSION"),
                                    false,
                                    self.waker.clone(),
                                ));
                            }
                            if ui.link("View Releases").clicked() {
                                let _ = open_url(updater::RELEASES_URL);
                            }
                        });
                    }
                    UpdateState::Available { tag, page_url, download_url, asset_name } => {
                        ui.strong(&format!("Update available: {tag}"));
                        ui.horizontal(|ui| {
                            if let (Some(url), Some(name)) = (download_url, asset_name) {
                                if ui.prominent_button("Download & Update").clicked() {
                                    self.update_state = UpdateState::Downloading { tag: tag.clone(), auto: false };
                                    self.update_rx = Some(updater::download_and_apply_in_background(
                                        tag,
                                        url,
                                        name,
                                        false,
                                        self.waker.clone(),
                                    ));
                                }
                            }
                            if ui.button("Open Release Page").clicked() {
                                let _ = open_url(&page_url);
                            }
                        });
                    }
                    UpdateState::Downloading { tag, auto } => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.secondary(&if auto {
                                format!("Auto-updating to {tag}...")
                            } else {
                                format!("Downloading & installing {tag}...")
                            });
                        });
                    }
                    UpdateState::RestartRequired { tag, plan, applied_in_place } => {
                        ui.strong(&if applied_in_place {
                            format!("Update {tag} installed — restart required to run the new version.")
                        } else {
                            format!("Update {tag} ready — click below to install and restart.")
                        });
                        let btn_label = if applied_in_place { "Restart Now" } else { "Install & Restart" };
                        if ui.prominent_button(btn_label).clicked() {
                            if let Err(e) = self.start_update_restart(&plan) {
                                self.s.toast(e);
                            } else {
                                self.win = None;
                                ui.ctx.host_commands.push(HostCommand::Close);
                            }
                        }
                    }
                    UpdateState::Error(msg) => {
                        ui.secondary(&msg);
                        ui.horizontal(|ui| {
                            if ui.button("Retry").clicked() {
                                self.update_state = UpdateState::Checking { auto: false };
                                self.update_rx = Some(updater::check_in_background(
                                    env!("CARGO_PKG_VERSION"),
                                    false,
                                    self.waker.clone(),
                                ));
                            }
                            if ui.link("Open Releases Page").clicked() {
                                let _ = open_url(updater::RELEASES_URL);
                            }
                        });
                    }
                }
            });
            ui.space(12.0);
            section(ui, "About", |ui| {
                let logo = self.logo;
                ui.horizontal(|ui| {
                    if let Some(id) = logo {
                        let r = ui.allocate_response(vec2(84.0, 84.0), Sense::Hover);
                        ui.painter().image(r.rect, Corner::Radius(18.0), id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
                        ui.space(8.0);
                    }
                    let col_w = ui.available_width().max(180.0);
                    ui.vertical(col_w, |ui| {
                        ui.subheading("Narrator 3.0");
                        ui.secondary(&format!("Version {}", env!("CARGO_PKG_VERSION")));
                        ui.space(4.0);
                        ui.label("A modern glassmorphic desktop audiobook player with 3D visualizations and offline Whisper read-along transcription built in Rust.");
                        ui.space(6.0);
                        ui.horizontal(|ui| {
                            if ui.link("Website").clicked() { let _ = open_url(updater::WEBSITE_URL); }
                            if ui.link("GitHub").clicked() { let _ = open_url(updater::REPO_URL); }
                            if ui.link("Releases").clicked() { let _ = open_url(updater::RELEASES_URL); }
                            if ui.link("License").clicked() {
                                self.about_detail = if self.about_detail == Some("license") { None } else { Some("license") };
                            }
                            if ui.link("Credits").clicked() {
                                self.about_detail = if self.about_detail == Some("credits") { None } else { Some("credits") };
                            }
                        });
                    });
                });
                match self.about_detail {
                    Some("license") => {
                        ui.space(6.0);
                        ui.caption("MIT License — Copyright (c) manusankar007. See LICENSE in the GitHub repository for full terms.");
                    }
                    Some("credits") => {
                        ui.space(6.0);
                        ui.caption("Built with Rust, rust-glass, rodio, whisper.cpp (whisper-rs), lofty, and winit.");
                    }
                    _ => {}
                }
            });
        });
    }

    fn player_bar(&mut self, ctx: &mut Context, bar: Rect) {
        let loaded = self.s.entry.is_some();
        let (pos, total) = (self.s.pos(), self.s.total.unwrap_or(0.0));
        let playing = self.s.is_playing();
        let speed = self.s.effective_speed();
        let seek_step = self.s.saved.seek_secs;
        let muted = self.s.is_muted();
        let show_edit = loaded && self.nav != V_READ_ALONG;
        let acc = accent_color(self.accent());
        let cur_id = self.s.entry.as_ref().map(|e| e.id.clone());
        let (title, chapter, cover) = match &self.s.entry {
            Some(e) => (
                e.title.clone(),
                e.tracks.get(self.s.book.index).map(|t| t.title.clone()).unwrap_or_default(),
                self.covers.get(&e.id).copied().flatten(),
            ),
            None => ("Nothing playing".into(), "Pick an album from your library".into(), None),
        };
        let (mut toggle, mut prev, mut next, mut skip) = (false, false, false, 0.0f32);
        let (mut seek_to, mut scrub, mut speed_pick) = (None, self.scrub, None);
        let (mut toggle_eq, mut open_np, mut go_mini, mut edit_cur) = (false, false, false, false);
        let (mut toggle_mute, mut vol_change, mut vol_rel) = (false, None::<f32>, false);
        let eq_on = self.s.saved.eq.enabled;

        Panel::new("player", bar).corner(Corner::Radius(24.0)).padding(14.0).show(ctx, |ui| {
            ui.add_enabled(loaded, |ui| {
                ui.horizontal(|ui| {
                    let thumb = vec2(44.0, 44.0);
                    match cover {
                        Some(img) => {
                            if ui.image(img, thumb, Corner::Radius(10.0)).clicked {
                                open_np = true;
                            }
                        }
                        None => {
                            let r = ui.allocate_response(thumb, Sense::Click);
                            let (sc, fill) = (ui.surface.secondary_color(), ui.surface.fill_color());
                            let mut p = ui.painter();
                            p.fill(r.rect, Corner::Radius(10.0), fill);
                            p.icon(r.rect.center(), 20.0, Icon::Music, sc);
                            if r.clicked {
                                open_np = true;
                            }
                        }
                    }
                    let tw = (ui.available_width() - 320.0).max(60.0);
                    let t1 = ellipsize(ui, &title, &TextStyle::new(14.5).weight(Weight::Semibold), tw);
                    let t2 = ellipsize(ui, &chapter, &TextStyle::new(12.5), tw);
                    let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
                    let r = ui.allocate_response(vec2(tw, 44.0), Sense::Hover);
                    let mut p = ui.painter();
                    p.text(vec2(r.rect.min.x, r.rect.min.y + 3.0), &t1, tc);
                    p.text(vec2(r.rect.min.x, r.rect.min.y + 24.0), &t2, sc);
                    if ui.icon_button(Icon::Backward).clicked() { prev = true }
                    if ui.button(&format!("-{seek_step}")).clicked() { skip = -(seek_step as f32) }
                    if Self::play_pause_button(ui, playing, 40.0, acc) { toggle = true }
                    if ui.button(&format!("+{seek_step}")).clicked() { skip = seek_step as f32 }
                    if ui.icon_button(Icon::Forward).clicked() { next = true }
                    if ui.icon_button(Icon::Window).clicked() { go_mini = true }
                });
                ui.horizontal(|ui| {
                    ui.caption(&fmt(scrub.unwrap_or(pos)));
                    let right_controls = if show_edit { 344.0 } else { 276.0 };
                    let w = (ui.available_width() - right_controls).max(80.0);
                    let mut v = slider_display_pos(pos, total, w, scrub);
                    let r = ui.add(Slider::new(&mut v, 0.0..=total.max(1.0)).width(w));
                    ui.ctx.access_label(r.id, "Position");
                    if r.changed { scrub = Some(v); }
                    if scrub.is_some() && !r.held { seek_to = scrub.take(); }
                    ui.caption(&fmt(total));
                    let tc = ui.surface.text_color();
                    if Self::mute_button(ui, muted, tc) {
                        toggle_mute = true;
                    }
                    let mut vol = self.s.saved.volume;
                    let vr = ui.add(Slider::new(&mut vol, 0.0..=1.0).width(68.0));
                    ui.ctx.access_label(vr.id, "Volume");
                    if vr.changed { vol_change = Some(vol); }
                    if vr.released { vol_rel = true; }
                    let next_speed = SPEEDS.iter().copied().find(|s| *s > speed + 0.01).unwrap_or(SPEEDS[0]);
                    if ui.button(&format!("{speed}x")).clicked() { speed_pick = Some(next_speed); }
                    if ui.add(if eq_on { Button::new("EQ").prominent() } else { Button::new("EQ") }).clicked() {
                        toggle_eq = true;
                    }
                    if show_edit && ui.button("Edit").clicked() {
                        edit_cur = true;
                    }
                });
            });
        });

        self.scrub = scrub;
        if toggle { self.s.toggle() }
        if prev { self.s.prev_track() }
        if next { self.s.next_track() }
        if skip != 0.0 { self.s.skip(skip) }
        if let Some(t) = seek_to { self.s.seek_to(t) }
        if toggle_mute { self.s.toggle_mute() }
        if let Some(v) = vol_change { self.s.set_volume(v) }
        if vol_rel { self.s.persist_state() }
        if let Some(v) = speed_pick { self.s.set_speed(v) }
        if toggle_eq { self.eq_ui.open = !self.eq_ui.open }
        if open_np { self.nav = V_NOW_PLAYING }
        if edit_cur {
            if let Some(id) = cur_id { self.edit_album(&id); }
        }
        if go_mini { self.enter_mini() }
    }

    fn open_dropped(&mut self, path: &Path) {
        if path.is_dir() {
            self.s.add_root(path);
        } else if self.s.open_path(path) {
            self.queue_open = true;
        } else {
            self.s.toast("That file isn't a supported audio file.");
        }
    }

    fn start_update_restart(&mut self, plan: &RestartPlan) -> Result<(), String> {
        self.s.persist_state();
        updater::execute_restart(plan)
    }

    fn apply_update_restart(&mut self, ctx: &mut Context, plan: &RestartPlan) {
        match self.start_update_restart(plan) {
            Ok(()) => {
                self.win = None;
                ctx.host_commands.push(HostCommand::Close);
            }
            Err(e) => self.s.toast(e),
        }
    }
}

impl App for Narrator {
    fn setup(&mut self, ctx: &mut Context) {
        updater::cleanup_stale_files();
        self.logo = upload_logo(ctx);
        let waker = ctx.waker();
        self.waker = waker.clone();
        self.hk = Some(Hotkeys::new(waker.clone()));
        self.worker = Some(CoverWorker::new(waker.clone()));
        let arg = self.pending_open.take();
        self.s.start(waker.clone(), arg.as_deref());
        if self.s.saved.update_mode == UpdateMode::Auto {
            self.update_state = UpdateState::Checking { auto: true };
            self.update_rx = Some(updater::check_in_background(
                env!("CARGO_PKG_VERSION"),
                true,
                waker,
            ));
        }
    }

    #[cfg(feature = "window-control")]
    fn window_created(&mut self, window: &winit::window::Window) {
        // SAFETY: this is the reference rust-glass 0.4.0 passes from its `Arc<Window>` (see window.rs).
        let ctl = unsafe { WindowCtl::from_ref(window) };
        let (bg, fg, border) = self.s.saved.theme.title_bar_rgb();
        ctl.set_title_bar(bg, fg, border);
        self.win = Some(ctl);
    }

    fn file_dropped(&mut self, _ctx: &mut Context, path: &Path) {
        self.open_dropped(path);
    }

    fn close_requested(&mut self, _ctx: &mut Context) -> bool {
        self.win = None;
        self.s.persist_state();
        true
    }

    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        self.s.tick();
        if self.s.library_replaced {
            self.drop_images(ctx);
            self.s.library_replaced = false;
        }
        self.receive_covers(ctx);
        if let Some(rx) = &self.update_rx {
            match rx.try_recv() {
                Ok(UpdateEvent::Checked { state, auto }) => {
                    self.update_rx = None;
                    if auto {
                        match state {
                            UpdateState::Available { tag, download_url: Some(url), asset_name: Some(name), .. } => {
                                self.update_state = UpdateState::Downloading { tag: tag.clone(), auto: true };
                                self.update_rx = Some(updater::download_and_apply_in_background(
                                    tag,
                                    url,
                                    name,
                                    true,
                                    self.waker.clone(),
                                ));
                            }
                            UpdateState::Error(_) => {
                                self.update_state = UpdateState::Idle;
                            }
                            other => {
                                self.update_state = other;
                            }
                        }
                    } else {
                        self.update_state = state;
                    }
                }
                Ok(UpdateEvent::Ready { tag, auto, result }) => {
                    self.update_rx = None;
                    match result {
                        Ok((plan, applied_in_place)) => {
                            if auto {
                                self.update_state = UpdateState::RestartRequired {
                                    tag: tag.clone(),
                                    plan,
                                    applied_in_place,
                                };
                                self.s.toast(if applied_in_place {
                                    format!("Narrator {tag} updated. Click Restart when ready.")
                                } else {
                                    format!("Narrator {tag} ready. Click Install & Restart when ready.")
                                });
                            } else {
                                self.update_state = UpdateState::RestartRequired {
                                    tag: tag.clone(),
                                    plan: plan.clone(),
                                    applied_in_place,
                                };
                                self.apply_update_restart(ctx, &plan);
                            }
                        }
                        Err(e) => {
                            self.update_state = UpdateState::Error(e);
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.update_state = UpdateState::Error("Update check interrupted.".into());
                    self.update_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        for m in std::mem::take(&mut self.s.toasts) {
            ctx.toast(Some(Icon::Info), m);
        }

        let want = (self.s.saved.theme, self.accent());
        if self.applied != Some(want) {
            apply_theme(ctx, want.0, want.1);
            if let Some(w) = &self.win {
                let (bg, fg, border) = want.0.title_bar_rgb();
                w.set_title_bar(bg, fg, border);
            }
            self.applied = Some(want);
        }
        let back = self.s.entry.as_ref().and_then(|e| {
            if !self.backs.contains_key(&e.id) {
                if let Some(w) = &mut self.worker {
                    w.request(e, true);
                }
            }
            self.backs.get(&e.id).copied().flatten()
        });
        let viz_visible = if self.mini.want {
            self.mini_viz
        } else {
            self.nav == V_NOW_PLAYING && self.s.saved.viz_enabled
        };
        ctx.quality = if viz_visible { Quality::Auto } else { Quality::Reduced };
        paint_backdrop(ctx, back, self.s.saved.theme);

        self.media_keys();
        let maxed = self.win.as_ref().is_some_and(|w| w.is_maximized());
        let win = &self.win;
        let (ops, again) = self.mini.step(maxed, || win.as_ref().map(|w| w.snapshot()).unwrap_or_default());
        if let Some(w) = &self.win {
            for op in &ops {
                w.apply(*op);
            }
        }
        if again {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        let playing = self.s.is_playing();
        if viz_visible {
            if playing {
                self.mesh.update(&self.s.engine.tap, true, ctx.dt);
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        } else {
            self.viz.release(ctx);
            if playing {
                if self.nav == V_READ_ALONG {
                    ctx.request_repaint_after(Duration::from_millis(120));
                } else {
                    let frac = self.s.pos().fract().max(0.0);
                    let speed = self.s.effective_speed().max(0.5);
                    let next_sec = ((1.0 - frac) / speed).clamp(0.25, 1.0);
                    ctx.request_repaint_after(Duration::from_secs_f32(next_sec));
                }
            }
        }
        if self.mini.want {
            self.mini_view(ctx);
            self.shortcuts(ctx);
            return;
        }

        let screen = ctx.screen;
        let side_rect = rect(MARGIN, MARGIN, SIDEBAR_W, (screen.height() - 2.0 * MARGIN).max(200.0));
        let rx = side_rect.max.x + MARGIN;
        let right_w = (screen.width() - rx - MARGIN).max(360.0);

        self.sidebar(ctx, side_rect);

        if self.nav == V_NOW_PLAYING {
            let np_rect = rect(rx, MARGIN, right_w, (screen.height() - 2.0 * MARGIN).max(240.0));
            self.now_playing_view(ctx, np_rect);
            self.windows(ctx);
            self.shortcuts(ctx);
            return;
        }

        let has_search = matches!(self.nav, V_ALBUMS | V_ARTISTS | V_GENRES | V_FOLDERS);
        let bar_rect = rect(rx, screen.height() - MARGIN - BAR_H, right_w, BAR_H);
        let body_y = if has_search {
            let search_rect = rect(rx, MARGIN, right_w, SEARCH_H);
            self.search_header(ctx, search_rect);
            search_rect.max.y + MARGIN
        } else {
            MARGIN
        };
        let body_h = (bar_rect.min.y - body_y - MARGIN).max(160.0);

        let show_queue = has_search && self.queue_open && self.s.entry.is_some();
        let main_w = if show_queue { (right_w - QUEUE_W - MARGIN).max(260.0) } else { right_w };
        let main_rect = rect(rx, body_y, main_w, body_h);

        match self.nav {
            V_ARTISTS => self.split_group_view(ctx, main_rect, true),
            V_GENRES => self.split_group_view(ctx, main_rect, false),
            V_ALBUMS => self.albums_view(ctx, main_rect),
            V_FOLDERS => self.folders_view(ctx, main_rect),
            V_READ_ALONG => self.read_along_view(ctx, main_rect),
            _ => {
                Panel::new("settings", main_rect).corner(Corner::Radius(20.0)).padding(16.0).show(ctx, |ui| {
                    self.settings(ui);
                });
            }
        }

        if show_queue {
            let q_rect = rect(main_rect.max.x + MARGIN, body_y, QUEUE_W, body_h);
            self.queue_panel(ctx, q_rect);
        }

        self.player_bar(ctx, bar_rect);
        self.windows(ctx);
        self.shortcuts(ctx);
    }
}
