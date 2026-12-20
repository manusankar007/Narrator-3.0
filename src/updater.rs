//! GitHub Releases update checker and zero-prompt self-updater.

use serde::Deserialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

pub const REPO_URL: &str = "https://github.com/manusankar007/Narrator-3.0";
pub const RELEASES_URL: &str = "https://github.com/manusankar007/Narrator-3.0/releases/latest";
pub const WEBSITE_URL: &str = "https://sites.google.com/view/narrator-3/home";
const API_RELEASES_URL: &str = "https://api.github.com/repos/manusankar007/Narrator-3.0/releases?per_page=10";
const API_LATEST_URL: &str = "https://api.github.com/repos/manusankar007/Narrator-3.0/releases/latest";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestartPlan {
    /// New executable is already swapped into `exe_path`; relaunch it on restart.
    RelaunchExe(PathBuf),
    /// Executable directory was read-only; run silent setup then relaunch.
    RunSilentInstaller { installer: PathBuf, relaunch_exe: PathBuf },
}

#[derive(Clone, Debug)]
pub enum UpdateState {
    Idle,
    Checking { auto: bool },
    UpToDate { tag: String },
    Available {
        tag: String,
        page_url: String,
        download_url: Option<String>,
        asset_name: Option<String>,
    },
    Downloading { tag: String, auto: bool },
    /// Update is downloaded (and applied in-place when writable). User input is strictly
    /// required before restarting when reached via auto-update.
    RestartRequired {
        tag: String,
        plan: RestartPlan,
        applied_in_place: bool,
    },
    Error(String),
}

pub enum UpdateEvent {
    Checked { state: UpdateState, auto: bool },
    Ready {
        tag: String,
        auto: bool,
        result: Result<(RestartPlan, bool), String>,
    },
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Clone, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

fn wake_ui(waker: &Option<rust_glass::Waker>) {
    if let Some(w) = waker {
        w.wake();
    }
}

/// Removes leftover `.old` / `.new` executables from a previous in-place self-update.
pub fn cleanup_stale_files() {
    let Ok(exe) = std::env::current_exe() else { return };
    for suffix in [".old", ".new"] {
        let mut p = exe.as_os_str().to_os_string();
        p.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(p));
    }
}

fn append_ext(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(suffix);
    PathBuf::from(s)
}

/// Returns true if the directory containing the running executable is writable
/// (so we can atomically rename the running exe and drop the new `narrator.exe` beside it).
pub fn can_replace_current_exe() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let Some(dir) = exe.parent() else { return false };
    let probe = dir.join(format!(".narrator-write-probe-{}", std::process::id()));
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(f) => {
            drop(f);
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Parses a version string like `"v0.7"`, `"0.7.0"`, or `"0.7.0-glass"` into `(major, minor, patch)`.
pub fn parse_ver(s: &str) -> Option<(u32, u32, u32)> {
    let trimmed = s.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

/// Returns `true` if `latest` is strictly newer than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_ver(latest), parse_ver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

/// Spawns a background thread to check GitHub's latest Windows release.
pub fn check_in_background(
    current_ver: &'static str,
    auto: bool,
    waker: Option<rust_glass::Waker>,
) -> mpsc::Receiver<UpdateEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let state = match fetch_latest_windows() {
            Ok(rel) => {
                if is_newer(&rel.tag_name, current_ver) {
                    let asset = pick_windows_asset(&rel.assets, can_replace_current_exe());
                    UpdateState::Available {
                        tag: rel.tag_name,
                        page_url: rel.html_url,
                        download_url: asset.as_ref().map(|a| a.browser_download_url.clone()),
                        asset_name: asset.map(|a| a.name.clone()),
                    }
                } else {
                    UpdateState::UpToDate { tag: rel.tag_name }
                }
            }
            Err(e) => UpdateState::Error(e),
        };
        let _ = tx.send(UpdateEvent::Checked { state, auto });
        wake_ui(&waker);
    });
    rx
}

