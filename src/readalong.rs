//! Read-along view: a synced, clickable transcript of the current chapter.
//! Click a word to select it, shift-click to extend to a phrase, double-click to jump the audio there.
//!
//! rust-glass has no wrapped, per-word clickable text, so the words are laid out here: each word is
//! measured, wrapped into lines, painted, and the pointer is hit-tested against the word rectangles.
use crate::{
    kit::{BAR_H, MARGIN, ellipsize},
    theme::contrast_text,
    transcribe::{self, Status, Transcript},
};
use rust_glass::{
    context::Cursor,
    prelude::*,
    text::{TextLayout, TextStyle, Weight},
};
use std::rc::Rc;

pub enum RaAct {
    Seek(f32),
    Save { text: String, context: String, t0: f32, t1: f32 },
    PlayPhrase(f32, f32),
    Transcribe,
    Cancel,
    Close,
}

pub struct ReadAlong {
    pub open: bool,
    pub font_size: f32,
    key: String,
    ver: u64,
    tr: Transcript,
    sents: Vec<(usize, usize)>,
    sel: Option<(usize, usize)>,
    anchor: usize,
    view: usize,
    browsing: bool,
    scroll_acc: f32,
    pending_sel: Option<(usize, usize)>,
}

impl Default for ReadAlong {
    fn default() -> Self {
        Self {
            open: false,
            font_size: 22.0,
            key: String::new(),
            ver: 0,
            tr: Transcript::default(),
            sents: Vec::new(),
            sel: None,
            anchor: 0,
            view: 0,
            browsing: false,
            scroll_acc: 0.0,
            pending_sel: None,
        }
    }
}

pub fn split_sentences(words: &[(f32, f32, String)]) -> Vec<(usize, usize)> {
    const ABBR: &[&str] = &[
        "Mr.", "Mrs.", "Ms.", "Dr.", "St.", "Prof.", "Jr.", "Sr.", "Mt.", "U.S.", "vs.", "Capt.", "Col.",
        "Lt.", "Sgt.", "Gen.", "Rev.",
    ];
    let (mut out, mut s) = (vec![], 0usize);
    for i in 0..words.len() {
        let w = words[i].2.trim_end_matches(|c| matches!(c, '"' | '\'' | ')' | '”' | '’'));
        let end = w.ends_with('.') || w.ends_with('!') || w.ends_with('?') || w.ends_with('…');
        let long = i + 1 - s >= 40;
        let gap = i + 1 < words.len() && words[i + 1].0 - words[i].1 > 2.0 && i + 1 - s >= 12;
        if (end && !ABBR.contains(&w)) || long || gap || i + 1 == words.len() {
            out.push((s, i));
            s = i + 1;
        }
    }
    out
}

fn clean(words: &[(f32, f32, String)]) -> String {
    let joined: Vec<&str> = words.iter().map(|w| w.2.as_str()).collect();
    joined
        .join(" ")
        .trim_matches(|c: char| {
            !c.is_alphanumeric() && !matches!(c, '$' | '%' | '#' | '@' | '&' | '+' | '£' | '€')
        })
        .to_string()
}

impl ReadAlong {
    /// Selects words `a..=b`; used by screenshots and tests.
    #[doc(hidden)]
    pub fn select(&mut self, a: usize, b: usize) {
        self.pending_sel = Some((a, b));
    }

