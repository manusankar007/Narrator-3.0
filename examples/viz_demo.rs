//! Renders every visualizer mode to /tmp/viz-<mode>.ppm and prints the time each took.
//! `cargo run --release --example viz_demo -- [width height]`
#[path = "../src/shader.rs"] mod shader;
use shader::{BANDS, Params};

fn main() {
    let a: Vec<usize> = std::env::args().skip(1).filter_map(|s| s.parse().ok()).collect();
    let (w, h) = (a.first().copied().unwrap_or(480), a.get(1).copied().unwrap_or(270));
    let mut bands = [0.0f32; BANDS];
    for (i, b) in bands.iter_mut().enumerate() {
        // A believable music spectrum: strong lows, a few bumps in the mids.
        let t = i as f32 / BANDS as f32;
        *b = (1.0 - t).powf(1.4) * 0.95 + 0.25 * (t * 20.0).sin().abs() * (1.0 - t);
    }
    let q = Params { time: 6.3, accent: [0.51, 0.55, 0.97], bass: 0.75, bands };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    for mode in 0..6 {
        let t0 = std::time::Instant::now();
        let px = shader::render(mode, w, h, &q, threads);
        println!("mode {mode}: {:>6.1} ms ({w}x{h}, {threads} thread(s))", t0.elapsed().as_secs_f64() * 1000.0);
        let mut buf = format!("P6\n{w} {h}\n255\n").into_bytes();
        for p in px.chunks_exact(4) { buf.extend_from_slice(&p[..3]); }
        std::fs::write(format!("/tmp/viz-{mode}.ppm"), buf).unwrap();
    }
}
