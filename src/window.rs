//! Applies `mini::WinOp`s to the OS window.
//!
//! rust-glass 0.4 has no API to resize the window, change its minimum size or keep it on top. It
//! only calls `App::window_created` once with the winit window. Inside rust-glass that window is
//! an `Arc<Window>` and the hook receives a reference to its contents, so a second `Arc` can be
//! recovered from it. That relies on an implementation detail, which is why `rust-glass` is pinned
//! to an exact version in Cargo.toml. Without the `window-control` feature this module is inert and
//! mini mode only changes the layout.
use crate::mini::{WinInfo, WinOp};

#[cfg(feature = "window-control")]
mod imp {
    use super::*;
    use std::sync::Arc;
    use winit::{
        dpi::{LogicalSize, PhysicalPosition},
        window::{Window, WindowLevel},
    };

    pub struct WindowCtl(Arc<Window>);

    impl WindowCtl {
        /// # Safety
        /// `w` must be the reference rust-glass 0.4.0 passes to `App::window_created`, which points
        /// into an `Arc<Window>` (checked against that version's source: `Arc::new(create_window(..))`
        /// then `window_created(&l.window)`).
        pub unsafe fn from_ref(w: &Window) -> Self {
            let p = w as *const Window;
            unsafe {
                Arc::increment_strong_count(p);
                Self(Arc::from_raw(p))
            }
        }

        pub fn is_maximized(&self) -> bool {
            self.0.is_maximized() || self.0.fullscreen().is_some()
        }

        /// Begin a native window move from a client-area drag handle.
        pub fn drag_window(&self) {
            let _ = self.0.drag_window();
        }

        pub fn snapshot(&self) -> WinInfo {
            let scale = self.0.scale_factor();
            let size = self.0.inner_size().to_logical::<f32>(scale);
            WinInfo {
                size: (size.width, size.height),
                pos: self.0.outer_position().ok().map(|p| (p.x, p.y)),
                maximized: self.is_maximized(),
            }
        }

        pub fn apply(&self, op: WinOp) {
            let w = &self.0;
            match op {
                WinOp::Unmaximize => {
                    w.set_fullscreen(None);
                    w.set_maximized(false);
                }
                WinOp::AlwaysOnTop(on) => w.set_window_level(if on { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal }),
                WinOp::MinSize(x, y) => w.set_min_inner_size(Some(LogicalSize::new(x, y))),
                WinOp::Size(x, y) => {
                    let _ = w.request_inner_size(LogicalSize::new(x, y));
                }
                WinOp::Pos(x, y) => w.set_outer_position(PhysicalPosition::new(x, y)),
                WinOp::Maximize => w.set_maximized(true),
            }
        }
        pub fn set_title_bar(&self, bg: [u8; 3], fg: [u8; 3], border: [u8; 3]) {
            #[cfg(target_os = "windows")]
            {
                use winit::platform::windows::{Color as WinColor, WindowExtWindows};
                self.0.set_title_background_color(Some(WinColor::from_rgb(bg[0], bg[1], bg[2])));
                self.0.set_title_text_color(WinColor::from_rgb(fg[0], fg[1], fg[2]));
                self.0.set_border_color(Some(WinColor::from_rgb(border[0], border[1], border[2])));
            }
            #[cfg(not(target_os = "windows"))]
            let _ = (bg, fg, border);
        }
    }
}

#[cfg(not(feature = "window-control"))]
mod imp {
    use super::*;

    pub struct WindowCtl;

    impl WindowCtl {
        pub fn is_maximized(&self) -> bool {
            false
        }
        pub fn drag_window(&self) {}
        pub fn snapshot(&self) -> WinInfo {
            WinInfo::default()
        }
        pub fn apply(&self, _op: WinOp) {}
        pub fn set_title_bar(&self, _bg: [u8; 3], _fg: [u8; 3], _border: [u8; 3]) {}
    }
}

pub use imp::WindowCtl;
