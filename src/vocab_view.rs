//! Vocabulary page: spaced-repetition practice and the list of everything saved.
use crate::{
    kit::{BAR_H, MARGIN, centered_text, ellipsize},
    vocab::{VocAct, Vocab, now},
};
use rust_glass::{
    input::Key,
    prelude::*,
    text::{TextStyle, Weight},
};

#[derive(Default)]
pub struct VocabUi {
    pub all: bool,
    current: Option<u64>,
    revealed: bool,
    filter: String,
}

pub fn show(ui: &mut Ui, v: &Vocab, st: &mut VocabUi, acc: Color, allow_keys: bool) -> Vec<VocAct> {
    let mut acts = Vec::new();
    let t = now();
    let mut due: Vec<&crate::vocab::VocabItem> = v.items.iter().filter(|i| i.due <= t).collect();
    due.sort_by_key(|i| i.due);

    ui.heading("Vocabulary");
    let mut mode = usize::from(st.all);
    let practice = format!("Practice ({} due)", due.len());
    if ui.segmented(&mut mode, &[practice.as_str(), "All saved"]).changed {
        st.all = mode == 1;
    }
    ui.caption(&format!("{} saved words and phrases", v.items.len()));

    if v.items.is_empty() {
        ui.space(20.0);
        ui.secondary("Nothing saved yet. Words you save from Read-along appear here.");
        return acts;
    }

    if st.all {
        ui.search_field(&mut st.filter, "Filter");
        let q = st.filter.to_lowercase();
        let items: Vec<_> = v
            .items
            .iter()
            .rev()
            .filter(|i| q.is_empty() || i.text.to_lowercase().contains(&q) || i.context.to_lowercase().contains(&q))
            .collect();
        let tw = (ui.available_width() - 120.0).max(80.0);
        ScrollArea::new().insets(0.0, BAR_H + 2.0 * MARGIN).show_rows(ui, 60.0, items.len(), |ui, range| {
            for i in &items[range] {
                ui.horizontal(|ui| {
                    if ui.icon_button(Icon::Play).clicked() {
                        acts.push(VocAct::Play(i.id));
                    }
                    let l1 = ellipsize(ui, &i.text, &TextStyle::new(15.5).weight(Weight::Semibold), tw);
                    let l2 = ellipsize(ui, &i.context, &TextStyle::new(12.5), tw);
                    let l3 = ellipsize(ui, &format!("{}  -  level {}", i.book_title, i.level), &TextStyle::new(11.5), tw);
                    let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
                    let r = ui.allocate_response(vec2(tw, 60.0), Sense::Hover);
                    let mut p = ui.painter();
                    p.text(vec2(r.rect.min.x, r.rect.min.y + 2.0), &l1, tc);
                    p.text(vec2(r.rect.min.x, r.rect.min.y + 24.0), &l2, sc);
                    p.text(vec2(r.rect.min.x, r.rect.min.y + 42.0), &l3, sc);
                    if ui.icon_button(Icon::Trash).clicked() {
                        acts.push(VocAct::Delete(i.id));
                    }
                });
            }
        });
        return acts;
    }

    let cur = st.current.and_then(|id| due.iter().find(|i| i.id == id).copied()).or_else(|| due.first().copied());
    let Some(item) = cur else {
        ui.space(40.0);
        ui.subheading("All caught up");
        ui.secondary("Nothing is due right now. Come back later, or browse everything under All saved.");
        return acts;
    };
    if st.current != Some(item.id) {
        st.current = Some(item.id);
        st.revealed = false;
    }

    // Keyboard: R replays, Enter reveals, 1 = again, 2 = got it. A focused text field keeps its keys.
    if allow_keys && ui.ctx.ime_area.is_none() {
        if ui.ctx.input.take_key(Key::Char('r')) || ui.ctx.input.take_key(Key::Char('R')) {
            acts.push(VocAct::Play(item.id));
        }
        if !st.revealed && ui.ctx.input.take_key(Key::Enter) {
            st.revealed = true;
        } else if st.revealed {
            if ui.ctx.input.take_key(Key::Char('1')) {
                acts.push(VocAct::Review(item.id, false));
                st.current = None;
            } else if ui.ctx.input.take_key(Key::Char('2')) {
                acts.push(VocAct::Review(item.id, true));
                st.current = None;
            }
        }
    }

    ui.space(24.0);
    let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
    centered_text(ui, &format!("From {}", item.book_title), &TextStyle::new(13.0), sc);
    ui.space(10.0);
    ui.horizontal_centered(|ui| {
        if ui.add(Button::new("Listen  (R)").prominent()).clicked() {
            acts.push(VocAct::Play(item.id));
        }
    });
    ui.space(14.0);
    if !st.revealed {
        centered_text(ui, "Say or write what you heard, then check.", &TextStyle::new(14.0), tc);
        ui.horizontal_centered(|ui| {
            if ui.button("Show phrase  (Enter)").clicked() {
                st.revealed = true;
            }
        });
    } else {
        centered_text(ui, &item.text, &TextStyle::new(28.0).weight(Weight::Semibold), acc);
        ui.space(2.0);
        centered_text(ui, &item.context, &TextStyle::new(14.0), sc);
        ui.space(14.0);
        ui.horizontal_centered(|ui| {
            if ui.button("Again  (1)").clicked() {
                acts.push(VocAct::Review(item.id, false));
                st.current = None;
            }
            if ui.add(Button::new("Got it  (2)").prominent()).clicked() {
                acts.push(VocAct::Review(item.id, true));
                st.current = None;
            }
        });
    }
    acts
}
