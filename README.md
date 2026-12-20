# Narrator 3.0

A modern glassmorphic desktop audiobook player, Whisper read-along transcriber, and vocabulary trainer built in Rust with `rust-glass`.

- **Download for Windows**: [Latest Release (.exe / Installer)](https://github.com/manusankar007/Narrator-3.0/releases/latest)
- **Download for Android**: [Narrator 0.7.7 (Android APK)](https://github.com/manusankar007/Narrator-3.0/releases/tag/android-v0.7.7)
- **Website**: [Narrator 3](https://sites.google.com/view/narrator-3/home)
- **Privacy Policy**: [PRIVACY.md](PRIVACY.md)

![Narrator 3.0 Player](assets/preview-slate-night.png)

## Features

- **Library & Folder Browser**: Organize and browse audiobooks by covers, albums, artists, genres, or local folders.
- **Playback & Bookmarks**: Chapters, playback speed control, sleep timer, automatic resume, and timestamped bookmarks in the Queue panel.
- **Read-Along & Whisper Transcription**: Built-in speech recognition (`whisper.cpp` via `whisper-rs`) generates synchronized read-along transcripts.
- **Vocabulary Practice**: Save words and phrases while listening and review them with spaced practice.
- **10-Band Equalizer & Tag Editor**: Fine-tune audio with a 10-band EQ and edit album or chapter metadata directly.
- **16-Variant 3D Mesh Grid Visualizer**: Crisp native-resolution wireframe 3D visualizer with 16 variants (defaulting to *#13 Halo Disc*), animating only during active playback and staying static when paused.
- **Mini Player & Shortcuts**: Compact always-on-top mini player with global media keys and keyboard shortcuts (`Space` play/pause, `Left` -10s, `Right` +30s).

![Theme Presets](assets/preview-all-presets.png)

## Installation (Windows)

1. Go to the [Releases](https://github.com/manusankar007/Narrator-3.0/releases/latest) page.
2. Download **`Narrator-Setup-<version>.exe`** (Windows installer) or **`narrator.exe`** (standalone executable).

## Building from Source

### Prerequisites
- **Rust 1.90+** (Edition 2024)
- **GPU** with Vulkan, DirectX 12, or Metal support
- **CMake + C++ build tools + LLVM/libclang** (required for the default `whisper` speech-recognition feature)

### Commands

```bash
# Run the full app in release mode
cargo run --release

# Build without speech recognition (UI + playback only)
cargo run --release --no-default-features

# Run unit tests
cargo test
```

### Windows `whisper-rs-sys` Build Note

This repository includes `vendor/whisper-rs-sys` (configured via `[patch.crates-io]` in `Cargo.toml`) with pre-generated Windows bindings. If you ever rebuild `whisper-rs-sys` from scratch with `bindgen` on Windows and hit a `Size of whisper_full_params` error, install LLVM and set `LIBCLANG_PATH`:

```powershell
winget install LLVM.LLVM
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
cargo clean -p whisper-rs-sys
cargo build --release
```

## Android App

A native Android port built with **Kotlin**, **Jetpack Compose**, **Storage Access Framework (SAF)**, and **Media3** (`ExoPlayer` + `MediaSessionService`) is available in [`android/`](android/README-ANDROID.md).

- **Features**:
  - Adaptive launcher & in-app Narrator logo
  - **Themes**: *Slate Night*, *AMOLED Obsidian*, *Warm Paper*, and *Crisp Frost*, 5 accent swatches, *Match book cover* dynamic accent, and blurred cover backdrop
  - **Library Views**: **Albums** (Recently Played strip, cover grid with progress bars, search, sort by artist/title/year), **Artists** (*Album/Song/All artists* + A–Z/Z–A), **Genres**, **Folders**, and **Settings**
  - **Playback**: Embedded M4B/M4A chapter parsing, background playback with lock-screen/notification controls, auto-resume, speed control (`0.75×`–`2×`), `-10s` / `+30s` skip, timestamped bookmarks, and sleep timer (5–60 min or *End of chapter*)
  - **10-Band Biquad Equalizer**: Interactive Catmull-Rom curve editor, 8 built-in presets, and custom presets
  - **16-Variant 3D Mesh Grid Visualizer**: Native-resolution vector 3D visualizer (defaulting to *#13 Halo Disc*) with 16 variants, animating only during playback and staying static when paused
  - **Tag Editor**: Edit album and track/chapter metadata and cover art (best-effort ID3v2.3 file writing for writable `.mp3` files; persisted in Narrator's library otherwise)
- *(Whisper transcription and Vocabulary Practice are intentionally omitted on Android.)*

### Building on Android
Open `android/` in Android Studio or build from the command line:

```powershell
cd android
.\gradlew.bat assembleDebug
```

## License

See [LICENSE](LICENSE) for details. Privacy information is available in [PRIVACY.md](PRIVACY.md).
