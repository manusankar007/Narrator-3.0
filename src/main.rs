//! Narrator on rust-glass: stage 1 (foundation).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code)] // chapters.rs is wired in during stage 2

mod app;
mod hotkeys;
mod kit;
mod library;
mod mesh_grid;
mod mini;
mod session;
mod shader;
mod state;
mod tag_editor;
mod tag_view;
mod tap;
mod chapters;
mod engine;
mod equalizer;
mod eq_view;
mod stretch;
mod readalong;
mod theme;
mod transcribe;
mod updater;
mod viz;
mod vocab;
mod window;
mod vocab_view;

use rust_glass::prelude::*;

fn main() -> Result<(), String> {
    let options = Options {
        title: "Narrator".into(),
        size: (1180.0, 780.0),
        min_size: (640.0, 480.0),
        title_bar_follows_theme: true,
        icon: kit::window_icon(),
        ..Default::default()
    };
    run(options, app::Narrator::new())
}