/// Downloads the chosen asset and prepares/applies it in the background.
pub fn download_and_apply_in_background(
    tag: String,
    url: String,
    filename: String,
    auto: bool,
    waker: Option<rust_glass::Waker>,
) -> mpsc::Receiver<UpdateEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = download_and_stage(&url, &filename);
        let _ = tx.send(UpdateEvent::Ready { tag, auto, result });
        wake_ui(&waker);
    });
    rx
}

/// Launches the updated executable (or silent installer + relaunch) after state is saved.
pub fn execute_restart(plan: &RestartPlan) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        match plan {
            RestartPlan::RelaunchExe(exe) => {
                std::process::Command::new("powershell.exe")
                    .args([
                        "-NoProfile",
                        "-NonInteractive",
                        "-WindowStyle",
                        "Hidden",
                        "-Command",
                        "Start-Sleep -Milliseconds 450; Start-Process -FilePath $env:NARRATOR_RELAUNCH",
                    ])
                    .env("NARRATOR_RELAUNCH", exe)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| format!("Could not relaunch Narrator: {e}"))?;
            }
            RestartPlan::RunSilentInstaller { installer, relaunch_exe } => {
                std::process::Command::new("powershell.exe")
                    .args([
                        "-NoProfile",
                        "-NonInteractive",
                        "-WindowStyle",
                        "Hidden",
                        "-Command",
                        "Start-Sleep -Milliseconds 450; $p = Start-Process -FilePath $env:NARRATOR_INSTALLER -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/CLOSEAPPLICATIONS' -Wait -PassThru; if ($p.ExitCode -eq 0 -and (Test-Path $env:NARRATOR_RELAUNCH)) { Start-Process -FilePath $env:NARRATOR_RELAUNCH }",
                    ])
                    .env("NARRATOR_INSTALLER", installer)
                    .env("NARRATOR_RELAUNCH", relaunch_exe)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| format!("Could not launch silent installer: {e}"))?;
            }
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = plan;
        Err("In-app restart is only supported on Windows.".into())
    }
}

fn fetch_latest_windows() -> Result<GhRelease, String> {
    if let Ok(resp) = ureq::get(API_RELEASES_URL)
        .set("User-Agent", "Narrator-3.0")
        .set("Accept", "application/vnd.github+json")
        .call()
    {
        if let Ok(releases) = serde_json::from_reader::<_, Vec<GhRelease>>(resp.into_reader()) {
            if let Some(best) = releases
                .into_iter()
                .filter(|r| !r.draft && !r.prerelease && parse_ver(&r.tag_name).is_some())
                .filter(|r| r.assets.iter().any(|a| a.name.to_ascii_lowercase().ends_with(".exe")))
                .max_by_key(|r| parse_ver(&r.tag_name))
            {
                return Ok(best);
            }
        }
    }
    let resp = ureq::get(API_LATEST_URL)
        .set("User-Agent", "Narrator-3.0")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => {
                "No public release found (repository may be private or have no releases yet).".into()
            }
            ureq::Error::Status(code, _) => format!("GitHub returned HTTP {code}."),
            ureq::Error::Transport(_) => "Could not reach GitHub. Check your internet connection.".into(),
        })?;
    serde_json::from_reader::<_, GhRelease>(resp.into_reader())
        .map_err(|e| format!("Invalid response from GitHub: {e}"))
}

fn pick_windows_asset(assets: &[GhAsset], prefer_standalone: bool) -> Option<&GhAsset> {
    let is_exe = |a: &&GhAsset| a.name.to_ascii_lowercase().ends_with(".exe");
    let is_setup = |a: &&GhAsset| is_exe(a) && a.name.to_ascii_lowercase().contains("setup");
    let is_standalone = |a: &&GhAsset| is_exe(a) && !is_setup(a);

    if prefer_standalone {
        assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("narrator.exe"))
            .or_else(|| assets.iter().find(is_standalone))
            .or_else(|| assets.iter().find(is_setup))
            .or_else(|| assets.iter().find(is_exe))
    } else {
        assets
            .iter()
            .find(is_setup)
            .or_else(|| assets.iter().find(is_exe))
    }
}

