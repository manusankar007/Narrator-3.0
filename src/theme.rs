//! Theme presets mapped onto rust-glass: `ctx.theme` for the widgets, plus a painted backdrop.
//! The four presets and their accents are unchanged from the egui build; the hand-rolled
//! glass frames, specular line and font setup are gone because rust-glass does glass natively.
use rust_glass::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum ThemePreset {
    #[default]
    SlateNight,
    AmoledObsidian,
    WarmPaper,
    CrispFrost,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 4] = [
        ThemePreset::AmoledObsidian,
        ThemePreset::SlateNight,
        ThemePreset::WarmPaper,
        ThemePreset::CrispFrost,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::AmoledObsidian => "AMOLED Obsidian",
            ThemePreset::SlateNight => "Slate Night",
            ThemePreset::WarmPaper => "Warm Paper",
            ThemePreset::CrispFrost => "Crisp Frost",
        }
    }

    pub fn is_dark(self) -> bool {
        matches!(self, ThemePreset::AmoledObsidian | ThemePreset::SlateNight)
    }

    pub fn is_amoled(self) -> bool {
        matches!(self, ThemePreset::AmoledObsidian)
    }

    pub fn default_accent(self) -> [u8; 3] {
        match self {
            ThemePreset::AmoledObsidian => [232, 168, 73],
            ThemePreset::SlateNight => [129, 140, 248],
            ThemePreset::WarmPaper => [196, 93, 62],
            ThemePreset::CrispFrost => [59, 110, 245],
        }
    }
    /// RGB colors for the OS window title bar: (background, title text, outer border).
    pub fn title_bar_rgb(self) -> ([u8; 3], [u8; 3], [u8; 3]) {
        match self {
            ThemePreset::AmoledObsidian => ([0, 0, 0], [240, 240, 245], [32, 32, 38]),
            ThemePreset::SlateNight => ([15, 23, 42], [241, 245, 249], [40, 52, 74]),
            ThemePreset::WarmPaper => ([245, 241, 232], [28, 25, 23], [218, 210, 196]),
            ThemePreset::CrispFrost => ([241, 244, 249], [20, 24, 34], [208, 216, 230]),
        }
    }
    /// Solid base color under the (optional) blurred cover wallpaper.
    fn base(self) -> Color {
        match self {
            ThemePreset::AmoledObsidian => Color::BLACK,
            ThemePreset::SlateNight => rgb8(15, 23, 42),
            ThemePreset::WarmPaper => rgb8(245, 241, 232),
            ThemePreset::CrispFrost => rgb8(241, 244, 249),
        }
    }

    /// Second gradient stop used when there is no cover to show.
    fn base_to(self) -> Color {
        match self {
            ThemePreset::AmoledObsidian => Color::BLACK,
            ThemePreset::SlateNight => rgb8(30, 41, 59),
            ThemePreset::WarmPaper => rgb8(232, 224, 208),
            ThemePreset::CrispFrost => rgb8(222, 230, 244),
        }
    }

    /// How strongly the cover shows through (the old scrim, inverted).
    fn wallpaper_strength(self) -> f32 {
        match self {
            ThemePreset::AmoledObsidian => 0.0,
            ThemePreset::SlateNight => 0.30,
            ThemePreset::WarmPaper => 0.22,
            ThemePreset::CrispFrost => 0.20,
        }
    }
}

pub const ACCENT_SWATCHES: [(&str, [u8; 3]); 5] = [
    ("Warm Gold", [232, 168, 73]),
    ("Cobalt", [79, 125, 243]),
    ("Emerald", [52, 179, 126]),
    ("Rose", [224, 90, 109]),
    ("Lavender", [155, 123, 247]),
];

pub fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color::rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

pub fn accent_color(a: [u8; 3]) -> Color {
    rgb8(a[0], a[1], a[2])
}

/// Black or near-white text, whichever reads on `bg`.
pub fn contrast_text(bg: Color) -> Color {
    let lum = 0.299 * bg.r * 255.0 + 0.587 * bg.g * 255.0 + 0.114 * bg.b * 255.0;
    if lum > 148.0 { rgb8(20, 21, 28) } else { Color::WHITE }
}

/// Keeps an extracted cover color readable on the active dark or light surface.
pub fn clamp_accent_for_theme(rgb: [u8; 3], dark: bool) -> [u8; 3] {
    let (mut r, mut g, mut b) = (rgb[0] as f32, rgb[1] as f32, rgb[2] as f32);
    let lum = 0.299 * r + 0.587 * g + 0.114 * b;
    if dark && lum < 105.0 {
        let boost = (115.0 / lum.max(20.0)).min(2.6);
        r = (r * boost + 25.0).min(245.0);
        g = (g * boost + 25.0).min(245.0);
        b = (b * boost + 25.0).min(245.0);
        let lifted = 0.299 * r + 0.587 * g + 0.114 * b;
        if lifted < 105.0 {
            let d = 105.0 - lifted;
            r = (r + d).min(245.0);
            g = (g + d).min(245.0);
            b = (b + d).min(245.0);
        }
    } else if !dark && lum > 165.0 {
        let scale = 135.0 / lum;
        r *= scale;
        g *= scale;
        b *= scale;
    }
    [r as u8, g as u8, b as u8]
}

/// Pushes the preset and accent into `ctx.theme`. Cheap; call it only when either changes.
pub fn apply_theme(ctx: &mut Context, preset: ThemePreset, accent: [u8; 3]) {
    let t = &mut ctx.theme;
    t.dark = preset.is_dark();
    t.accent = accent_color(accent);
    t.body_size = 15.0;
    // Rough equivalents of the old glass_fill alphas: AMOLED is nearly opaque, paper/frost clearer.
    t.glass_tint = match preset {
        ThemePreset::AmoledObsidian => 0.8,
        ThemePreset::SlateNight => 0.45,
        ThemePreset::WarmPaper => 0.35,
        ThemePreset::CrispFrost => 0.30,
    };
    t.increase_contrast = preset.is_amoled();
}

/// Paints the window backdrop: base color, then the cover (when present) at low strength.
/// Extends 64pt past the window so glass at the border has something to bend.
pub fn paint_backdrop(ctx: &mut Context, cover: Option<ImageId>, preset: ThemePreset) {
    let area = ctx.screen.expand(64.0);
    let (base, to) = (preset.base(), preset.base_to());
    let mut bg = ctx.background();
    bg.gradient(area, 0.0, base, to, vec2(0.3, 1.0));
    if let (Some(img), false) = (cover, preset.is_amoled()) {
        // Cover-fit: crop the texture's UV rect so it fills the area without stretching is done
        // by the caller via `cover_uv`; here the whole image is used (covers are near-square
        // and heavily blurred, so the distortion is invisible).
        let whole = rect(0.0, 0.0, 1.0, 1.0);
        bg.image(area, 0.0, img, whole, Color::WHITE.alpha(preset.wallpaper_strength()));
    }
}
