# Narrator on rust-glass - stage 6 (visualizer)

Needs Rust 1.90+ and a Vulkan/DX12/Metal GPU.  `cargo run --release`

Uses the same `narrator/state.json`, `library.json` and `vocab.json` as the egui build. Back them up before first run.

Done: library, covers, albums/artists/genres, folders browser, vocabulary practice + list, now playing
(chapters, bookmarks, speed, sleep timer), settings, folder picker, glass player bar, resume last book.
Stage 4 adds read-along + transcription (Now playing > Read-along), the tag editor
(right-click an album, or a chapter in Now playing) and the 10-band equalizer (EQ button in the player bar).
Stage 5 adds the mini player (window button in the player bar), global media keys, and Space / Left (-10s) / Right (+30s)
shortcuts that stay out of the way while you type.
The visualizer (sidebar > Visualizer, and the Visualizer button in the mini player) is complete: all six modes.
Everything from the egui build is now ported.

`cargo test` runs the vocab scheduling test.
`cargo run --example shot -- <view> out.ppm` renders a page headlessly with demo data
(0 albums, 1 artists, 3 folders, 4 vocab practice, 5 now playing, 6 settings, 7 vocab list).
Set XDG_CONFIG_HOME to a temp dir first so the demo can't touch a real library.

Logo: `tools/make_logo.py` generates `assets/logo.svg`, `icon-*.png` and `icon.ico` (needs `pip install cairosvg pillow`).
The window icon and sidebar mark are embedded from `assets/`; `build.rs` embeds `icon.ico` in the Windows exe (untested here, no Windows host).

Features: `whisper` (default) builds speech recognition and needs cmake + a C++ compiler + libclang.
`cargo run --no-default-features` skips it; existing transcripts still display. On Windows, copy your
`vendor/whisper-rs-sys` folder next to Cargo.toml and uncomment the [patch.crates-io] block.
`cargo run --example interact -- x1 y1 [x2 y2 [x3 y3]]` simulates click / shift-click / Save on read-along.

## Windows: "Size of whisper_full_params" build error

`whisper-rs-sys` first tries to generate bindings for your platform with bindgen. If that fails (no libclang)
it prints `Unable to generate bindings` and silently falls back to bundled *Linux* bindings, which then fail with
`attempt to compute 1_usize - 264_usize`. Fix, in order of preference:

1. Install LLVM and tell bindgen where it is, then force the build script to re-run:

       winget install LLVM.LLVM
       $env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
       cargo clean -p whisper-rs-sys
       cargo build --release

   (`cargo clean -p whisper-rs-sys` matters: the failed fallback is cached.) You also need CMake and the
   Visual Studio C++ build tools, which the whisper.cpp step already found.
2. Or use the vendored bindings from the egui build: copy `vendor/whisper-rs-sys` next to `Cargo.toml`
   and uncomment the `[patch.crates-io]` block at the bottom of `Cargo.toml`.
3. Or skip speech recognition: `cargo build --release --no-default-features`.

`cargo test` covers vocab scheduling, sentence splitting, tag write/read-back on a real WAV, and EQ filtering on real tones.

## Mini mode and the `window-control` feature

rust-glass 0.4 cannot resize the window, change its minimum size or keep it on top. `src/window.rs` gets that
control from the one-time `App::window_created` hook by recovering the `Arc<Window>` rust-glass keeps (one
`unsafe` block, checked against 0.4.0's source). That is why `rust-glass` is pinned to `=0.4.0`: do not bump it
without re-reading `window.rs`. To avoid it entirely build with `--no-default-features --features whisper`;
mini mode then only switches to the compact layout (no resize, no always-on-top).

Media keys use `global-hotkey`. On Linux they need an X11 display (skipped when `DISPLAY` is unset).
The mini-mode state machine is pure logic in `src/mini.rs` with unit tests.

## Visualizer

rust-glass cannot run a custom GLSL pass, so `src/shader.rs` is a CPU port of the egui build's fragment shader
(Orb, Terrain, Tunnel, Halo, Gyroid, Starfield), evaluated per pixel across all cores and uploaded as an image each
frame. The render resolution adapts to stay within ~20 ms per frame, so it is softer than the OpenGL version on
weak CPUs and sharper on strong ones (the page shows the current size). The FFT and band mapping (`src/viz.rs`)
are unchanged. Orb, Terrain, Gyroid, Halo and Starfield were cross-checked pixel-by-pixel against an independent
transcription of the GLSL; Tunnel replaces `fwidth` with its analytic value.

Note: in the original shader, Halo's `innerGlow` is `exp(-max(baseRadius - r, 0) * 10)`, which equals 1 everywhere
outside the ring, so it lights the whole background. That is preserved as-is.

`cargo run --release --example viz_demo` renders every mode to /tmp/viz-<n>.ppm and prints timings.
