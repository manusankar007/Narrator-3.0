//! CPU port of the egui build's GLSL visualizer shader (six raymarched / procedural modes).
//!
//! rust-glass has no custom GPU pass, so the fragment shader is evaluated per pixel here, in
//! parallel across rows, and the result is uploaded as an image. Every function mirrors the GLSL it
//! came from; `fwidth` (not available per pixel) is replaced by its analytic value in the tunnel.
use std::f32::consts::PI;

pub const BANDS: usize = 32;

#[derive(Clone, Copy)]
pub struct Params {
    pub time: f32,
    pub accent: [f32; 3],
    pub bass: f32,
    pub bands: [f32; BANDS],
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct V3 {
    x: f32,
    y: f32,
    z: f32,
}

const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl std::ops::Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl std::ops::Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl std::ops::Mul<f32> for V3 {
    type Output = V3;
    fn mul(self, s: f32) -> V3 {
        v3(self.x * s, self.y * s, self.z * s)
    }
}
impl std::ops::Mul<V3> for V3 {
    type Output = V3;
    fn mul(self, o: V3) -> V3 {
        v3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
}
impl std::ops::Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}

impl V3 {
    fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    fn length(self) -> f32 {
        self.dot(self).sqrt()
    }
    fn normalize(self) -> V3 {
        self * (1.0 / self.length().max(1e-12))
    }
    fn splat(s: f32) -> V3 {
        v3(s, s, s)
    }
}

fn mix3(a: V3, b: V3, t: f32) -> V3 {
    a * (1.0 - t) + b * t
}
fn mixf(a: f32, b: f32, t: f32) -> f32 {
    a * (1.0 - t) + b * t
}
fn fract(x: f32) -> f32 {
    x - x.floor()
}
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    // Same formula as GLSL; works with reversed edges (e0 > e1) too.
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy)]
struct Rot {
    s: f32,
    c: f32,
}
impl Rot {
    fn new(a: f32) -> Self {
        let (s, c) = a.sin_cos();
        Self { s, c }
    }
    #[inline]
    fn apply(self, x: f32, y: f32) -> (f32, f32) {
        (self.c * x - self.s * y, self.s * x + self.c * y)
    }
}

#[derive(Clone, Copy)]
struct FrameRots {
    orb_xz: Rot, orb_xy: Rot,
    gyr_xz: Rot, gyr_xy: Rot,
    tun: Rot, halo: Rot, star: Rot,
}
impl FrameRots {
    fn new(q: &Params) -> Self {
        Self {
            orb_xz: Rot::new(q.time * 0.35),
            orb_xy: Rot::new(q.time * 0.22),
            gyr_xz: Rot::new(q.time * 0.22),
            gyr_xy: Rot::new(q.time * 0.14),
            tun: Rot::new(q.time * 0.18 + q.bass * 0.25),
            halo: Rot::new(q.time * 0.14),
            star: Rot::new(q.time * 0.06),
        }
    }
}

fn sample_band(b: &[f32; BANDS], t: f32) -> f32 {
    let idx = t.clamp(0.0, 1.0) * 31.0;
    let i0 = idx.floor() as usize;
    let i1 = (i0 + 1).min(31);
    mixf(b[i0], b[i1], fract(idx))
}

// ---- Mode 0: pulsing orb ----
fn map_orb(mut p: V3, q: &Params, rots: &FrameRots) -> f32 {
    let (x, z) = rots.orb_xz.apply(p.x, p.z);
    p.x = x;
    p.z = z;
    let (x, y) = rots.orb_xy.apply(p.x, p.y);
    p.x = x;
    p.y = y;
    let r = 1.05 + q.bass * 0.35;
    let lat = p.y.atan2((p.x * p.x + p.z * p.z).sqrt()) / PI + 0.5;
    let lon = p.z.atan2(p.x) / (2.0 * PI) + 0.5;
    let band = sample_band(&q.bands, lat);
    let ripple = (p.x * 5.0 + q.time * 2.0).sin() * (p.y * 5.0 - q.time * 1.5).cos() * (0.08 + band * 0.28);
    let spikes = (lon * 2.0 * PI * 6.0).sin() * (lat * 18.0).cos() * band * 0.18;
    p.length() - (r + ripple + spikes)
}

