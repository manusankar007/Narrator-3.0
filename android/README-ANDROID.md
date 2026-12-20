# Narrator for Android

Native Android port of Narrator 3.0 built with Kotlin, Jetpack Compose, Storage Access Framework (SAF), and Media3 (`ExoPlayer` + `MediaSessionService`).

## Implemented features
- **Adaptive Launcher & In-App Logo:** Narrator "N" icon across `mdpi`–`xxxhdpi` and API 26+ adaptive icon masks.
- **Themes & Glass Backdrop:** *Slate Night*, *AMOLED Obsidian*, *Warm Paper*, and *Crisp Frost* presets, 5 accent swatches, *Match book cover* dynamic accent extraction, and blurred cover wallpaper backdrop.
- **Library Views:** **Albums** (Recently Played strip, cover grid with progress bars, search, sort by artist/title/year), **Artists** (*Album/Song/All artists* + A–Z/Z–A), **Genres**, **Folders**, and **Settings**.
- **Chapters, Bookmarks, Sleep Timer & Background Playback:**
  - Embedded M4B/M4A chapter parsing (Nero `chpl` atoms and QuickTime chapter text tracks).
  - Persistent `MediaSessionService` with audio focus, noisy-disconnect pause, lock-screen/notification controls, and cover artwork.
  - Per-book auto-resume, speed control (`0.75×`–`2×`), `-10s` / `+30s` skip, timestamped bookmarks with notes, and sleep timer (5–60 min or *End of chapter*).
- **10-Band Biquad Equalizer:** Custom Media3 `BaseAudioProcessor` (`32 Hz` – `16 kHz`) with an interactive Catmull-Rom curve editor, 8 built-in profiles, and custom presets.
- **6-Mode 3D Audio Visualizer:** Real-time 1024-point FFT driving *Audio Orb*, *Cyber Terrain*, *Warp Tunnel*, *Spectrum Halo*, *Gyroid Lattice*, and *Frequency Starfield* under the **3D Viz** tab.
- **Tag Editor:** Edit album and track/chapter metadata and covers (including cover picker, remove cover, and sequential track numbering). Best-effort ID3v2.3 file rewriting for writable `.mp3` files over SAF; otherwise persisted in Narrator's library.

*(Intentionally omitted in this Android build: Whisper transcription and Vocabulary Practice.)*

## Building
Open `android/` in Android Studio or run from `android/`:

```powershell
.\gradlew.bat assembleDebug
```

The debug APK is generated at `android/app/build/outputs/apk/debug/app-debug.apk`.
