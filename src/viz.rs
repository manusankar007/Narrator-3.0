//! Visualizer state: FFT of the audio tap, smoothed bands and bass, and an adaptive-resolution
//! software renderer (see `shader.rs`). The FFT and band mapping are unchanged from the egui build.
use crate::shader::{self, BANDS, Params};
use crate::tap::{AudioTap, FFT_SIZE};
use rust_glass::prelude::*;
use std::{f32::consts::PI, time::Instant};

pub const MODES: [&str; 6] = ["Audio Orb", "Cyber Terrain", "Warp Tunnel", "Spectrum Halo", "Gyroid Lattice", "Frequency Starfield"];
pub const SHORT: [&str; 6] = ["Orb", "Terrain", "Tunnel", "Halo", "Gyroid", "Stars"];

/// Longest a frame may take to render before the resolution is lowered.
const BUDGET_MS: f32 = 8.0;
const MIN_H: f32 = 48.0;
const MAX_H: f32 = 200.0;

/// In-place radix-2 Cooley-Tukey FFT (N must be a power of 2).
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
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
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

pub struct Visualizer {
    pub mode: usize,
    bands: [f32; BANDS],
    hann: [f32; FFT_SIZE],
    bass: f32,
    time: f32,
    surface: Option<ImageId>,
    render_h: f32,
    ms_avg: f32,
    threads: usize,
    /// Demo/test mode: bands and time stay exactly as set.
    frozen: bool,
}

