//! Headless screenshot with demo data: `cargo run --example shot -- <view 0-4> <out.ppm>`
#![allow(dead_code)]
#[path = "../src/app.rs"] mod app;
#[path = "../src/chapters.rs"] mod chapters;
#[path = "../src/engine.rs"] mod engine;
#[path = "../src/equalizer.rs"] mod equalizer;
#[path = "../src/eq_view.rs"] mod eq_view;
#[path = "../src/hotkeys.rs"] mod hotkeys;
#[path = "../src/kit.rs"] mod kit;
#[path = "../src/library.rs"] mod library;
#[path = "../src/mesh_grid.rs"] mod mesh_grid;
#[path = "../src/mini.rs"] mod mini;
#[path = "../src/readalong.rs"] mod readalong;
#[path = "../src/session.rs"] mod session;
#[path = "../src/shader.rs"] mod shader;
#[path = "../src/state.rs"] mod state;
#[path = "../src/tag_editor.rs"] mod tag_editor;
#[path = "../src/tag_view.rs"] mod tag_view;
#[path = "../src/tap.rs"] mod tap;
#[path = "../src/stretch.rs"] mod stretch;
#[path = "../src/theme.rs"] mod theme;
#[path = "../src/transcribe.rs"] mod transcribe;
#[path = "../src/updater.rs"] mod updater;
#[path = "../src/viz.rs"] mod viz;
#[path = "../src/vocab.rs"] mod vocab;
#[path = "../src/vocab_view.rs"] mod vocab_view;
#[path = "../src/window.rs"] mod window;

use rust_glass::headless::Headless;
use rust_glass::prelude::*;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let view: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
    let out = args.get(2).cloned().unwrap_or("shot.ppm".into());
    let (w, h) = if view == 11 || view == 13 { (360u32, 410u32) } else { (1180u32, 780u32) };
    let mut app = app::Narrator::new();
    let mut hl = Headless::new(w, h, 1.0)?;
    app.setup(&mut hl.ctx);
    if view != 99 { app.load_demo(view); }
    hl.settle(&mut app, 2.0);
    let mut buf = format!("P6\n{w} {h}\n255\n").into_bytes();
    for p in hl.pixels().chunks_exact(4) { buf.extend_from_slice(&p[..3]); }
    std::fs::write(out, buf).map_err(|e| e.to_string())
}
