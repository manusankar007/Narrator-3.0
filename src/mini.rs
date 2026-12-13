//! Mini-player window state machine. Pure logic: it decides *what* to do to the OS window and
//! when; `window.rs` does it. Behavior follows the egui build: remember the full window, drop the
//! minimum size first and resize on the next frame (so the OS doesn't clamp to the old minimum),
//! and leave mini mode if the user maximizes the little window.

pub const MINI_MIN: (f32, f32) = (320.0, 380.0);
pub const MINI_SIZE: (f32, f32) = (360.0, 410.0);
pub const FULL_MIN: (f32, f32) = (640.0, 480.0);
pub const FULL_DEFAULT: (f32, f32) = (1180.0, 780.0);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WinInfo {
    /// Inner size in points.
    pub size: (f32, f32),
    /// Outer position in physical pixels.
    pub pos: Option<(i32, i32)>,
    pub maximized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WinOp {
    /// Leave maximized and fullscreen; a maximized window ignores resize requests.
    Unmaximize,
    AlwaysOnTop(bool),
    MinSize(f32, f32),
    Size(f32, f32),
    Pos(i32, i32),
    Maximize,
}

#[derive(Default)]
pub struct MiniMode {
    /// What the user asked for; the UI draws the mini layout whenever this is set.
    pub want: bool,
    on: bool,
    resize_pending: bool,
    settle: u8,
    prev_max: bool,
    full: Option<WinInfo>,
    full_maxed: bool,
}

impl MiniMode {
    /// Runs once per frame. `snapshot` is only called when entering mini mode.
    /// Returns the window operations to apply now and whether another frame is needed.
    pub fn step(&mut self, maximized_now: bool, snapshot: impl FnOnce() -> WinInfo) -> (Vec<WinOp>, bool) {
        let mut again = false;
        // Never let the mini player stay maximized: restore the full player instead. The first few
        // frames after entering are ignored while a maximized window is still being restored.
        if self.want && self.on && !self.resize_pending {
            if self.settle > 0 {
                self.settle -= 1;
                again = true;
            } else if maximized_now && !self.prev_max {
                self.want = false;
            }
            self.prev_max = maximized_now;
        }

        if self.want != self.on {
            self.on = self.want;
            self.resize_pending = true;
            let ops = if self.on {
                let info = snapshot();
                self.full_maxed = info.maximized;
                if !info.maximized {
                    self.full = Some(info);
                }
                self.settle = 12;
                self.prev_max = true;
                vec![WinOp::Unmaximize, WinOp::AlwaysOnTop(true), WinOp::MinSize(MINI_MIN.0, MINI_MIN.1)]
            } else {
                vec![WinOp::Unmaximize, WinOp::AlwaysOnTop(false), WinOp::MinSize(FULL_MIN.0, FULL_MIN.1)]
            };
            return (ops, true);
        }
        if self.resize_pending {
            self.resize_pending = false;
            let ops = if self.on {
                vec![WinOp::Size(MINI_SIZE.0, MINI_SIZE.1)]
            } else {
                let (w, h) = self.full.map_or(FULL_DEFAULT, |f| (f.size.0.max(FULL_MIN.0), f.size.1.max(FULL_MIN.1)));
                let mut ops = vec![WinOp::Size(w, h)];
                if let Some((x, y)) = self.full.and_then(|f| f.pos) {
                    ops.push(WinOp::Pos(x, y));
                }
                if self.full_maxed {
                    ops.push(WinOp::Maximize);
                }
                ops
            };
            return (ops, again);
        }
        (vec![], again)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full(maximized: bool) -> WinInfo {
        WinInfo { size: (1300.0, 800.0), pos: Some((40, 60)), maximized }
    }

    #[test]
    fn entering_lowers_the_minimum_first_and_resizes_next_frame() {
        let mut m = MiniMode::default();
        assert_eq!(m.step(false, || full(false)), (vec![], false));
        m.want = true;
        let (ops, again) = m.step(false, || full(false));
        assert_eq!(ops, vec![WinOp::Unmaximize, WinOp::AlwaysOnTop(true), WinOp::MinSize(320.0, 380.0)]);
        assert!(again);
        let (ops, _) = m.step(false, || unreachable!());
        assert_eq!(ops, vec![WinOp::Size(360.0, 410.0)]);
    }

    #[test]
    fn leaving_restores_size_position_and_level() {
        let mut m = MiniMode::default();
        m.want = true;
        m.step(false, || full(false));
        m.step(false, || unreachable!());
        m.want = false;
        let (ops, _) = m.step(false, || unreachable!());
        assert_eq!(ops, vec![WinOp::Unmaximize, WinOp::AlwaysOnTop(false), WinOp::MinSize(640.0, 480.0)]);
        let (ops, _) = m.step(false, || unreachable!());
        assert_eq!(ops, vec![WinOp::Size(1300.0, 800.0), WinOp::Pos(40, 60)]);
    }

    #[test]
    fn a_maximized_full_window_is_re_maximized_on_return() {
        let mut m = MiniMode::default();
        m.want = true;
        m.step(true, || full(true));
        m.step(true, || unreachable!());
        m.want = false;
        m.step(false, || unreachable!());
        let (ops, _) = m.step(false, || unreachable!());
        // No remembered normal size, so the default is used, then the window is maximized again.
        assert_eq!(ops, vec![WinOp::Size(1180.0, 780.0), WinOp::Maximize]);
    }

    #[test]
    fn maximizing_the_mini_player_returns_to_the_full_player() {
        let mut m = MiniMode::default();
        m.want = true;
        m.step(false, || full(false));
        m.step(false, || unreachable!());
        // Ignored while the window settles (12 frames)...
        for _ in 0..12 {
            m.step(true, || unreachable!());
            assert!(m.want);
        }
        // ...then a fresh maximize request is honored by leaving mini mode.
        m.step(false, || unreachable!());
        m.step(true, || unreachable!());
        assert!(!m.want);
    }
}