fn download_and_stage(url: &str, filename: &str) -> Result<(RestartPlan, bool), String> {
    let safe_name: String = filename
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    let is_setup = safe_name.to_ascii_lowercase().contains("setup");
    let dest = std::env::temp_dir().join(&safe_name);
    download_verified_pe(url, &dest)?;

    let current_exe = std::env::current_exe().map_err(|e| format!("Failed to locate current exe: {e}"))?;
    if !is_setup && can_replace_current_exe() {
        let new_path = append_ext(&current_exe, ".new");
        let old_path = append_ext(&current_exe, ".old");
        let _ = std::fs::remove_file(&new_path);
        std::fs::copy(&dest, &new_path)
            .map(|_| ())
            .or_else(|_| std::fs::rename(&dest, &new_path))
            .map_err(|e| format!("Could not stage update binary: {e}"))?;
        let _ = std::fs::remove_file(&dest);
        let _ = std::fs::remove_file(&old_path);
        if let Err(e) = std::fs::rename(&current_exe, &old_path) {
            let _ = std::fs::remove_file(&new_path);
            return Err(format!("Could not prepare executable swap: {e}"));
        }
        if let Err(e) = std::fs::rename(&new_path, &current_exe) {
            let _ = std::fs::rename(&old_path, &current_exe);
            let _ = std::fs::remove_file(&new_path);
            return Err(format!("Could not install new executable: {e}"));
        }
        return Ok((RestartPlan::RelaunchExe(current_exe), true));
    }

    Ok((
        RestartPlan::RunSilentInstaller { installer: dest, relaunch_exe: current_exe },
        false,
    ))
}

fn download_verified_pe(url: &str, dest: &Path) -> Result<(), String> {
    let resp = ureq::get(url)
        .set("User-Agent", "Narrator-3.0")
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;
    let tmp = append_ext(dest, ".part");
    let mut reader = resp.into_reader();
    {
        let mut file = std::fs::File::create(&tmp).map_err(|e| format!("Could not create file: {e}"))?;
        std::io::copy(&mut reader, &mut file).map_err(|e| format!("Write failed: {e}"))?;
        file.flush().map_err(|e| format!("Flush failed: {e}"))?;
    }
    let meta = std::fs::metadata(&tmp).map_err(|e| format!("Inspect failed: {e}"))?;
    if meta.len() < 64 * 1024 {
        let _ = std::fs::remove_file(&tmp);
        return Err("Downloaded update was unexpectedly small.".into());
    }
    let mut magic = [0u8; 2];
    {
        let mut f = std::fs::File::open(&tmp).map_err(|e| format!("Verify failed: {e}"))?;
        f.read_exact(&mut magic).map_err(|e| format!("Verify failed: {e}"))?;
    }
    if &magic != b"MZ" {
        let _ = std::fs::remove_file(&tmp);
        return Err("Downloaded file is not a valid Windows executable.".into());
    }
    let _ = std::fs::remove_file(dest);
    std::fs::rename(&tmp, dest).map_err(|e| format!("Finalize download failed: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_compares_versions() {
        assert_eq!(parse_ver("v0.7"), Some((0, 7, 0)));
        assert_eq!(parse_ver("0.7.0-glass"), Some((0, 7, 0)));
        assert_eq!(parse_ver("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_ver("android-v0.7.7"), None);
        assert!(!is_newer("v0.7", "0.7.0-glass"));
        assert!(is_newer("v0.7.1", "0.7.0-glass"));
        assert!(is_newer("v0.8", "0.7.0-glass"));
        assert!(is_newer("v1.0.0", "0.7.0-glass"));
    }

    #[test]
    fn prefers_standalone_exe_when_writable_and_setup_otherwise() {
        let assets = vec![
            GhAsset { name: "Narrator-Setup-0.7.4.exe".into(), browser_download_url: "https://x/setup.exe".into() },
            GhAsset { name: "narrator.exe".into(), browser_download_url: "https://x/narrator.exe".into() },
        ];
        assert_eq!(pick_windows_asset(&assets, true).map(|a| a.name.as_str()), Some("narrator.exe"));
        assert_eq!(pick_windows_asset(&assets, false).map(|a| a.name.as_str()), Some("Narrator-Setup-0.7.4.exe"));
    }
}