fn normal(p: V3, e: f32, f: impl Fn(V3) -> f32) -> V3 {
    let k0 = v3(1.0, -1.0, -1.0);
    let k1 = v3(-1.0, -1.0, 1.0);
    let k2 = v3(-1.0, 1.0, -1.0);
    let k3 = v3(1.0, 1.0, 1.0);
    (k0 * f(p + k0 * e) + k1 * f(p + k1 * e) + k2 * f(p + k2 * e) + k3 * f(p + k3 * e))
    .normalize()
}

fn render_orb(uv: (f32, f32), q: &Params, rots: &FrameRots) -> V3 {
    let acc = v3(q.accent[0], q.accent[1], q.accent[2]);
    let bg = v3(0.03, 0.035, 0.055);
    let ro = v3(0.0, 0.0, 6.0);
    let rd = v3(uv.0, uv.1, -1.6).normalize();
    let proj = -ro.dot(rd);
    let d_ray = (ro.dot(ro) - proj * proj).max(0.0).sqrt();
    if d_ray > 2.35 {
        let approx_glow = 0.32 / (d_ray - (1.05 + q.bass * 0.35) + 0.25).max(0.1);
        return bg + acc * (approx_glow * (0.045 + q.bass * 0.04));
    }
    let (mut t, mut glow, mut hit) = ((proj - 2.35).max(0.0), 0.0f32, false);
    for _ in 0..32 {
        let p = ro + rd * t;
        let d = map_orb(p, q, rots);
        glow += 0.015 / (d.abs() + 0.045);
        if d < 0.012 {
            hit = true;
            break;
        }
        if t > 9.0 {
            break;
        }
        t += d * 0.85;
    }
    let mut col = bg + acc * (glow * (0.045 + q.bass * 0.04));
    if hit {
        let p = ro + rd * t;
        let n = normal(p, 0.003, |v| map_orb(v, q, rots));
        let fresnel = (1.0 - n.dot(-rd).max(0.0)).powf(3.0);
        let diff = n.dot(v3(0.6, 0.8, 0.5).normalize()).max(0.15);
        let base = mix3(v3(0.08, 0.09, 0.14), acc, 0.45 + fresnel * 0.55);
        col = base * diff + acc * (fresnel * (1.2 + q.bass * 0.8));
    }
    col
}

// ---- Mode 1: terrain ----
fn map_terrain(p: V3, q: &Params) -> f32 {
    let z_scroll = p.z - q.time * 2.4;
    let band = sample_band(&q.bands, p.x.abs() * 0.14);
    let wave = (z_scroll * 1.2 + p.x * 0.6).sin() * 0.25 + band * 1.45;
    p.y + 1.15 - wave
}

fn render_terrain(uv: (f32, f32), q: &Params) -> V3 {
    let acc = v3(q.accent[0], q.accent[1], q.accent[2]);
    let ro = v3(0.0, 0.85 + q.bass * 0.15, 0.0);
    let rd = v3(uv.0, uv.1 - 0.18, -1.35).normalize();
    let sky = mix3(v3(0.02, 0.025, 0.045), acc * 0.22, (1.0 - (uv.1 + 0.05).abs() * 3.2).clamp(0.0, 1.0));
    if rd.y > 0.18 {
        return sky;
    }
    let (mut t, mut hit) = (0.0f32, false);
    for _ in 0..32 {
        let d = map_terrain(ro + rd * t, q);
        if d < 0.02 {
            hit = true;
            break;
        }
        if t > 24.0 {
            break;
        }
        t += d * 0.72;
    }
    if !hit {
        return sky;
    }
    let p = ro + rd * t;
    let (gx, gz) = (p.x * 1.4, p.z * 1.4);
    let w = 0.025 + 0.01 * t;
    let g = ((fract(gx - 0.5) - 0.5).abs() / w, (fract(gz - 0.5) - 0.5).abs() / w);
    let line = 1.0 - g.0.min(g.1).min(1.0);
    let fog = (-t * 0.11).exp();
    let band = sample_band(&q.bands, p.x.abs() * 0.14);
    let grid_col = acc * ((0.65 + band * 1.4) * line);
    let floor_col = v3(0.04, 0.045, 0.07) + grid_col;
    mix3(sky, floor_col, fog)
}

