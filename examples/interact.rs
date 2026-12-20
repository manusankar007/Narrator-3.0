//! Simulated pointer input on the read-along page:
//! `interact <click1 x y> [<shift-click x y>] [<save x y>]` -> /tmp/i1.ppm, i2.ppm, i3.ppm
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
use rust_glass::input::{Event, Key, Modifiers};
use rust_glass::prelude::*;

fn dump(hl: &Headless, w: u32, h: u32, path: &str) {
    let mut buf = format!("P6\n{w} {h}\n255\n").into_bytes();
    for p in hl.pixels().chunks_exact(4) { buf.extend_from_slice(&p[..3]); }
    std::fs::write(path, buf).unwrap();
}

fn click(hl: &mut Headless, app: &mut app::Narrator, x: f32, y: f32) {
    hl.step(app, 0.016, &[Event::PointerMoved(vec2(x, y))]);
    hl.step(app, 0.016, &[Event::PointerDown]);
    hl.step(app, 0.016, &[Event::PointerUp]);
    hl.settle(app, 1.0);
}

fn main() -> Result<(), String> {
    let a: Vec<f32> = std::env::args().skip(1).filter_map(|s| s.parse().ok()).collect();
    let (w, h) = (1180u32, 780u32);
    let mut app = app::Narrator::new();
    let mut hl = Headless::new(w, h, 1.0)?;
    app.setup(&mut hl.ctx);
    let view: usize = std::env::var("DEMO_VIEW").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
    app.load_demo(view);
    hl.settle(&mut app, 2.0);
    if a.len() >= 2 && std::env::var("DRAG").is_err() {
        click(&mut hl, &mut app, a[0], a[1]);
        dump(&hl, w, h, "/tmp/i1.ppm");
    }
    if a.len() >= 4 && std::env::var("DRAG").is_err() {
        hl.step(&mut app, 0.016, &[Event::Modifiers(Modifiers { shift: true, ..Default::default() })]);
        click(&mut hl, &mut app, a[2], a[3]);
        hl.step(&mut app, 0.016, &[Event::Modifiers(Modifiers::default())]);
        dump(&hl, w, h, "/tmp/i2.ppm");
    }
    if std::env::var("SCENARIO").as_deref() == Ok("viz") {
        println!("mode before click: {}", app.viz_mode());
        click(&mut hl, &mut app, 700.0, 380.0);
        println!("mode after clicking the picture: {}", app.viz_mode());
        click(&mut hl, &mut app, 700.0, 380.0);
        println!("mode after clicking again: {}", app.viz_mode());
        return Ok(());
    }
    if std::env::var("SCENARIO").as_deref() == Ok("keys") {
        hl.step(&mut app, 0.016, &[Event::Key(Key::Space)]);
        hl.settle(&mut app, 0.5);
        println!("space with nothing focused -> shortcuts fired: {}", app.shortcuts_fired);
        click(&mut hl, &mut app, 400.0, 76.0); // focus the search box
        hl.step(&mut app, 0.016, &[Event::Key(Key::Space)]);
        hl.settle(&mut app, 0.5);
        println!("space while typing in search -> shortcuts fired: {}", app.shortcuts_fired);
        hl.step(&mut app, 0.016, &[Event::Key(Key::Right)]);
        hl.settle(&mut app, 0.5);
        println!("right arrow while typing -> shortcuts fired: {}", app.shortcuts_fired);
        return Ok(());
    }
    if std::env::var("DRAG").is_ok() && a.len() >= 4 {
        // Press at (x1,y1), drag to (x2,y2), release.
        hl.step(&mut app, 0.016, &[Event::PointerMoved(vec2(a[0], a[1]))]);
        hl.step(&mut app, 0.016, &[Event::PointerDown]);
        hl.step(&mut app, 0.016, &[Event::PointerMoved(vec2(a[2], a[3]))]);
        hl.step(&mut app, 0.016, &[Event::PointerMoved(vec2(a[2], a[3]))]);
        hl.step(&mut app, 0.016, &[Event::PointerUp]);
        hl.settle(&mut app, 1.0);
        println!("eq: {:?}", app.eq_gains());
        dump(&hl, w, h, "/tmp/i4.ppm");
        return Ok(());
    }
    if a.len() >= 6 {
        let before = app.vocab_count();
        click(&mut hl, &mut app, a[4], a[5]);
        println!("vocab items: {} -> {}", before, app.vocab_count());
        dump(&hl, w, h, "/tmp/i3.ppm");
    }
    Ok(())
}
