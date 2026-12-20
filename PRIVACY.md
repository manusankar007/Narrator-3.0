# Privacy Policy

*Last updated: December 20, 2026*

Narrator 3.0 (**Windows** and **Android**) is designed to be local-first. It does **not** include analytics, telemetry, tracking SDKs, advertisements, user accounts, or cloud sync.

## Data Processed & Stored Locally

All data created or used by Narrator stays on your device:

- **Audio library & folders:** You explicitly choose which folders Narrator can access (filesystem folders on Windows; Android Storage Access Framework folder grants on Android). Audio files are read locally for playback, cover art, chapters, and metadata scanning.
- **App state & preferences:** Playback position, recent books, bookmarks, playback speed, theme/accent preferences, equalizer settings, and (on Windows) vocabulary items and transcripts are stored locally:
  - **Windows:** `%APPDATA%\narrator\` (`state.json`, `library.json`, `models\`, `transcripts\`)
  - **Android:** App-private internal storage (`filesDir/state.json`, `filesDir/library.json`, and `cacheDir/covers/`)
- **Tag edits:** When you edit metadata or cover art, changes are saved to the local library database and, where supported and permitted by your OS/storage provider, written back to the local audio file you selected.

## Network Access

- **Android:** Narrator for Android does **not** request the `INTERNET` permission and makes **no** network requests of any kind.
- **Windows:** Narrator for Windows only makes network requests when you use specific features:
  - **Whisper model download:** Downloading an offline speech-recognition model (`ggml-*.bin`) from Hugging Face (`huggingface.co`) when you use Read-Along transcription for the first time. Transcription itself runs completely offline on your computer.
  - **Check for Updates:** Querying the GitHub Releases API (`api.github.com`) for `manusankar007/Narrator-3.0` when you check for updates.

## Permissions (Android)

- **`FOREGROUND_SERVICE` / `FOREGROUND_SERVICE_MEDIA_PLAYBACK`:** Keeps audiobook playback running in the background when the screen is off or you switch apps.
- **`POST_NOTIFICATIONS`:** Displays playback controls and progress in the notification shade and lock screen (Android 13+).
- **`WAKE_LOCK`:** Prevents the CPU from sleeping during active background audio playback.

## Third-Party Sharing

Narrator does **not** sell, transmit, or share any personal data or listening history with third parties.

## Data Deletion

You can remove individual folders or books from inside the app at any time. To remove all local app data completely:

- **Windows:** Delete `%APPDATA%\narrator\`.
- **Android:** Clear storage for **Narrator** in system settings, or uninstall the app.

## Contact

For questions or privacy concerns, open an issue at https://github.com/manusankar007/Narrator-3.0/issues.