impl Visualizer {
    pub fn new() -> Self {
        let hann = std::array::from_fn(|i| {
            0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_SIZE - 1) as f32).cos())
        });
        Self {
            mode: 0,
            bands: [0.0; BANDS],
            hann,
            bass: 0.0,
            time: 0.0,
            surface: None,
            render_h: 120.0,
            ms_avg: 0.0,
            threads: std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 4)),
            frozen: false,
        }
    }

    pub fn mode_name(&self) -> &'static str {
        MODES[self.mode.min(MODES.len() - 1)]
    }

    /// Step to the next (+1) or previous (-1) visualization, wrapping around.
    pub fn step_mode(&mut self, delta: i32) {
        self.mode = (self.mode as i32 + delta).rem_euclid(MODES.len() as i32) as usize;
    }

    /// Current render height in pixels (it adapts to keep frames within budget).
    pub fn render_height(&self) -> f32 {
        self.render_h.clamp(MIN_H, MAX_H)
    }

    /// Milliseconds the last frames took to render (smoothed).
    pub fn render_ms(&self) -> f32 {
        self.ms_avg
    }

    /// Advances time and updates the bands from the audio tap; bands fall off when paused.
    pub fn update(&mut self, tap: &AudioTap, playing: bool, dt: f32) {
        if self.frozen {
            return;
        }
        self.time += dt;
        if !playing {
            for b in &mut self.bands {
                *b *= 0.88;
            }
            self.bass *= 0.88;
            return;
        }

        let mut re = [0.0_f32; FFT_SIZE];
        let mut im = [0.0_f32; FFT_SIZE];
        tap.snapshot(&mut re);

        // Apply Hann window
        for i in 0..FFT_SIZE {
           re[i] *= self.hann[i];
        }
        fft_in_place(&mut re, &mut im);

        let half = FFT_SIZE / 2;
        for b in 0..BANDS {
            let f0 = (b as f32 / BANDS as f32).powf(2.1);
            let f1 = ((b + 1) as f32 / BANDS as f32).powf(2.1);
            // Skip bin 0 (DC): it carries no music and used to fill the lowest bass bands.
            let i0 = 1 + (f0 * (half - 1) as f32) as usize;
            let i1 = (1 + (f1 * (half - 1) as f32) as usize).max(i0 + 1).min(half);
            let mut sum = 0.0_f32;
            for i in i0..i1 {
                sum += (re[i] * re[i] + im[i] * im[i]).sqrt();
            }
            let mag = (sum / (i1 - i0) as f32) / (FFT_SIZE as f32 * 0.08);
            let target = mag.clamp(0.0, 1.5);
            self.bands[b] = self.bands[b] * 0.72 + target * 0.28;
        }

        let bass_target = (self.bands[0] + self.bands[1] + self.bands[2]) / 3.0;
        self.bass = self.bass * 0.75 + bass_target * 0.25;
    }

    /// Fixed values for screenshots and tests.
    #[doc(hidden)]
    pub fn set_demo(&mut self, bands: [f32; BANDS], bass: f32, time: f32) {
        self.bands = bands;
        self.bass = bass;
        self.time = time;
        self.frozen = true;
    }

    pub fn bands(&self) -> &[f32; BANDS] {
        &self.bands
    }

    /// Renders one frame for a surface of `w` x `h` points and returns the image to draw.
    /// The previous frame's image is freed. The render size adapts to the time frames take.
    pub fn frame(&mut self, ctx: &mut Context, w: f32, h: f32, accent: [u8; 3]) -> Option<ImageId> {
        if w < 8.0 || h < 8.0 {
            return self.surface;
        }
        let aspect = (w / h).clamp(0.25, 4.0);
        let rh = self.render_h.clamp(MIN_H, MAX_H.min(h).max(MIN_H));
        let rw = (rh * aspect).round().clamp(16.0, 960.0);
        let q = Params {
            time: self.time,
            accent: [accent[0] as f32 / 255.0, accent[1] as f32 / 255.0, accent[2] as f32 / 255.0],
            bass: self.bass,
            bands: self.bands,
        };
        let t0 = Instant::now();
        let px = shader::render(self.mode, rw as usize, rh as usize, &q, self.threads);
        let ms = t0.elapsed().as_secs_f32() * 1000.0;
        self.ms_avg = if self.ms_avg == 0.0 { ms } else { self.ms_avg * 0.8 + ms * 0.2 };
        // Aim for the budget: back off quickly when slow, creep up when there is headroom.
        if self.ms_avg > BUDGET_MS {
            self.render_h = (self.render_h * 0.92).max(MIN_H);
        } else if self.ms_avg < BUDGET_MS * 0.5 {
            self.render_h = (self.render_h * 1.04).min(MAX_H);
        }
        let id = ctx.add_image(rw as u32, rh as u32, px);
        if let Some(old) = self.surface.replace(id) {
            ctx.remove_image(old);
        }
        self.surface
    }

    /// Frees the surface texture when the visualizer is not on screen.
    pub fn release(&mut self, ctx: &mut Context) {
        if let Some(id) = self.surface.take() {
            ctx.remove_image(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone_tap(freq: f32) -> std::sync::Arc<AudioTap> {
        let tap = AudioTap::new();
        let samples: Vec<f32> = (0..FFT_SIZE).map(|i| (2.0 * PI * freq * i as f32 / 44100.0).sin() * 0.6).collect();
        for chunk in samples.chunks(256) {
            tap.push_chunk(chunk);
        }
        tap
    }

    fn loudest_band(v: &Visualizer) -> usize {
        (0..BANDS).max_by(|&a, &b| v.bands()[a].total_cmp(&v.bands()[b])).unwrap()
    }

    #[test]
    fn a_tone_lights_the_band_its_frequency_falls_in() {
        // bin = f / (44100 / 1024); band = 32 * (bin / 511) ^ (1 / 2.1)
        for (freq, lo, hi) in [(200.0, 3, 6), (1000.0, 6, 9), (5000.0, 14, 18)] {
            let mut v = Visualizer::new();
            let tap = tone_tap(freq);
            for _ in 0..40 {
                v.update(&tap, true, 0.016);
            }
            let b = loudest_band(&v);
            assert!((lo..=hi).contains(&b), "{freq} Hz lit band {b}, expected {lo}..={hi}");
        }
    }

    #[test]
    fn bands_fall_off_when_paused() {
        let mut v = Visualizer::new();
        let tap = tone_tap(1000.0);
        for _ in 0..40 {
            v.update(&tap, true, 0.016);
        }
        let before = v.bands()[loudest_band(&v)];
        for _ in 0..30 {
            v.update(&tap, false, 0.016);
        }
        assert!(v.bands()[loudest_band(&v)] < before * 0.1);
    }

    #[test]
    fn mode_stepping_wraps_both_ways() {
        let mut v = Visualizer::new();
        v.step_mode(-1);
        assert_eq!(v.mode, 5);
        v.step_mode(1);
        assert_eq!(v.mode, 0);
    }
}
