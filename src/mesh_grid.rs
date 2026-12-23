//! Native-resolution 3D Mesh Grid visualizer with 16 distinct variants (inspired by vizz.fm).
//! Draws crisp projected wireframe triangles directly at full window resolution via rust-glass.
//! Only advances time and FFT while audio is actively playing; stays completely static when paused.
use crate::tap::{AudioTap, FFT_SIZE};
use rust_glass::prelude::*;
use std::f32::consts::PI;

pub const BANDS: usize = 32;
const HISTORY_LEN: usize = 32;
const STAR_COUNT: usize = 200;

#[derive(Clone, Copy)]
pub struct MeshVariant {
    pub id: usize,
    pub name: &'static str,
    pub cols: usize,
    pub rows: usize,
    pub circle_shape: bool,
    pub bend: f32,
    pub sphere_wrap: f32,
    pub spiral: f32,
    pub wave_height: f32,
    pub wave_speed: f32,
    pub wave_complexity: f32,
    pub jagged: f32,
    pub radial_mix: f32,
    pub waterfall: f32,
    pub stack_rows: usize,
    pub stack_opacity: f32,
    pub echo_streaks: bool,
    pub show_dots: bool,
    pub fov_scale: f32,
    pub cam_dist: f32,
    pub cam_height: f32,
    pub pitch: f32,
    pub auto_orbit: f32,
    pub c_left: [f32; 3],
    pub c_mid: [f32; 3],
    pub c_right: [f32; 3],
}

