//! Tag editor window. All writing lives in `tag_editor`/`session`; this only edits the form.
use crate::tag_editor::{CoverAction, EditScope, TagEditorState, TagSaveRequest};
use rust_glass::prelude::*;

pub enum TagAct {
    Save(TagSaveRequest),
    PickCover,
}

fn field(ui: &mut Ui, label: &str, text: &mut String) {
    ui.caption(label);
    ui.text_edit(text, "");
}

/// Draws the window; `open` stays on `st.open`. Returns what the user asked for this frame.
pub fn show(ctx: &mut Context, st: &mut TagEditorState) -> Vec<TagAct> {
    let mut acts = Vec::new();
    let Some(scope) = st.scope.clone() else { return acts };
    let (is_track, is_chaptered) = match &scope {
        EditScope::Track { is_chaptered, .. } => (true, *is_chaptered),
        EditScope::Album { .. } => (false, false),
    };
    let mut open = st.open;
    modal(ctx, Id::new("tag-editor"), &mut open, 700.0, |ui| {
        ui.heading(if is_track { "Edit track metadata" } else { "Edit album metadata" });
        ui.horizontal(|ui| {
            ui.vertical(160.0, |ui| {
                let cover = if matches!(st.cover_action, CoverAction::Remove) { None } else { st.preview_tex };
                match cover {
                    Some(img) => {
                        if ui.image(img, vec2(146.0, 146.0), Corner::Radius(12.0)).clicked {
                            acts.push(TagAct::PickCover);
                        }
                    }
                    None => {
                        let r = ui.allocate_response(vec2(146.0, 146.0), Sense::Click);
                        let (sc, fill) = (ui.surface.secondary_color(), ui.surface.fill_color());
                        let mut p = ui.painter();
                        p.fill(r.rect, Corner::Radius(12.0), fill);
                        p.icon(r.rect.center(), 40.0, Icon::Photo, sc);
                        if r.clicked {
                            acts.push(TagAct::PickCover);
                        }
                    }
                }
                if ui.button("Choose image").clicked() {
                    acts.push(TagAct::PickCover);
                }
                if ui.button("Remove cover").clicked() {
                    st.cover_action = CoverAction::Remove;
                }
            });
            ui.vertical(ui.available_width(), |ui| {
                if is_track {
                    field(ui, "Title", &mut st.title);
                    field(ui, "Artist", &mut st.artist);
                }
                field(ui, "Album", &mut st.album);
                field(ui, "Album artist", &mut st.album_artist);
            });
        });
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 14.0) / 2.0;
            ui.vertical(half, |ui| {
                field(ui, "Genre", &mut st.genre);
                if is_track {
                    field(ui, "Composer", &mut st.composer);
                }
            });
            ui.vertical(half, |ui| {
                field(ui, "Year", &mut st.year);
                if is_track {
                    field(ui, "Track #", &mut st.track_num);
                }
            });
        });
        if is_track {
            ui.horizontal(|ui| {
                let half = (ui.available_width() - 14.0) / 2.0;
                ui.vertical(half, |ui| field(ui, "Disc #", &mut st.disc_num));
                ui.vertical(half, |ui| field(ui, "Comment", &mut st.comment));
            });
            if is_chaptered {
                ui.caption("Chapter titles are saved into the .m4b file using ffmpeg (no re-encoding).");
            }
        } else {
            ui.checkbox(&mut st.number_tracks_seq, "Number tracks sequentially (1, 2, 3...) across album files");
        }
        if !st.error.is_empty() {
            ui.strong(&st.error.clone());
        }
        ui.horizontal(|ui| {
            if ui.add(Button::new("Save").prominent()).clicked() {
                let num = |s: &str, what: &str| -> Result<Option<u32>, String> {
                    if s.trim().is_empty() {
                        Ok(None)
                    } else {
                        s.trim().parse::<u32>().map(Some).map_err(|_| what.to_string())
                    }
                };
                match (
                    num(&st.year, "Year must be a valid number (e.g. 2024)."),
                    num(&st.disc_num, "Disc # must be a valid number."),
                    num(&st.track_num, "Track # must be a valid number."),
                ) {
                    (Ok(year), Ok(disc_num), Ok(track_num)) => acts.push(TagAct::Save(TagSaveRequest {
                        scope: scope.clone(),
                        title: st.title.clone(),
                        artist: st.artist.clone(),
                        album: st.album.clone(),
                        album_artist: st.album_artist.clone(),
                        genre: st.genre.clone(),
                        year,
                        track_num,
                        disc_num,
                        composer: st.composer.clone(),
                        comment: st.comment.clone(),
                        number_tracks_seq: st.number_tracks_seq,
                        cover_action: st.cover_action.clone(),
                    })),
                    (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => st.error = e,
                }
            }
            if ui.button("Cancel").clicked() {
                st.open = false;
            }
        });
    });
    st.open = st.open && open;
    acts
}
