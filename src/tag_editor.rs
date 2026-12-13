//! Metadata and embedded cover art: editor state plus the lofty / ffmpeg write path (no UI here).
use rust_glass::prelude::ImageId;
use lofty::{
    config::WriteOptions,
    picture::{Picture, PictureType},
    prelude::*,
    tag::{ItemKey, Tag},
};
use std::{
    collections::HashSet,
    io::Cursor,
    path::{Path, PathBuf},
};

#[derive(Clone, PartialEq)]
pub enum EditScope {
    Album {
        entry_id: String,
    },
    Track {
        entry_id: String,
        track_idx: usize,
        is_chaptered: bool,
    },
}

#[derive(Clone)]
pub enum CoverAction {
    Unchanged,
    Replace(Vec<u8>),
    Remove,
}

pub struct TagEditorState {
    pub open: bool,
    pub scope: Option<EditScope>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: String,
    pub track_num: String,
    pub disc_num: String,
    pub composer: String,
    pub comment: String,
    pub number_tracks_seq: bool,
    pub cover_action: CoverAction,
    pub preview_tex: Option<ImageId>,
    /// True when `preview_tex` was created by the editor (a picked image) and must be freed.
    pub preview_owned: bool,
    pub error: String,
}

impl Default for TagEditorState {
    fn default() -> Self {
        Self {
            open: false,
            scope: None,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            album_artist: String::new(),
            genre: String::new(),
            year: String::new(),
            track_num: String::new(),
            disc_num: String::new(),
            composer: String::new(),
            comment: String::new(),
            number_tracks_seq: false,
            cover_action: CoverAction::Unchanged,
            preview_tex: None,
            preview_owned: false,
            error: String::new(),
        }
    }
}

impl TagEditorState {
    pub fn open_album(
        &mut self,
        entry_id: String,
        album: String,
        album_artist: String,
        genre: String,
        year: Option<u32>,
        cover: Option<ImageId>,
    ) {
        self.open = true;
        self.scope = Some(EditScope::Album { entry_id });
        self.title.clear();
        self.artist.clear();
        self.album = album;
        self.album_artist = album_artist;
        self.genre = genre;
        self.year = year.map_or_else(String::new, |y| y.to_string());
        self.track_num.clear();
        self.disc_num.clear();
        self.composer.clear();
        self.comment.clear();
        self.number_tracks_seq = false;
        self.cover_action = CoverAction::Unchanged;
        self.preview_tex = cover;
        self.preview_owned = false;
        self.error.clear();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn open_track(
        &mut self,
        entry_id: String,
        track_idx: usize,
        is_chaptered: bool,
        title: String,
        artist: String,
        album: String,
        album_artist: String,
        genre: String,
        year: Option<u32>,
        track_num: Option<u32>,
        disc_num: Option<u32>,
        composer: String,
        comment: String,
        cover: Option<ImageId>,
    ) {
        self.open = true;
        self.scope = Some(EditScope::Track {
            entry_id,
            track_idx,
            is_chaptered,
        });
        self.title = title;
        self.artist = artist;
        self.album = album;
        self.album_artist = album_artist;
        self.genre = genre;
        self.year = year.map_or_else(String::new, |y| y.to_string());
        self.track_num = track_num.map_or_else(String::new, |n| n.to_string());
        self.disc_num = disc_num.map_or_else(String::new, |n| n.to_string());
        self.composer = composer;
        self.comment = comment;
        self.number_tracks_seq = false;
        self.cover_action = CoverAction::Unchanged;
        self.preview_tex = cover;
        self.preview_owned = false;
        self.error.clear();
    }
}

pub struct TagSaveRequest {
    pub scope: EditScope,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub genre: String,
    pub year: Option<u32>,
    pub track_num: Option<u32>,
    pub disc_num: Option<u32>,
    pub composer: String,
    pub comment: String,
    pub number_tracks_seq: bool,
    pub cover_action: CoverAction,
}

/// Reads existing track number, disc number, composer, and comment from an audio file.
pub fn read_extended_tags(path: &Path) -> (Option<u32>, Option<u32>, String, String) {
    let Ok(tf) = lofty::read_from_path(path) else {
        return (None, None, String::new(), String::new());
    };
    let Some(tag) = tf.primary_tag().or_else(|| tf.first_tag()) else {
        return (None, None, String::new(), String::new());
    };
    let track_num = tag.track();
    let disc_num = tag.disk();
    let composer = tag
        .get_string(&ItemKey::Composer)
        .unwrap_or("")
        .to_string();
    let comment = tag.comment().map(|s| s.into_owned()).unwrap_or_default();
    (track_num, disc_num, composer, comment)
}

fn escape_ffmeta(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '=' | ';' | '#' | '\n' => {
                out.push('\\');
                out.push(c);
            }
            '\r' => {}
            _ => out.push(c),
        }
    }
    out
}