pub const MESH_VARIANTS: [MeshVariant; 16] = [
    MeshVariant { id: 1, name: "Horizon", cols: 48, rows: 22, circle_shape: false, bend: 0.0, sphere_wrap: 0.0, spiral: 0.0, wave_height: 0.9, wave_speed: 1.8, wave_complexity: 1.0, jagged: 0.1, radial_mix: 0.15, waterfall: 0.3, stack_rows: 1, stack_opacity: 0.0, echo_streaks: false, show_dots: false, fov_scale: 1.15, cam_dist: 6.2, cam_height: 2.0, pitch: 0.32, auto_orbit: 0.0, c_left: [0.32, 0.45, 1.0], c_mid: [0.55, 0.85, 1.0], c_right: [0.65, 0.38, 1.0] },
    MeshVariant { id: 2, name: "Sunset", cols: 48, rows: 22, circle_shape: false, bend: 0.18, sphere_wrap: 0.0, spiral: 0.0, wave_height: 1.05, wave_speed: 2.0, wave_complexity: 1.15, jagged: 0.15, radial_mix: 0.25, waterfall: 0.35, stack_rows: 2, stack_opacity: 0.14, echo_streaks: false, show_dots: false, fov_scale: 1.12, cam_dist: 6.0, cam_height: 1.7, pitch: 0.26, auto_orbit: 0.0, c_left: [1.0, 0.24, 0.56], c_mid: [1.0, 0.65, 0.32], c_right: [1.0, 0.86, 0.38] },
    MeshVariant { id: 3, name: "Ocean", cols: 52, rows: 22, circle_shape: false, bend: -0.08, sphere_wrap: 0.0, spiral: 0.0, wave_height: 1.0, wave_speed: 2.2, wave_complexity: 1.55, jagged: 0.05, radial_mix: 0.1, waterfall: 0.4, stack_rows: 1, stack_opacity: 0.0, echo_streaks: true, show_dots: false, fov_scale: 1.18, cam_dist: 6.4, cam_height: 1.85, pitch: 0.28, auto_orbit: 0.0, c_left: [0.08, 0.55, 0.95], c_mid: [0.28, 0.95, 0.92], c_right: [0.16, 0.92, 0.68] },
    MeshVariant { id: 4, name: "Neon Pulse", cols: 48, rows: 22, circle_shape: false, bend: 0.25, sphere_wrap: 0.0, spiral: 0.0, wave_height: 1.35, wave_speed: 2.8, wave_complexity: 1.3, jagged: 0.45, radial_mix: 0.4, waterfall: 0.2, stack_rows: 1, stack_opacity: 0.0, echo_streaks: true, show_dots: true, fov_scale: 1.15, cam_dist: 6.2, cam_height: 1.9, pitch: 0.30, auto_orbit: 0.08, c_left: [0.75, 0.18, 1.0], c_mid: [0.95, 0.45, 1.0], c_right: [0.30, 1.0, 0.55] },
    MeshVariant { id: 5, name: "Ripple Disc", cols: 52, rows: 22, circle_shape: true, bend: 0.0, sphere_wrap: 0.0, spiral: 0.0, wave_height: 1.0, wave_speed: 2.2, wave_complexity: 1.1, jagged: 0.1, radial_mix: 0.95, waterfall: 0.25, stack_rows: 1, stack_opacity: 0.0, echo_streaks: false, show_dots: false, fov_scale: 1.22, cam_dist: 5.6, cam_height: 1.55, pitch: 0.28, auto_orbit: 0.10, c_left: [0.24, 0.58, 1.0], c_mid: [0.86, 0.96, 1.0], c_right: [0.42, 0.88, 1.0] },
    MeshVariant { id: 6, name: "Valley", cols: 48, rows: 24, circle_shape: false, bend: 0.82, sphere_wrap: 0.0, spiral: 0.0, wave_height: 1.2, wave_speed: 2.4, wave_complexity: 1.25, jagged: 0.25, radial_mix: 0.2, waterfall: 0.6, stack_rows: 1, stack_opacity: 0.0, echo_streaks: true, show_dots: false, fov_scale: 1.10, cam_dist: 5.9, cam_height: 1.5, pitch: 0.18, auto_orbit: 0.0, c_left: [1.0, 0.36, 0.24], c_mid: [1.0, 0.78, 0.32], c_right: [0.92, 0.22, 0.68] },
    MeshVariant { id: 7, name: "Arch", cols: 48, rows: 22, circle_shape: false, bend: -0.75, sphere_wrap: 0.0, spiral: 0.0, wave_height: 1.1, wave_speed: 2.0, wave_complexity: 1.2, jagged: 0.15, radial_mix: 0.35, waterfall: 0.3, stack_rows: 2, stack_opacity: 0.12, echo_streaks: false, show_dots: false, fov_scale: 1.15, cam_dist: 6.2, cam_height: 0.9, pitch: 0.12, auto_orbit: 0.06, c_left: [0.10, 0.88, 0.62], c_mid: [0.55, 1.0, 0.95], c_right: [0.25, 0.62, 1.0] },
    MeshVariant { id: 8, name: "Sphere", cols: 40, rows: 22, circle_shape: false, bend: 0.0, sphere_wrap: 0.96, spiral: 0.0, wave_height: 0.58, wave_speed: 1.9, wave_complexity: 1.2, jagged: 0.2, radial_mix: 0.55, waterfall: 0.1, stack_rows: 1, stack_opacity: 0.0, echo_streaks: true, show_dots: true, fov_scale: 1.35, cam_dist: 4.9, cam_height: 0.35, pitch: 0.10, auto_orbit: 0.28, c_left: [0.92, 0.28, 0.88], c_mid: [0.95, 0.88, 1.0], c_right: [0.32, 0.82, 1.0] },
    MeshVariant { id: 9, name: "Tornado", cols: 50, rows: 22, circle_shape: true, bend: 0.1, sphere_wrap: 0.0, spiral: 0.85, wave_height: 1.2, wave_speed: 2.7, wave_complexity: 1.4, jagged: 0.2, radial_mix: 0.8, waterfall: 0.3, stack_rows: 3, stack_opacity: 0.10, echo_streaks: true, show_dots: false, fov_scale: 1.18, cam_dist: 5.5, cam_height: 1.6, pitch: 0.30, auto_orbit: 0.22, c_left: [1.0, 0.20, 0.72], c_mid: [0.76, 0.64, 1.0], c_right: [0.18, 0.95, 0.88] },
    MeshVariant { id: 10, name: "Crystal", cols: 44, rows: 20, circle_shape: true, bend: 0.15, sphere_wrap: 0.0, spiral: 0.0, wave_height: 1.35, wave_speed: 1.9, wave_complexity: 1.7, jagged: 0.85, radial_mix: 0.6, waterfall: 0.15, stack_rows: 1, stack_opacity: 0.0, echo_streaks: false, show_dots: true, fov_scale: 1.20, cam_dist: 5.6, cam_height: 1.5, pitch: 0.27, auto_orbit: 0.12, c_left: [0.55, 0.75, 1.0], c_mid: [0.96, 0.99, 1.0], c_right: [0.45, 0.92, 0.98] },
    MeshVariant { id: 11, name: "Twin Decks", cols: 48, rows: 20, circle_shape: false, bend: 0.0, sphere_wrap: 0.0, spiral: 0.0, wave_height: 1.05, wave_speed: 2.3, wave_complexity: 1.1, jagged: 0.12, radial_mix: 0.3, waterfall: 0.35, stack_rows: 2, stack_opacity: 0.58, echo_streaks: false, show_dots: false, fov_scale: 1.15, cam_dist: 6.2, cam_height: 0.0, pitch: 0.06, auto_orbit: 0.0, c_left: [0.22, 0.85, 1.0], c_mid: [0.98, 0.94, 0.86], c_right: [1.0, 0.68, 0.25] },
    MeshVariant { id: 12, name: "Solar Flare", cols: 50, rows: 22, circle_shape: true, bend: 0.05, sphere_wrap: 0.12, spiral: 0.2, wave_height: 1.3, wave_speed: 2.6, wave_complexity: 1.35, jagged: 0.3, radial_mix: 0.95, waterfall: 0.25, stack_rows: 3, stack_opacity: 0.12, echo_streaks: true, show_dots: true, fov_scale: 1.20, cam_dist: 5.4, cam_height: 1.45, pitch: 0.24, auto_orbit: 0.14, c_left: [1.0, 0.25, 0.38], c_mid: [1.0, 0.88, 0.52], c_right: [1.0, 0.45, 0.18] },
    // Variant #13: matches user's vizz.fm Mesh Grid Variant #13 preset
    MeshVariant { id: 13, name: "Halo Disc", cols: 60, rows: 24, circle_shape: true, bend: 0.0, sphere_wrap: 0.0, spiral: 0.0, wave_height: 1.1, wave_speed: 2.5, wave_complexity: 1.0, jagged: 0.15, radial_mix: 0.50, waterfall: 0.35, stack_rows: 3, stack_opacity: 0.14, echo_streaks: true, show_dots: false, fov_scale: 1.28, cam_dist: 5.1, cam_height: 1.12, pitch: 0.21, auto_orbit: 0.0, c_left: [0.96, 0.24, 0.86], c_mid: [0.92, 0.97, 1.0], c_right: [0.38, 0.72, 1.0] },
    MeshVariant { id: 14, name: "Ribbon Wave", cols: 56, rows: 14, circle_shape: false, bend: 0.28, sphere_wrap: 0.0, spiral: 0.18, wave_height: 1.15, wave_speed: 2.3, wave_complexity: 1.45, jagged: 0.1, radial_mix: 0.25, waterfall: 0.45, stack_rows: 1, stack_opacity: 0.0, echo_streaks: true, show_dots: false, fov_scale: 1.20, cam_dist: 5.6, cam_height: 1.25, pitch: 0.22, auto_orbit: 0.16, c_left: [1.0, 0.42, 0.68], c_mid: [0.84, 0.74, 1.0], c_right: [0.45, 0.85, 1.0] },
    MeshVariant { id: 15, name: "Hyper Matrix", cols: 54, rows: 26, circle_shape: false, bend: 0.0, sphere_wrap: 0.0, spiral: 0.0, wave_height: 1.25, wave_speed: 2.6, wave_complexity: 1.15, jagged: 0.2, radial_mix: 0.1, waterfall: 0.85, stack_rows: 1, stack_opacity: 0.0, echo_streaks: true, show_dots: false, fov_scale: 1.12, cam_dist: 6.1, cam_height: 2.1, pitch: 0.34, auto_orbit: 0.0, c_left: [0.12, 1.0, 0.58], c_mid: [0.48, 1.0, 0.90], c_right: [0.18, 0.72, 1.0] },
    MeshVariant { id: 16, name: "Prism", cols: 54, rows: 24, circle_shape: true, bend: 0.08, sphere_wrap: 0.18, spiral: 0.35, wave_height: 1.2, wave_speed: 2.4, wave_complexity: 1.25, jagged: 0.22, radial_mix: 0.72, waterfall: 0.3, stack_rows: 3, stack_opacity: 0.15, echo_streaks: true, show_dots: true, fov_scale: 1.24, cam_dist: 5.3, cam_height: 1.25, pitch: 0.23, auto_orbit: 0.20, c_left: [1.0, 0.28, 0.58], c_mid: [0.32, 0.98, 0.78], c_right: [0.55, 0.42, 1.0] },
];

