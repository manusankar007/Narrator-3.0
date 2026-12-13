//! Equalizer window: a draggable 10-band curve, presets, and custom presets.
use crate::equalizer::{BAND_LABELS, EqConfig, EqPreset, PRESETS};
use rust_glass::{
    prelude::*,
    text::TextStyle,
};

const RANGE: f32 = 12.0;

#[derive(Default)]
pub struct EqUi {
    pub open: bool,
    drag: Option<usize>,
    new_name: String,
}

/// Catmull-Rom interpolation, so the curve passes smoothly through every band's handle.
fn catmull_rom(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f32) -> Vec2 {
    let (t2, t3) = (t * t, t * t * t);
    let f = |a: f32, b: f32, c: f32, d: f32| {
        0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3)
    };
    vec2(f(p0.x, p1.x, p2.x, p3.x), f(p0.y, p1.y, p2.y, p3.y))
}

/// Draws the window. Returns true when the settings changed and should be pushed to the audio thread.
pub fn show(ctx: &mut Context, st: &mut EqUi, cfg: &mut EqConfig, acc: Color) -> bool {
    let mut changed = false;
    let mut open = st.open;
    modal(ctx, Id::new("equalizer"), &mut open, 660.0, |ui| {
        ui.heading("Equalizer");
        if ui.toggle(&mut cfg.enabled, "Enabled").changed {
            changed = true;
        }

        // Presets: built-in first, then the user's own.
        let mut all: Vec<(String, [f32; 10])> = PRESETS.iter().map(|(n, g)| (n.to_string(), *g)).collect();
        all.extend(cfg.custom_presets.iter().map(|p| (p.name.clone(), p.gains)));
        for row in all.chunks(5) {
            ui.horizontal(|ui| {
                for (name, gains) in row {
                    let b = if *name == cfg.active_profile { Button::new(name).prominent() } else { Button::new(name) };
                    if ui.add(b).clicked() {
                        cfg.active_profile = name.clone();
                        cfg.gains = *gains;
                        changed = true;
                    }
                }
            });
        }
        ui.space(6.0);

        // The curve.
        let w = ui.available_width();
        let h = 230.0;
        let r = ui.allocate_response(vec2(w, h), Sense::Click);
        let plot = rect(r.rect.min.x + 40.0, r.rect.min.y + 14.0, w - 64.0, h - 44.0);
        let bx = |i: usize| plot.min.x + plot.width() * (i as f32 + 0.5) / 10.0;
        let gy = |g: f32| plot.center().y - g / RANGE * plot.height() / 2.0;

        let nearest = |x: f32| (0..10).min_by(|&a, &b| (bx(a) - x).abs().total_cmp(&(bx(b) - x).abs())).unwrap_or(0);
        if let Some(pt) = r.pointer {
            if r.pressed {
                st.drag = Some(nearest(pt.x));
            }
            if r.double_clicked {
                let i = nearest(pt.x);
                cfg.gains[i] = 0.0;
                cfg.active_profile = "Custom".into();
                st.drag = None;
                changed = true;
            } else if let (true, Some(i)) = (r.held, st.drag) {
                let g = ((plot.center().y - pt.y) / (plot.height() / 2.0) * RANGE).clamp(-RANGE, RANGE);
                let g = (g * 10.0).round() / 10.0;
                if (g - cfg.gains[i]).abs() > 0.001 {
                    cfg.gains[i] = g;
                    cfg.active_profile = "Custom".into();
                    changed = true;
                }
            }
        }
        if !r.held {
            st.drag = None;
        }

        let small = TextStyle::new(11.5);
        let db_labels: Vec<_> = [12.0f32, 6.0, 0.0, -6.0, -12.0].iter().map(|&g| (g, ui.layout_text(&if g == 0.0 { "0".to_string() } else { format!("{g:+.0}") }, &small))).collect();
        let band_labels: Vec<_> = BAND_LABELS.iter().map(|l| ui.layout_text(l, &small)).collect();
        let (tc, sc) = (ui.surface.text_color(), ui.surface.secondary_color());
        let enabled = cfg.enabled;
        let curve_color = if enabled { acc } else { sc };

        let mut p = ui.painter();
        for (g, l) in &db_labels {
            let y = gy(*g);
            p.line(vec2(plot.min.x, y), vec2(plot.max.x, y), if *g == 0.0 { 1.5 } else { 1.0 }, tc.alpha(if *g == 0.0 { 0.30 } else { 0.10 }));
            p.text(vec2(r.rect.min.x + 4.0, y - l.size.y / 2.0), l, sc);
        }
        for (i, l) in band_labels.iter().enumerate() {
            p.line(vec2(bx(i), plot.min.y), vec2(bx(i), plot.max.y), 1.0, tc.alpha(0.06));
            p.text(vec2(bx(i) - l.size.x / 2.0, plot.max.y + 8.0), l, sc);
        }
        let pts: Vec<Vec2> = (0..10).map(|i| vec2(bx(i), gy(cfg.gains[i]))).collect();
        let at = |i: isize| pts[i.clamp(0, 9) as usize];
        let mut prev = pts[0];
        for seg in 0..9isize {
            for k in 1..=14 {
                let q = catmull_rom(at(seg - 1), at(seg), at(seg + 1), at(seg + 2), k as f32 / 14.0);
                p.line(prev, q, 3.0, curve_color);
                prev = q;
            }
        }
        for (i, pt) in pts.iter().enumerate() {
            let big = st.drag == Some(i);
            let rad = if big { 9.0 } else { 7.0 };
            p.fill(rect(pt.x - rad - 2.0, pt.y - rad - 2.0, 2.0 * rad + 4.0, 2.0 * rad + 4.0), Corner::Radius(rad + 2.0), Color::BLACK.alpha(0.35));
            p.fill(rect(pt.x - rad, pt.y - rad, 2.0 * rad, 2.0 * rad), Corner::Radius(rad), curve_color);
        }
        let hint = match st.drag {
            Some(i) => format!("{} Hz   {:+.1} dB", BAND_LABELS[i], cfg.gains[i]),
            None => "Drag a point to shape the sound. Double-click a point to reset it.".to_string(),
        };
        ui.caption(&hint);

        // Save / delete custom presets.
        ui.space(4.0);
        ui.horizontal(|ui| {
            ui.text_edit(&mut st.new_name, "New preset name");
            if ui.add(Button::new("Save preset").prominent()).clicked() {
                let name = st.new_name.trim().to_string();
                let builtin = PRESETS.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name));
                if !name.is_empty() && !builtin && !name.eq_ignore_ascii_case("custom") {
                    match cfg.custom_presets.iter_mut().find(|p| p.name == name) {
                        Some(p) => p.gains = cfg.gains,
                        None => cfg.custom_presets.push(EqPreset { name: name.clone(), gains: cfg.gains }),
                    }
                    cfg.active_profile = name;
                    st.new_name.clear();
                    changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            if let Some(i) = cfg.custom_presets.iter().position(|p| p.name == cfg.active_profile) {
                if ui.button("Delete this preset").clicked() {
                    cfg.custom_presets.remove(i);
                    cfg.active_profile = "Custom".into();
                    changed = true;
                }
            }
            if ui.button("Reset").clicked() {
                cfg.gains = [0.0; 10];
                cfg.active_profile = "Flat".into();
                changed = true;
            }
            if ui.button("Close").clicked() {
                st.open = false;
            }
        });
    });
    st.open = st.open && open;
    changed
}