/// Losslessly rewrites the chapter table inside an `.m4b`/`.m4a` file using `ffmpeg`.
pub fn write_m4b_chapters(path: &Path, chapters: &[(f32, f32, String)]) -> Result<(), String> {
    if chapters.is_empty() {
        return Ok(());
    }

    let mut meta = String::from(";FFMETADATA1\n");
    for (start, end, title) in chapters {
        let start_ms = (start.max(0.0) * 1000.0).round() as u64;
        let end_ms = ((end.max(*start) * 1000.0).round() as u64).max(start_ms + 1);
        meta.push_str("\n[CHAPTER]\nTIMEBASE=1/1000\n");
        meta.push_str(&format!("START={start_ms}\nEND={end_ms}\n"));
        meta.push_str(&format!("title={}\n", escape_ffmeta(title)));
    }

    let meta_path = std::env::temp_dir().join("narrator_chapters.ffmeta");
    std::fs::write(&meta_path, &meta)
        .map_err(|e| format!("Failed to write chapter metadata file: {e}"))?;

    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("m4b");
    let tmp_out = path.with_extension(format!("narrator_tmp.{ext}"));
    let mut cmd = std::process::Command::new("ffmpeg");
    cmd.args(["-y", "-i"])
        .arg(path)
        .arg("-i")
        .arg(&meta_path)
        .args([
            "-map",
            "0:a",
            "-map",
            "0:v?",
            "-map_metadata",
            "0",
            "-map_chapters",
            "1",
            "-c",
            "copy",
            "-movflags",
            "+faststart",
        ])
        .arg(&tmp_out);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    let output = cmd.output();
    let _ = std::fs::remove_file(&meta_path);

    let output = match output {
        Ok(o) => o,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_out);
            return Err(format!(
                "Could not run ffmpeg (make sure ffmpeg is installed and in PATH): {e}"
            ));
        }
    };

    if !output.status.success() {
        let _ = std::fs::remove_file(&tmp_out);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last_line = stderr.lines().last().unwrap_or("unknown ffmpeg error");
        return Err(format!("ffmpeg failed to update chapters: {last_line}"));
    }

    std::fs::rename(&tmp_out, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_out);
        format!("Failed to replace .m4b file: {e}")
    })
}