pub struct Star {
    x: f32,
    y: f32,
    size: f32,
    phase: f32,
    speed: f32,
}

fn build_stars() -> Vec<Star> {
    let mut seed: u64 = 1337;
    let mut next = || -> f32 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 40) as f32) / ((1u32 << 24) as f32)
    };
    (0..STAR_COUNT)
        .map(|_| Star {
            x: next() * 2.0 - 1.0,
            y: next() * 2.0 - 1.0,
            size: 0.8 + next() * 1.6,
            phase: next() * 2.0 * PI,
            speed: 0.7 + next() * 1.8,
        })
        .collect()
}

fn fft_in_place(re: &mut [f32; FFT_SIZE], im: &mut [f32; FFT_SIZE]) {
    let n = FFT_SIZE;
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        let (wlen_im, wlen_re) = ang.sin_cos();
        for i in (0..n).step_by(len) {
            let (mut w_re, mut w_im) = (1.0_f32, 0.0_f32);
            for k in 0..(len / 2) {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + len / 2] * w_re - im[i + k + len / 2] * w_im;
                let v_im = re[i + k + len / 2] * w_im + im[i + k + len / 2] * w_re;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + len / 2] = u_re - v_re;
                im[i + k + len / 2] = u_im - v_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
            }
        }
        len <<= 1;
    }
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn mesh_color(v: &MeshVariant, u: f32, z_norm: f32, h_boost: f32, alpha: f32) -> Color {
    let t = ((u + 1.0) * 0.5).clamp(0.0, 1.0);
    let base = if t < 0.5 { mix3(v.c_left, v.c_mid, t * 2.0) } else { mix3(v.c_mid, v.c_right, (t - 0.5) * 2.0) };
    let lift = (h_boost * 0.42 + (0.38 - z_norm.abs()).max(0.0) * 0.25).clamp(0.0, 0.65);
    Color::rgba(
        (base[0] + (1.0 - base[0]) * lift).clamp(0.0, 1.0),
        (base[1] + (1.0 - base[1]) * lift).clamp(0.0, 1.0),
        (base[2] + (1.0 - base[2]) * lift).clamp(0.0, 1.0),
        alpha.clamp(0.0, 1.0),
    )
}