// ---- Mode 2: warp tunnel ----
fn render_tunnel(uv: (f32, f32), q: &Params, rots: &FrameRots, pix: f32) -> V3 {
    let acc = v3(q.accent[0], q.accent[1], q.accent[2]);
    let speed = 3.2 + q.bass * 3.5;
    let z_travel = q.time * speed;
    let (px, py) = rots.tun.apply(uv.0, uv.1);
    let r = (px * px + py * py).sqrt() + 0.0001;
    let angle = py.atan2(px);
    let norm_angle = fract(angle / (2.0 * PI) + 0.5);
    let band = sample_band(&q.bands, norm_angle);

    let depth = 1.6 / r + z_travel;
    let ring_coord = fract(depth * 0.35) - 0.5;
    // fwidth(depth * 0.35): the screen-space gradient of 0.56 / r, evaluated analytically.
    let fw = 0.56 * (uv.0.abs() + uv.1.abs()) / (r * r * r) * pix;
    let ring_dist = ring_coord.abs() / fw.max(0.001);
    let ring_glow = (-ring_dist * 0.45).exp() * (0.4 + band * 1.35 + q.bass * 0.5);

    let spokes = (0.5 + 0.5 * (angle * 16.0 + q.time * 0.8).cos()).powf(10.0) * (0.15 + band * 0.7);
    let fog = (1.0 - (-r * 2.2).exp()).clamp(0.0, 1.0);
    let core = (-r * 5.5).exp() * (0.4 + q.bass * 0.9);

    let bg = v3(0.02, 0.024, 0.04);
    let secondary = mix3(acc, v3(0.75, 0.85, 1.0), 0.35);
    bg + acc * (ring_glow * fog) + secondary * (spokes * fog * 0.65) + acc * core
}

// ---- Mode 3: spectrum halo ----
fn render_halo(uv: (f32, f32), q: &Params, rots: &FrameRots) -> V3 {
    let acc = v3(q.accent[0], q.accent[1], q.accent[2]);
    let (px, py) = rots.halo.apply(uv.0, uv.1);
    let r = (px * px + py * py).sqrt();
    let theta = py.atan2(px);
    let norm_angle = (fract(theta / (2.0 * PI) + 0.5) * 2.0 - 1.0).abs();
    let band = sample_band(&q.bands, norm_angle);

    let base_radius = 0.34 + q.bass * 0.045;
    let bar_len = 0.025 + band * 0.24;
    let segs = 64.0;
    let cell = fract(theta * segs / (2.0 * PI)) - 0.5;
    let angular_mask = smoothstep(0.42, 0.12, cell.abs());

    let inner_edge = smoothstep(base_radius - 0.015, base_radius + 0.004, r);
    let outer_edge = smoothstep(base_radius + bar_len + 0.008, base_radius + bar_len - 0.004, r);
    let bar_mask = inner_edge * outer_edge * angular_mask;

    let ring_dist = (r - base_radius).abs();
    let inner_ring = (-ring_dist * 95.0).exp() * (0.55 + q.bass * 0.65);
    let outer_bloom = (-(r - (base_radius + bar_len)).max(0.0) * 14.0).exp() * band * 0.45;
    let inner_glow = (-(base_radius - r).max(0.0) * 10.0).exp() * (0.12 + q.bass * 0.35);

    let bg = v3(0.022, 0.026, 0.044);
    let highlight = mix3(acc, v3(1.0, 0.96, 0.9), 0.45);
    bg + acc * inner_ring
        + mix3(acc, highlight, (band * 0.8).clamp(0.0, 1.0)) * (bar_mask * 1.45)
        + acc * (outer_bloom + inner_glow)
}

// ---- Mode 4: gyroid lattice ----
fn map_gyroid(mut p: V3, q: &Params, rots: &FrameRots) -> f32 {
    let (x, z) = rots.gyr_xz.apply(p.x, p.z);
    p.x = x;
    p.z = z;
    let (x, y) = rots.gyr_xy.apply(p.x, p.y);
    p.x = x;
    p.y = y;
    let warp = 1.0 + q.bass * 0.22;
    let k = 2.1 * warp;
    let (qx, qy, qz) = (p.x * k, p.y * k, p.z * k);
    // dot(sin(q), cos(q.yzx))
    let g = qx.sin() * qy.cos() + qy.sin() * qz.cos() + qz.sin() * qx.cos();
    let thickness = 0.12 + q.bass * 0.08 + sample_band(&q.bands, 0.5) * 0.06;
    (g.abs() - thickness) / 2.4
}

