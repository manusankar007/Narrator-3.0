//! GitHub Releases update checker and installer launcher.

use serde::Deserialize;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc;

pub const REPO_URL: &str = "https://github.com/manusankar007/Narrator-3.0";
pub const RELEASES_URL: &str = "https://github.com/manusankar007/Narrator-3.0/releases/latest";
pub const WEBSITE_URL: &str = "https://sites.google.com/view/narrator-3/home";
const API_LATEST_URL: &str = "https://api.github.com/repos/manusankar007/Narrator-3.0/releases/latest";

#[derive(Clone, Debug)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate { tag: String },
    Available {
        tag: String,
        page_url: String,
        download_url: Option<String>,
        asset_name: Option<String>,
    },
    Downloading,
    Error(String),
}

pub enum UpdateEvent {
    Checked(UpdateState),
    Downloaded(Result<PathBuf, String>),
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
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

/// Spawns a background thread to check GitHub's latest release.
pub fn check_in_background(current_ver: &'static str) -> mpsc::Receiver<UpdateEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let state = match fetch_latest() {
            Ok(rel) => {
                if is_newer(&rel.tag_name, current_ver) {
                    let asset = pick_windows_asset(&rel.assets);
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
        let _ = tx.send(UpdateEvent::Checked(state));
    });
    rx
}

/// Spawns a background thread to download an `.exe` asset into `%TEMP%` and return its path.
pub fn download_in_background(url: String, filename: String) -> mpsc::Receiver<UpdateEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let res = download_asset(&url, &filename);
        let _ = tx.send(UpdateEvent::Downloaded(res));
    });
    rx
}

fn fetch_latest() -> Result<GhRelease, String> {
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

fn pick_windows_asset(assets: &[GhAsset]) -> Option<&GhAsset> {
    assets
        .iter()
        .find(|a| a.name.to_ascii_lowercase().contains("setup") && a.name.to_ascii_lowercase().ends_with(".exe"))
        .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".exe")))
}

fn download_asset(url: &str, filename: &str) -> Result<PathBuf, String> {
    let safe_name: String = filename
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    let dest = std::env::temp_dir().join(safe_name);
    let resp = ureq::get(url)
        .set("User-Agent", "Narrator-3.0")
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;
    let mut reader = resp.into_reader();
    let mut file = std::fs::File::create(&dest).map_err(|e| format!("Could not create file: {e}"))?;
    std::io::copy(&mut reader, &mut file).map_err(|e| format!("Write failed: {e}"))?;
    file.flush().map_err(|e| format!("Flush failed: {e}"))?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_compares_versions() {
        assert_eq!(parse_ver("v0.7"), Some((0, 7, 0)));
        assert_eq!(parse_ver("0.7.0-glass"), Some((0, 7, 0)));
        assert_eq!(parse_ver("v1.2.3"), Some((1, 2, 3)));
        assert!(!is_newer("v0.7", "0.7.0-glass"));
        assert!(is_newer("v0.7.1", "0.7.0-glass"));
        assert!(is_newer("v0.8", "0.7.0-glass"));
        assert!(is_newer("v1.0.0", "0.7.0-glass"));
    }
}
