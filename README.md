# Narrator 3.0

A modern glassmorphic audiobook player with a 16-variant 3D visualizer and offline Whisper read-along transcription, built in Rust with `rust-glass` (plus a native Android app in Kotlin & Jetpack Compose).

- **Download for Windows**: [Latest Release (.exe / Installer)](https://github.com/manusankar007/Narrator-3.0/releases/latest)
- **Download for Android**: [Narrator 0.7.11 (Android APK)](https://github.com/manusankar007/Narrator-3.0/releases/tag/android-v0.7.11)
- **Website**: [Narrator 3.0 (Cinematic Showcase)](https://manusankar007.github.io/Narrator-3.0/) · [Google Sites](https://sites.google.com/view/narrator-3/home)
- **Privacy Policy**: [PRIVACY.md](PRIVACY.md)

![Narrator 3.0 Albums & Sidebar Layout](assets/preview-albums.png)

## Features

- **Sidebar Navigation & Library Browser**: Clean floating vertical sidebar (**Albums**, **Artists**, **Genres**, **Folders**, **Read Along**, **Now Playing**, and **Settings**), Light/Dark toggle, search scoped to library tabs, automatic background rescan on launch, and polished breadcrumb folder navigation with format badges.
- **Now Playing & 16-Variant 3D Visualizer**: Dedicated **Now Playing** tab with a toggleable 16-variant 3D Mesh Grid visualizer (defaulting to *#13 Halo Disc*; shows album art only when disabled and stays static when paused to save GPU), accent Play/Pause control, Mute/Volume slider, Playlist & Bookmarks panel, and a **Playback Settings** popover (`0.5×–2×` speed, configurable `5s–30s` seek steps, and sleep timer).
- **Read Along & Whisper Transcription**: Dedicated **Read Along** tab powered by offline `whisper.cpp` (`whisper-rs`) generating word-synced transcripts with adjustable text size and phrase/sentence replay.
- **Playback, Resume & Bookmarks**: Embedded M4B/M4A chapter parsing, per-album last listening position resume, auto-saved timestamped bookmark cards, and floating bottom player bar (hidden on Now Playing).
- **10-Band Equalizer & Tag Editor**: Fine-tune audio with a 10-band EQ and edit album or track/chapter metadata and cover art across every tab except Read Along.
- **In-App Updater**: Manual or automatic background updates from GitHub Releases (auto updates wait for user confirmation before restarting).
- **Mini Player & Shortcuts**: Compact always-on-top mini player with global media keys and keyboard shortcuts (`Space` play/pause, `Left`/`Right` skip by your configured seek step).

![Narrator 3.0 Now Playing & 3D Visualizer](assets/preview-now-playing-viz.png)

![Narrator 3.0 Read Along](assets/preview-read-along.png)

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