fn render_gyroid(uv: (f32, f32), q: &Params, rots: &FrameRots) -> V3 {
    let acc = v3(q.accent[0], q.accent[1], q.accent[2]);
    let ro = v3(0.0, 0.0, 3.6 - q.bass * 0.35);
    let rd = v3(uv.0, uv.1, -1.55).normalize();
    let (mut t, mut glow, mut hit) = (0.0f32, 0.0f32, false);
    for _ in 0..30 {
        let d = map_gyroid(ro + rd * t, q, rots);
        glow += 0.008 / (d.abs() + 0.035);
        if d < 0.01 {
            hit = true;
            break;
        }
        if t > 10.0 {
            break;
        }
        t += (d * 0.85).max(0.03);
    }
    let bg = v3(0.025, 0.028, 0.048);
    let mut col = bg + acc * (glow * 0.032);
    if hit {
        let p = ro + rd * t;
        let n = normal(p, 0.004, |v| map_gyroid(v, q, rots));
        let l = v3(0.5, 0.75, 0.6).normalize();
        let diff = n.dot(l).max(0.12);
        let rim = (1.0 - n.dot(-rd).max(0.0)).powf(2.5);
        let fog = (-t * 0.18).exp();
        let surf = mix3(v3(0.07, 0.08, 0.13), acc, 0.5) * diff + acc * (rim * (1.1 + q.bass * 0.7));
        col = mix3(bg, surf, fog);
    }
    col
}

// ---- Mode 5: frequency starfield ----
fn hash33(p: V3) -> V3 {
    let mut p3 = v3(fract(p.x * 0.1031), fract(p.y * 0.1030), fract(p.z * 0.0973));
    let d = p3.dot(v3(p3.y, p3.x, p3.z) + V3::splat(33.33));
    p3 = p3 + V3::splat(d);
    v3(
        fract((p3.x + p3.y) * p3.z),
        fract((p3.x + p3.x) * p3.y),
        fract((p3.y + p3.x) * p3.x),
    )
}

fn render_starfield(uv: (f32, f32), q: &Params, rots: &FrameRots) -> V3 {
    let acc = v3(q.accent[0], q.accent[1], q.accent[2]);
    let mut col = v3(0.018, 0.022, 0.038);
    let drift = q.time * (0.45 + q.bass * 0.85);
    let (px, py) = rots.star.apply(uv.0, uv.1);
    for layer in 0..4 {
        let fl = layer as f32;
        let scale = 4.5 + fl * 3.0;
        let z_layer = fract(fl * 0.25 + drift * (0.12 + fl * 0.04));
        let depth_scale = mixf(1.6, 0.45, z_layer);
        let (gx, gy) = (px * scale * depth_scale, py * scale * depth_scale);
        let (cx, cy) = (gx.floor(), gy.floor());
        let (ux, uy) = (fract(gx) - 0.5, fract(gy) - 0.5);

        let rnd = hash33(v3(cx, cy, fl));
        let (ox, oy) = ((rnd.x - 0.5) * 0.55, (rnd.y - 0.5) * 0.55);
        let d = ((ux - ox).powi(2) + (uy - oy).powi(2)).sqrt();

        let band_idx = (rnd.z + fl * 0.15).clamp(0.0, 1.0);
        let amp = sample_band(&q.bands, band_idx);
        let radius = (0.045 + amp * 0.055 + q.bass * 0.025) * (0.65 + 0.35 * (q.time * 2.2 + rnd.x * 20.0).sin());
        let star = smoothstep(radius, radius * 0.15, d);
        let halo = (-d * 18.0).exp() * (0.25 + amp * 0.65);

        let fade = (z_layer * PI).sin();
        let star_col = mix3(acc, v3(0.92, 0.95, 1.0), rnd.y * 0.65);
        col = col + star_col * ((star * 1.4 + halo) * fade * (0.55 + amp * 0.85));
    }
    col
}

