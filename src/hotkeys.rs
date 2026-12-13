//! Global media keys (play/pause, next, previous, stop), which work while the window is unfocused.
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey},
};
use std::sync::mpsc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaKey {
    PlayPause,
    Next,
    Prev,
    Stop,
}

const KEYS: [(Code, MediaKey); 4] = [
    (Code::MediaPlayPause, MediaKey::PlayPause),
    (Code::MediaTrackNext, MediaKey::Next),
    (Code::MediaTrackPrevious, MediaKey::Prev),
    (Code::MediaStop, MediaKey::Stop),
];

/// Maps a hotkey id back to its action. Unknown ids map to nothing (the egui build treated any
/// unrecognised id as Stop).
pub fn media_key_for(ids: &[u32; 4], id: u32) -> Option<MediaKey> {
    ids.iter().position(|&i| i == id).map(|p| KEYS[p].1)
}

pub struct Hotkeys {
    /// Kept alive: dropping the manager unregisters the keys.
    _manager: Option<GlobalHotKeyManager>,
    rx: Option<mpsc::Receiver<MediaKey>>,
}

impl Hotkeys {
    /// Must be created on the thread that runs the window's event loop (Windows requirement).
    pub fn new(waker: Option<rust_glass::Waker>) -> Self {
        // On Linux the keys are grabbed through X11. Without a display (a Wayland session without
        // XWayland, or a headless run) the X11 library can crash the process instead of failing,
        // so don't even try.
        #[cfg(target_os = "linux")]
        if std::env::var_os("DISPLAY").is_none() {
            return Self { _manager: None, rx: None };
        }
        let Ok(manager) = GlobalHotKeyManager::new() else {
            return Self { _manager: None, rx: None };
        };
        let mut ids = [0u32; 4];
        for (i, (code, _)) in KEYS.iter().enumerate() {
            let key = HotKey::new(None, *code);
            ids[i] = key.id();
            // Another app may own a media key; that one simply won't work.
            let _ = manager.register(key);
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            while let Ok(ev) = GlobalHotKeyEvent::receiver().recv() {
                if ev.state == HotKeyState::Pressed {
                    if let Some(k) = media_key_for(&ids, ev.id) {
                        let _ = tx.send(k);
                        if let Some(w) = &waker {
                            w.wake();
                        }
                    }
                }
            }
        });
        Self { _manager: Some(manager), rx: Some(rx) }
    }

    pub fn available(&self) -> bool {
        self._manager.is_some()
    }

    pub fn poll(&self) -> Vec<MediaKey> {
        self.rx.as_ref().map(|r| r.try_iter().collect()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_map_to_their_keys_and_unknown_ids_to_nothing() {
        let ids = [10, 11, 12, 13];
        assert_eq!(media_key_for(&ids, 10), Some(MediaKey::PlayPause));
        assert_eq!(media_key_for(&ids, 11), Some(MediaKey::Next));
        assert_eq!(media_key_for(&ids, 12), Some(MediaKey::Prev));
        assert_eq!(media_key_for(&ids, 13), Some(MediaKey::Stop));
        assert_eq!(media_key_for(&ids, 99), None);
    }
}
