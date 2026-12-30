//! Round corners for the screens: a small black window in each corner, which the mouse goes through. Drawn once; nothing runs.
//! They step aside while a window covers the monitor, so that a game has the screen for itself.
use crate::bar;
use crate::panel::{self, Sheet};
use alloc::vec::Vec;
use strip_core::Rect;
use umbreon_ui::num::sqrt;
use umbreon_ui::prefs::{self, S};
use umbreon_win::screen;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Each with its monitor.
static mut ALL: Vec<(HWND, usize)> = Vec::new();

fn all() -> &'static mut Vec<(HWND, usize)> {
    unsafe { &mut *(&raw mut ALL) }
}

/// How much of a pixel is outside a circle, this far from its middle.
fn outside(x: f32, y: f32, radius: f32) -> f32 {
    (sqrt(x * x + y * y) - radius + 0.5).clamp(0.0, 1.0)
}

/// As the settings and the monitors want them now. `full`: whether something covers this monitor.
pub fn lay(full: impl Fn(usize) -> bool) {
    all().drain(..).for_each(|c| _ = unsafe { DestroyWindow(c.0) });
    if !prefs::on(S::Rounds) {
        return;
    }
    let m = screen::read();
    for (i, mon) in m.rect[..m.n].iter().enumerate() {
        let n = ((prefs::num(S::RoundSize) * m.dpi[i] as f32 / 96.0 + 0.5) as i32).clamp(1, (mon.w().min(mon.h()) / 2).max(1));
        for (right, below) in [(false, false), (true, false), (false, true), (true, true)] {
            let r = Rect::at(if right { mon.r - n } else { mon.l }, if below { mon.b - n } else { mon.t }, n, n);
            let Some(mut s) = Sheet::new(n, n) else { return };
            // From the middle of the circle, which is the corner of this square that points into the screen.
            let far = |v: i32, end: bool| if end { v as f32 + 0.5 } else { (n - v) as f32 - 0.5 };
            for (at, px) in s.all().iter_mut().enumerate() {
                let (x, y) = (at as i32 % n, at as i32 / n);
                *px = ((outside(far(x, right), far(y, below), n as f32) * 255.0 + 0.5) as u32) << 24;
            }
            let h = bar::ghost(&r);
            s.show(h, &r);
            all().push((h, i));
        }
        cover(i, full(i));
    }
    raise();
}

/// A window covers this monitor now, or no longer.
pub fn cover(mon: usize, full: bool) {
    all().iter().filter(|c| c.1 == mon).for_each(|c| _ = unsafe { ShowWindow(c.0, if full { SW_HIDE } else { SW_SHOWNOACTIVATE }) });
}

/// Above everything again.
pub fn raise() {
    all().iter().for_each(|c| panel::raise(c.0));
}
