//! Small drawing helpers shared by the pages.
use rust_glass::{prelude::*, text::{TextLayout, TextStyle}};
use std::rc::Rc;

/// Shortens `text` with an ellipsis so it fits `w` points.
pub fn ellipsize(ui: &mut Ui, text: &str, style: &TextStyle, w: f32) -> Rc<TextLayout> {
    let full = ui.layout_text(text, style);
    if full.size.x <= w {
        return full;
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let s: String = chars[..mid].iter().collect::<String>() + "…";
        if ui.layout_text(&s, style).size.x <= w { lo = mid } else { hi = mid - 1 }
    }
    let s: String = chars[..lo].iter().collect::<String>().trim_end().to_string() + "…";
    ui.layout_text(&s, style)
}

/// Floating player bar height and the outer margin, shared so pages can scroll content under it.
pub const BAR_H: f32 = 124.0;
pub const MARGIN: f32 = 14.0;

/// One line of text centered in the available width, shortened if it doesn't fit.
pub fn centered_text(ui: &mut Ui, text: &str, style: &TextStyle, color: Color) {
    let w = ui.available_width();
    let l = ellipsize(ui, text, style, w);
    let r = ui.allocate_response(vec2(w, l.size.y), Sense::Hover);
    ui.painter().text(vec2(r.rect.center().x - l.size.x / 2.0, r.rect.min.y), &l, color);
}

/// The app icon, embedded so the binary is self-contained.
const ICON_256: &[u8] = include_bytes!("../assets/icon-256.png");
const ICON_128: &[u8] = include_bytes!("../assets/icon-128.png");

fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

/// Window and task bar icon (Windows and X11).
pub fn window_icon() -> Option<rust_glass::WindowIcon> {
    let (width, height, rgba) = decode(ICON_256)?;
    Some(rust_glass::WindowIcon { width, height, rgba })
}

/// Uploads the logo texture for in-app use.
pub fn upload_logo(ctx: &mut Context) -> Option<ImageId> {
    let (w, h, rgba) = decode(ICON_128)?;
    Some(ctx.add_image(w, h, rgba))
}