/// One pixel: `uv` is centered, y up, scaled by the image height (as in the GLSL `main`).
fn shade(mode: usize, uv: (f32, f32), q: &Params, rots: &FrameRots, pix: f32) -> [u8; 4] {
    let col = match mode {
        0 => render_orb(uv, q, rots),
        1 => render_terrain(uv, q),
        2 => render_tunnel(uv, q, rots, pix),
        3 => render_halo(uv, q, rots),
        4 => render_gyroid(uv, q, rots),
        _ => render_starfield(uv, q, rots),
    };
    let tone = |c: f32| {
        let c = c / (1.0 + c); // gentle Reinhard tone mapping, as in the GLSL
        (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
    };
    [tone(col.x), tone(col.y), tone(col.z), 255]
}

/// Renders `w` x `h` RGBA pixels, splitting rows across `threads` threads.
pub fn render(mode: usize, w: usize, h: usize, q: &Params, threads: usize) -> Vec<u8> {
        if w == 0 || h == 0 {
        return vec![];
    }
    let rots = FrameRots::new(q);
    let mut out = vec![0u8; w * h * 4];
    let pix = 1.0 / h.max(1) as f32;
    let threads = threads.clamp(1, h.max(1));
    let rows_per = h.div_ceil(threads);
    std::thread::scope(|s| {
        for (ci, chunk) in out.chunks_mut(rows_per * w * 4).enumerate() {
            s.spawn(move || {
                for (ri, row) in chunk.chunks_mut(w * 4).enumerate() {
                    let y_top = ci * rows_per + ri;
                    // GL's frag coordinate counts from the bottom.
                    let y_up = (h - 1 - y_top) as f32 + 0.5;
                    let uy = (y_up - 0.5 * h as f32) / h as f32;
                    for (x, px) in row.chunks_mut(4).enumerate() {
                        let ux = (x as f32 + 0.5 - 0.5 * w as f32) / h as f32;
                        px.copy_from_slice(&shade(mode, (ux, uy), q, &rots, pix));
                    }
                }
            });
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> Params {
        let mut bands = [0.0; BANDS];
        for (i, b) in bands.iter_mut().enumerate() {
            *b = (1.0 - i as f32 / BANDS as f32).powf(1.5) * 0.9;
        }
        Params { time: 3.7, accent: [0.51, 0.55, 0.97], bass: 0.7, bands }
    }

    #[test]
    fn every_mode_renders_distinct_nonblank_images() {
        let q = params();
        let imgs: Vec<Vec<u8>> = (0..6).map(|m| render(m, 48, 32, &q, 2)).collect();
        for (m, img) in imgs.iter().enumerate() {
            let lit = img.chunks(4).filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 30).count();
            assert!(lit > 20, "mode {m} is almost entirely black ({lit} lit pixels)");
            assert!(img.chunks(4).all(|p| p[3] == 255));
        }
        for a in 0..6 {
            for b in a + 1..6 {
                assert_ne!(imgs[a], imgs[b], "modes {a} and {b} produced the same image");
            }
        }
    }

    #[test]
    fn rendering_is_independent_of_thread_count() {
        let q = params();
        for mode in 0..6 {
            assert_eq!(render(mode, 40, 30, &q, 1), render(mode, 40, 30, &q, 4), "mode {mode}");
        }
    }

    #[test]
    fn louder_bass_makes_the_orb_brighter() {
        let mut q = params();
        let lum = |q: &Params| render(0, 48, 32, q, 2).chunks(4).map(|p| p[0] as u64 + p[1] as u64 + p[2] as u64).sum::<u64>();
        q.bass = 0.0;
        let quiet = lum(&q);
        q.bass = 1.2;
        let loud = lum(&q);
        assert!(loud > quiet, "quiet={quiet} loud={loud}");
    }

    #[test]
    fn smoothstep_handles_reversed_edges_like_glsl() {
        assert_eq!(smoothstep(0.42, 0.12, 0.0), 1.0);
        assert_eq!(smoothstep(0.42, 0.12, 0.5), 0.0);
        assert!((smoothstep(0.42, 0.12, 0.27) - 0.5).abs() < 1e-5);
    }
}