pub struct MeshGrid {
    pub variant: usize,
    bands: [f32; BANDS],
    history: [[f32; BANDS]; HISTORY_LEN],
    history_head: usize,
    history_accum: f32,
    bass: f32,
    flux: f32,
    prev_energy: f32,
    time: f32,
    hann: [f32; FFT_SIZE],
    stars: Vec<Star>,
}

impl MeshGrid {
    pub fn new() -> Self {
        let hann = std::array::from_fn(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_SIZE - 1) as f32).cos()));
        Self {
            variant: 12, // Default: #13 Halo Disc
            bands: [0.0; BANDS],
            history: [[0.0; BANDS]; HISTORY_LEN],
            history_head: 0,
            history_accum: 0.0,
            bass: 0.0,
            flux: 0.0,
            prev_energy: 0.0,
            time: 0.0,
            hann,
            stars: build_stars(),
        }
    }

    pub fn current(&self) -> &'static MeshVariant {
        &MESH_VARIANTS[self.variant.min(MESH_VARIANTS.len() - 1)]
    }

    pub fn step(&mut self, delta: i32) {
        self.variant = (self.variant as i32 + delta).rem_euclid(MESH_VARIANTS.len() as i32) as usize;
    }

    /// Advances ONLY when `playing` is true; stays completely static when paused.
    pub fn update(&mut self, tap: &AudioTap, playing: bool, dt: f32) {
        if !playing {
            return;
        }
        self.time += dt;
        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];
        tap.snapshot(&mut re);
        for i in 0..FFT_SIZE {
            re[i] *= self.hann[i];
        }
        fft_in_place(&mut re, &mut im);

        let half = FFT_SIZE / 2;
        let mut energy = 0.0f32;
        for b in 0..BANDS {
            let f0 = (b as f32 / BANDS as f32).powf(2.0);
            let f1 = ((b + 1) as f32 / BANDS as f32).powf(2.0);
            let i0 = 1 + (f0 * (half - 1) as f32) as usize;
            let i1 = (1 + (f1 * (half - 1) as f32) as usize).max(i0 + 1).min(half);
            let mut sum = 0.0f32;
            for i in i0..i1 {
                sum += (re[i] * re[i] + im[i] * im[i]).sqrt();
            }
            let mag = (sum / (i1 - i0) as f32) / (FFT_SIZE as f32 * 0.028);
            let target = mag.max(0.0).sqrt().clamp(0.0, 1.5);
            self.bands[b] = self.bands[b] * 0.62 + target * 0.38;
            energy += self.bands[b];
        }
        let bass_t = (self.bands[0] + self.bands[1] + self.bands[2]) / 3.0;
        self.bass = self.bass * 0.68 + bass_t * 0.32;
        let norm_e = energy / BANDS as f32;
        let onset = (norm_e - self.prev_energy).max(0.0) * 6.0;
        self.flux = (self.flux * 0.80 + onset * 0.20).clamp(0.0, 1.5);
        self.prev_energy = norm_e;

        self.history_accum += dt;
        if self.history_accum >= 0.045 {
            self.history_accum = 0.0;
            self.history_head = (self.history_head + HISTORY_LEN - 1) % HISTORY_LEN;
            self.history[self.history_head] = self.bands;
        }
    }

    fn sample_spec(&self, t: f32, depth_norm: f32, radial_mix: f32, waterfall: f32) -> f32 {
        let row_off = ((depth_norm * (HISTORY_LEN - 1) as f32 * waterfall) as usize).min(HISTORY_LEN - 1);
        let src = &self.history[(self.history_head + row_off) % HISTORY_LEN];
        let idx = t.clamp(0.0, 1.0) * (BANDS - 1) as f32;
        let i0 = idx.floor() as usize;
        let i1 = (i0 + 1).min(BANDS - 1);
        let f = idx - i0 as f32;
        let hv = src[i0] * (1.0 - f) + src[i1] * f;
        let lv = self.bands[i0] * (1.0 - f) + self.bands[i1] * f;
        lv * (1.0 - waterfall * 0.65) + hv * (waterfall * 0.65) + self.flux * radial_mix * 0.08
    }

    pub fn draw(&self, ui: &mut Ui, bounds: Rect, playing: bool) {
        let v = self.current();
        let mut p = ui.painter();
        p.fill(bounds, Corner::Radius(16.0), Color::rgb(0.024, 0.027, 0.043));

        let (w, h) = (bounds.width(), bounds.height());
        let (cx, cy) = (bounds.center().x, bounds.center().y);
        let min_dim = w.min(h);
        let t = self.time;

        // 1. Starfield with optional radial Echo Trails
        for s in &self.stars {
            let sx = cx + s.x * w * 0.49;
            let sy = cy + s.y * h * 0.49;
            if !bounds.contains(vec2(sx, sy)) {
                continue;
            }
            let tw = if playing { (0.45 + 0.55 * (t * s.speed + s.phase).sin()).clamp(0.15, 1.0) } else { 0.55 };
            let alpha = (tw * (0.35 + self.bass * 0.4)).min(0.9);
            if v.echo_streaks {
                let (dx, dy) = (sx - cx, sy - cy);
                let sc = 0.03 + self.bass * 0.035;
                p.line(vec2(sx - dx * sc, sy - dy * sc), vec2(sx, sy), (s.size * 0.55).max(0.8), Color::WHITE.alpha(alpha * 0.55));
            }
            p.fill(rect(sx - s.size * 0.5, sy - s.size * 0.5, s.size, s.size), Corner::Radius(s.size * 0.5), Color::WHITE.alpha(alpha));
        }

        // 2. Build 3D mesh vertices
        let (cols, rows) = (v.cols, v.rows);
        let count = (cols + 1) * (rows + 1);
        let mut vx = vec![0.0f32; count];
        let mut vy = vec![0.0f32; count];
        let mut vz = vec![0.0f32; count];
        let mut vu = vec![0.0f32; count];
        let mut vh = vec![0.0f32; count];
        let mut valid = vec![false; count];

        let (sin_o, cos_o) = (t * v.auto_orbit).sin_cos();
        let (sin_p, cos_p) = v.pitch.sin_cos();
        let (half_w, half_d) = (3.8f32, 2.6f32);

        for r in 0..=rows {
            let v_norm = r as f32 / rows as f32;
            let z_base = (v_norm * 2.0 - 1.0) * half_d;
            for c in 0..=cols {
                let u_norm = c as f32 / cols as f32;
                let x_base = (u_norm * 2.0 - 1.0) * half_w;
                let idx = r * (cols + 1) + c;
                let (nx, nz) = (x_base / half_w, z_base / half_d);
                let dist = (nx * nx + nz * nz).sqrt();
                if v.circle_shape && dist > 1.02 {
                    continue;
                }
                valid[idx] = true;

                let angle = nz.atan2(nx);
                let rt = dist.clamp(0.0, 1.0);
                let st = (rt + (angle / (2.0 * PI)) * v.spiral).rem_euclid(1.0);
                let spec_t = nx.abs() * (1.0 - v.radial_mix) + if v.spiral > 0.01 { st } else { rt } * v.radial_mix;
                let spec = self.sample_spec(spec_t, v_norm, v.radial_mix, v.waterfall);

                let wf = v.wave_complexity * 1.4;
                let w1 = (x_base * wf + t * v.wave_speed).sin() * (z_base * wf * 0.9 - t * v.wave_speed * 0.65).cos();
                let jag = (x_base * 4.5 - z_base * 3.8 + t * 1.7).sin() * v.jagged * 0.45;
                let rim = if v.circle_shape { (1.0 - dist * dist * 0.35).max(0.15) } else { 1.0 };
                let disp = (w1 * 0.22 + jag + spec * 0.85) * v.wave_height * rim;

                let (mut px, py, mut pz) = (x_base, 0.0f32, z_base);
                let py = if v.sphere_wrap > 0.01 {
                    let theta = (u_norm * 2.0 - 1.0) * PI;
                    let phi = (v_norm - 0.5) * PI * 0.92;
                    let rad = 1.65 + disp * 0.42;
                    let (sx, sy, sz) = (rad * phi.cos() * theta.sin(), rad * phi.sin(), rad * phi.cos() * theta.cos());
                    let s = v.sphere_wrap;
                    px = px * (1.0 - s) + sx * s;
                    pz = pz * (1.0 - s) + sz * s;
                    let _ = py;
                    disp * (1.0 - s) + sy * s
                } else {
                    disp + nx * nx * v.bend * 1.4
                };
                vx[idx] = px * cos_o - pz * sin_o;
                vy[idx] = py;
                vz[idx] = px * sin_o + pz * cos_o;
                vu[idx] = nx;
                vh[idx] = (spec + (disp * 0.4).max(0.0)).clamp(0.0, 1.4);
            }
        }

        // 3. Draw stacked layers at full native window resolution
        let layers: Vec<(f32, f32)> = match v.stack_rows {
            3 => vec![(2.25, v.stack_opacity), (-2.25, v.stack_opacity), (0.0, 1.0)],
            2 => vec![(1.55, v.stack_opacity), (-0.95, 1.0)],
            _ => vec![(0.0, 1.0)],
        };

        let mut sx = vec![0.0f32; count];
        let mut sy = vec![0.0f32; count];
        let mut vis = vec![false; count];
        let stroke = 1.15f32;

        for (y_off, l_alpha) in layers {
            let is_main = l_alpha >= 0.9;
            for i in 0..count {
                if !valid[i] {
                    vis[i] = false;
                    continue;
                }
                let wx = vx[i];
                let wy = vy[i] + y_off - v.cam_height;
                let wz = vz[i];
                let ry = wy * cos_p - wz * sin_p;
                let rz = wy * sin_p + wz * cos_p + v.cam_dist;
                if rz <= 0.35 {
                    vis[i] = false;
                    continue;
                }
                let sc = (min_dim * v.fov_scale * 0.56) / rz;
                let px = cx + wx * sc;
                let py = cy - ry * sc;
                sx[i] = px;
                sy[i] = py;
                vis[i] = px >= bounds.min.x - 16.0 && px <= bounds.max.x + 16.0 && py >= bounds.min.y - 16.0 && py <= bounds.max.y + 16.0;
            }
            let la = if is_main { 0.92 } else { l_alpha };
            for r in 0..=rows {
                let zn = (r as f32 / rows as f32) * 2.0 - 1.0;
                for c in 0..=cols {
                    let i = r * (cols + 1) + c;
                    if !vis[i] {
                        continue;
                    }
                    let col = mesh_color(v, vu[i], zn, vh[i], la);
                    let a = vec2(sx[i], sy[i]);
                    if !bounds.contains(a) {
                        continue;
                    }
                    if c < cols && vis[i + 1] {
                        let b = vec2(sx[i + 1], sy[i + 1]);
                        if bounds.contains(b) {
                            p.line(a, b, stroke, col);
                        }
                    }
                    if r < rows && vis[i + cols + 1] {
                        let b = vec2(sx[i + cols + 1], sy[i + cols + 1]);
                        if bounds.contains(b) {
                            p.line(a, b, stroke, col);
                        }
                    }
                    if c < cols && r < rows && vis[i + cols + 2] {
                        let b = vec2(sx[i + cols + 2], sy[i + cols + 2]);
                        if bounds.contains(b) {
                            p.line(a, b, stroke * 0.85, col.alpha(la * 0.72));
                        }
                    }
                    if is_main && v.show_dots && vh[i] > 0.32 && (c + r) % 2 == 0 {
                        let d = 2.6 + vh[i] * 2.4;
                        p.fill(rect(a.x - d * 0.5, a.y - d * 0.5, d, d), Corner::Radius(d * 0.5), col.alpha(0.88));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paused_update_keeps_time_static() {
        let mut g = MeshGrid::new();
        let tap = AudioTap::new();
        let t0 = g.time;
        g.update(&tap, false, 0.016);
        assert_eq!(g.time, t0);
    }

    #[test]
    fn has_sixteen_variants_defaulting_to_13() {
        assert_eq!(MESH_VARIANTS.len(), 16);
        assert_eq!(MESH_VARIANTS[MeshGrid::new().variant].id, 13);
    }

    #[test]
    fn variant_stepping_wraps() {
        let mut g = MeshGrid::new();
        g.variant = 0;
        g.step(-1);
        assert_eq!(g.variant, 15);
        g.step(1);
        assert_eq!(g.variant, 0);
    }
}