/// Writes the requested metadata fields and optional cover art to a single audio file.
pub fn write_tags_to_file_with_seq(
    path: &Path,
    req: &TagSaveRequest,
    seq_track_num: Option<u32>,
) -> Result<(), String> {
    let mut tagged_file =
        lofty::read_from_path(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;

    if tagged_file.primary_tag().is_none() {
        let tag_type = tagged_file.primary_tag_type();
        tagged_file.insert_tag(Tag::new(tag_type));
    }

    let tag = tagged_file
        .primary_tag_mut()
        .ok_or_else(|| format!("Unsupported tag container for {}", path.display()))?;

    if let EditScope::Track { is_chaptered, .. } = &req.scope {
        if !is_chaptered {
            if req.title.trim().is_empty() {
                tag.remove_title();
            } else {
                tag.set_title(req.title.trim().to_string());
            }
        }
        if req.artist.trim().is_empty() {
            tag.remove_artist();
        } else {
            tag.set_artist(req.artist.trim().to_string());
        }
    }

    if req.album.trim().is_empty() {
        tag.remove_album();
    } else {
        tag.set_album(req.album.trim().to_string());
    }

    if req.album_artist.trim().is_empty() {
        tag.remove_key(&ItemKey::AlbumArtist);
    } else {
        tag.insert_text(ItemKey::AlbumArtist, req.album_artist.trim().to_string());
    }

    if req.genre.trim().is_empty() {
        tag.remove_genre();
    } else {
        tag.set_genre(req.genre.trim().to_string());
    }

    match req.year {
        Some(y) => tag.set_year(y),
        None => tag.remove_year(),
    }

    if let Some(tn) = seq_track_num.or(req.track_num) {
        tag.set_track(tn);
    }

    if let Some(dn) = req.disc_num {
        tag.set_disk(dn);
    }

    if req.composer.trim().is_empty() {
        if matches!(req.scope, EditScope::Track { .. }) {
          tag.remove_key(&ItemKey::Composer);
        }
    } else {
        tag.insert_text(ItemKey::Composer, req.composer.trim().to_string());
    }

    if req.comment.trim().is_empty() {
        if matches!(req.scope, EditScope::Track { .. }) {
           tag.remove_comment();
       }
    } else {
        tag.set_comment(req.comment.trim().to_string());
    }

    match &req.cover_action {
        CoverAction::Unchanged => {}
        CoverAction::Remove => {
            while !tag.pictures().is_empty() {
                tag.remove_picture(0);
            }
        }
        CoverAction::Replace(bytes) => {
            let mut cursor = Cursor::new(bytes);
            let mut pic = Picture::from_reader(&mut cursor)
                .map_err(|e| format!("Invalid cover image: {e}"))?;
            pic.set_pic_type(PictureType::CoverFront);
            tag.remove_picture_type(PictureType::CoverFront);
            tag.push_picture(pic);
        }
    }

    tag.save_to_path(path, WriteOptions::default())
        .map_err(|e| format!("Failed to save {}: {e}", path.display()))
}

/// Deduplicates paths and writes tags to each unique file (optionally numbering tracks 1..N).
pub fn write_tags_batch(paths: &[PathBuf], req: &TagSaveRequest) -> Result<(), String> {
    let mut seen = HashSet::new();
    let mut idx = 1u32;
    for p in paths {
        if seen.insert(p.clone()) {
            let seq = if req.number_tracks_seq {
                let cur = idx;
                idx += 1;
                Some(cur)
            } else {
                None
            };
            write_tags_to_file_with_seq(p, req, seq)?;
        }
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;

    /// 0.1 s of silence as a mono 8 kHz 16-bit WAV: the smallest real audio file lofty can tag.
    fn write_wav(path: &Path) {
        let data = 1600u32;
        let mut b: Vec<u8> = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + data).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(8000u32.to_le_bytes());
        b.extend(16000u32.to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend(data.to_le_bytes());
        b.extend(vec![0u8; data as usize]);
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn writes_tags_and_reads_them_back() {
        let dir = std::env::temp_dir().join(format!("narrator-tag-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("t.wav");
        write_wav(&file);

        let req = TagSaveRequest {
            scope: EditScope::Track { entry_id: "e".into(), track_idx: 0, is_chaptered: false },
            title: "Chapter One".into(),
            artist: "An Author".into(),
            album: "A Book".into(),
            album_artist: "An Author".into(),
            genre: "Audiobook".into(),
            year: Some(1999),
            track_num: Some(3),
            disc_num: Some(1),
            composer: "A Composer".into(),
            comment: "Nice".into(),
            number_tracks_seq: false,
            cover_action: CoverAction::Unchanged,
        };
        write_tags_batch(&[file.clone()], &req).expect("tags should be written");

        let tf = lofty::read_from_path(&file).unwrap();
        let tag = tf.primary_tag().or_else(|| tf.first_tag()).expect("a tag should exist");
        assert_eq!(tag.title().as_deref(), Some("Chapter One"));
        assert_eq!(tag.artist().as_deref(), Some("An Author"));
        assert_eq!(tag.album().as_deref(), Some("A Book"));
        let (track, disc, composer, comment) = read_extended_tags(&file);
        assert_eq!((track, disc), (Some(3), Some(1)));
        assert_eq!((composer.as_str(), comment.as_str()), ("A Composer", "Nice"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