    /// Reloads the transcript when the chapter or the saved text changed, keeping the selection by time.
    fn sync(&mut self, key: &str, st: &Status) {
        if key == self.key && st.version == self.ver {
            return;
        }
        let same = key == self.key;
        // Remember the selection by time: newly transcribed slices can insert words
        // before it, which would shift every word index.
        let keep = if same {
            self.sel.and_then(|(x, y)| {
                let w = &self.tr.words;
                Some((w.get(x.min(y))?.0, w.get(x.max(y))?.0, w.get(self.anchor)?.0))
            })
        } else {
            None
        };
        if !same {
            self.sel = None;
            self.browsing = false;
        }
        self.key = key.to_string();
        self.ver = st.version;
        self.tr = transcribe::load(key);
        self.sents = split_sentences(&self.tr.words);
        if let Some((a, b)) = self.pending_sel.take() {
            let n = self.tr.words.len();
            if n > 0 {
                self.sel = Some((a.min(n - 1), b.min(n - 1)));
                self.anchor = a.min(n - 1);
            }
        } else if same {
            self.sel = None;
            let n = self.tr.words.len();
            if let (Some((ta, tb, tn)), true) = (keep, n > 0) {
                let at = |t: f32| self.tr.words.partition_point(|w| w.0 < t - 0.001).min(n - 1);
                let (a, b, c) = (at(ta), at(tb), at(tn));
                self.sel = Some((a, b));
                self.anchor = c;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        key: &str,
        title: &str,
        pos: f32,
        dur: f32,
        st: &Status,
        saved: &[(f32, f32)],
        acc: Color,
    ) -> Vec<RaAct> {
        let mut acts = Vec::new();
        self.sync(key, st);

        ui.heading("Read-along");
        let tw = ui.available_width();
        let tl = ellipsize(ui, title, &TextStyle::new(13.0), tw);
        let r = ui.allocate_response(vec2(tw, tl.size.y), Sense::Hover);
        let sc = ui.surface.secondary_color();
        ui.painter().text(r.rect.min, &tl, sc);
        ui.horizontal(|ui| {
            if st.active {
                if ui.button("Stop").clicked() {
                    acts.push(RaAct::Cancel);
                }
            } else if ui.button("Transcribe").clicked() {
                acts.push(RaAct::Transcribe);
            }
            if ui.button("A-").clicked() {
                self.font_size = (self.font_size - 2.0).max(16.0);
            }
            if ui.button("A+").clicked() {
                self.font_size = (self.font_size + 2.0).min(30.0);
            }
            if self.browsing && ui.button("Follow audio").clicked() {
                self.browsing = false;
            }
            if ui.button("Close").clicked() {
                acts.push(RaAct::Close);
            }
        });

        let cov = if dur > 0.0 { self.tr.done.len() as f32 / Transcript::slices(dur) as f32 } else { 0.0 };
        if st.active {
            ui.progress(st.frac.clamp(0.0, 1.0));
            ui.caption(&st.phase);
        } else if let Some(e) = &st.error {
            ui.strong("Transcription problem");
            ui.secondary(e);
        } else if cov < 1.0 && !self.tr.words.is_empty() {
            ui.caption(&format!("Transcribed {:.0}% of this chapter", cov * 100.0));
        }

        if self.tr.words.is_empty() {
            ui.space(40.0);
            if st.active {
                ui.secondary("Transcribing... the text appears here as soon as the first section is ready.");
            } else {
                ui.secondary("There is no transcript for this chapter yet.");
                if ui.button("Transcribe now").clicked() {
                    acts.push(RaAct::Transcribe);
                }
            }
            return acts;
        }

        let n_words = self.tr.words.len();
        let pp = self.tr.words.partition_point(|w| w.0 <= pos);
        let cur = if pp > 0 { Some(pp - 1) } else { None };
        let last_sent = self.sents.len() - 1;
        let cs = cur.map(|c| self.sents.partition_point(|s| s.1 < c).min(last_sent));
        // Only highlight a word while the audio is actually inside transcribed speech.
        let hl = cur.filter(|&c| self.tr.covers(pos) && pos <= self.tr.words[c].1 + 2.0);
        if !self.tr.covers(pos) {
            ui.caption("This part of the chapter isn't transcribed yet.");
        }
        if !self.browsing {
            self.view = cs.unwrap_or(0);
        }
        self.view = self.view.min(last_sent);

        // Selection bar.
        if let Some((x, y)) = self.sel {
            let (a, b) = (x.min(y).min(n_words - 1), x.max(y).min(n_words - 1));
            let text = clean(&self.tr.words[a..=b]);
            let si = self.sents.partition_point(|s| s.1 < a).min(last_sent);
            let (sa, sb) = self.sents[si];
            let w = ui.available_width();
            let q = ellipsize(ui, &format!("\"{text}\""), &TextStyle::new(15.0).weight(Weight::Semibold), w);
            let r = ui.allocate_response(vec2(w, q.size.y), Sense::Hover);
            ui.painter().text(r.rect.min, &q, acc);
            ui.horizontal(|ui| {
                if !text.is_empty() && ui.add(Button::new("Save").prominent()).clicked() {
                    acts.push(RaAct::Save {
                        text: text.clone(),
                        context: clean(&self.tr.words[sa..=sb]),
                        t0: self.tr.words[a].0,
                        t1: self.tr.words[b].1,
                    });
                }
                if ui.button("Play").clicked() {
                    acts.push(RaAct::PlayPhrase((self.tr.words[a].0 - 0.2).max(0.0), self.tr.words[b].1 + 0.2));
                }
                if ui.button("Sentence").clicked() {
                    self.sel = Some((sa, sb));
                    self.anchor = sa;
                }
                if ui.button("Clear").clicked() {
                    self.sel = None;
                }
            });
        } else {
            ui.caption("Click a word, shift-click to extend to a phrase, double-click to jump the audio there.");
        }
        ui.space(6.0);

        // ---- the text block ----
        let avail_w = ui.available_width();
        let block_h = (ui.available_height() - (BAR_H + 2.0 * MARGIN)).max(120.0);
        let resp = ui.allocate_response(vec2(avail_w, block_h), Sense::Click);
        let col_w = avail_w.min(780.0);
        let left = resp.rect.min.x + (avail_w - col_w) / 2.0;
        let (right, bottom) = (left + col_w, resp.rect.max.y);

        // Wheel: one sentence per notch, however many small events a trackpad sends.
        if resp.hovered {
            self.scroll_acc += ui.ctx.input.scroll.y;
            while self.scroll_acc.abs() >= 40.0 {
                self.browsing = true;
                if self.scroll_acc < 0.0 {
                    self.view += 1;
                    self.scroll_acc += 40.0;
                } else {
                    self.view = self.view.saturating_sub(1);
                    self.scroll_acc -= 40.0;
                }
            }
            self.view = self.view.min(last_sent);
        }

        let style = TextStyle::new(self.font_size);
        let space = 5.0;
        let mut placed: Vec<(usize, Rect, bool, Rc<TextLayout>)> = Vec::new();
        let mut y = resp.rect.min.y;
        'outer: for si in self.view.saturating_sub(2)..self.sents.len() {
            let (a, b) = self.sents[si];
            let active = Some(si) == cs;
            let mut x = left;
            let mut line_h = 0.0f32;
            for wi in a..=b {
                let lw = ui.layout_text(&self.tr.words[wi].2, &style);
                let (w, h) = (lw.size.x, lw.size.y);
                if x > left && x + w > right {
                    x = left;
                    y += line_h + 4.0;
                    line_h = 0.0;
                }
                line_h = line_h.max(h);
                if y + h > bottom {
                    break 'outer;
                }
                placed.push((wi, rect(x, y, w, h), active, lw));
                x += w + space;
            }
            y += line_h + 14.0;
            if y > bottom {
                break;
            }
        }

        // Hit test: the gap between words belongs to the word before it, so clicks never fall through.
        let hit = resp.pointer.and_then(|pt| {
            placed.iter().find(|(_, r, _, _)| r.expand2(vec2(space / 2.0, 2.0)).contains(pt)).map(|p| p.0)
        });
        if hit.is_some() {
            ui.ctx.cursor = Cursor::Pointer;
        }
        if let Some(wi) = hit {
            if resp.double_clicked {
                acts.push(RaAct::Seek(self.tr.words[wi].0));
            } else if resp.clicked {
                if ui.ctx.input.modifiers.shift && self.sel.is_some() {
                    self.sel = Some((self.anchor.min(wi), self.anchor.max(wi)));
                } else {
                    self.anchor = wi;
                    self.sel = Some((wi, wi));
                }
            }
        }

        let (strong, weak) = (ui.surface.text_color(), ui.surface.secondary_color());
        let on_acc = contrast_text(acc);
        // Pass 1: selection, current-word and saved-phrase marks behind the text.
        let mut p = ui.painter();
        for (wi, r, _, _) in &placed {
            let (t0, t1, _) = &self.tr.words[*wi];
            let in_sel = self.sel.is_some_and(|(x, y)| *wi >= x.min(y) && *wi <= x.max(y));
            let pad = vec2(space / 2.0, 2.0);
            if in_sel {
                p.fill(r.expand2(pad), Corner::Radius(5.0), acc.alpha(0.35));
            }
            if Some(*wi) == hl {
                p.fill(r.expand2(pad), Corner::Radius(5.0), acc.alpha(0.75));
            }
            if saved.iter().any(|(s0, s1)| *t0 < *s1 && *t1 > *s0) {
                p.line(vec2(r.min.x, r.max.y - 1.0), vec2(r.max.x, r.max.y - 1.0), 1.5, acc);
            }
        }
        // Pass 2: the words themselves.
        for &(wi, r, active, ref lw) in &placed {
            let in_sel = self.sel.is_some_and(|(x, y)| wi >= x.min(y) && wi <= x.max(y));
            let color = if Some(wi) == hl {
                on_acc
            } else if in_sel || active {
                strong
            } else {
                weak
            };
            p.text(r.min, lw, color);
        }
        acts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_sentences_and_keeps_abbreviations() {
        let w: Vec<(f32, f32, String)> = ["Mr.", "Baggins", "left.", "He", "ran!", "Why?"]
            .iter()
            .enumerate()
            .map(|(i, s)| (i as f32, i as f32 + 0.5, s.to_string()))
            .collect();
        assert_eq!(split_sentences(&w), vec![(0, 2), (3, 4), (5, 5)]);
    }
}