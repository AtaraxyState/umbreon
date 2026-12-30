//! Explorer's taskbar: out of sight while Umbreon's bar runs, back when it stops. Nothing here outlives a sign-out.
use crate::sys;
use alloc::vec::Vec;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use strip_core::Rect;
use umbreon_ui::bar::low;
use umbreon_ui::prefs::{self, S};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

/// Height of the bar on a monitor of this scale.
pub fn thickness(scale: f64) -> i32 {
    px(S::Thickness, scale)
}

fn px(s: S, scale: f64) -> i32 {
    (prefs::num(s) as f64 * scale + 0.5) as i32
}

/// From the edge of the screen to the bar.
pub fn off(scale: f64) -> i32 {
    px(S::BarOff, scale)
}

/// The room the bar keeps for itself: none if it hides or floats over windows.
fn kept(scale: f64) -> i32 {
    if prefs::pick(S::BarHide) != 0 || !prefs::on(S::BarRoom) { 0 } else { off(scale) + thickness(scale) + px(S::BarFar, scale) }
}

/// What is left of a monitor beside the bar.
pub fn room(mon: &Rect, scale: f64) -> Rect {
    let n = kept(scale);
    if low() { Rect::new(mon.l, mon.t, mon.r, mon.b - n) } else { Rect::new(mon.l, mon.t + n, mon.r, mon.b) }
}

pub fn pid(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, &mut p) };
    p
}

const CLASSES: [*const u16; 2] = [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")];

/// Set on the bar's own window of the same class.
pub const OURS: *const u16 = w!("Umbreon");

/// Explorer's taskbar windows, the main one first. Known by what they are not: a new Explorer shows its taskbar before anything
/// else tells which process it is.
pub fn all() -> Vec<HWND> {
    let mut v = Vec::new();
    for c in CLASSES {
        let mut h = null_mut();
        loop {
            h = unsafe { FindWindowExW(null_mut(), h, c, null()) };
            if h.is_null() {
                break;
            }
            if unsafe { GetPropW(h, OURS) }.is_null() {
                v.push(h);
            }
        }
    }
    v
}

pub fn is_one(h: HWND) -> bool {
    let mut b = [0u16; 32];
    let n = unsafe { GetClassNameW(h, b.as_mut_ptr(), 32) } as usize;
    matches!(sys::narrow(&b[..n]).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") && all().contains(&h)
}

pub fn hide() {
    for h in all() {
        if unsafe { IsWindowVisible(h) } != 0 {
            unsafe { ShowWindowAsync(h, SW_HIDE) };
        }
    }
}

pub fn show() {
    for h in all() {
        unsafe { ShowWindowAsync(h, SW_SHOWNA) };
    }
}

/// Has Explorer's own taskbar hide by itself, or not. Hidden by us it still kept its room at the bottom of the screen, where
/// maximized windows and some programs then stopped. Explorer remembers this for good: whoever turns it on must turn it off again.
/// Returns how it was.
pub fn by_itself(on: Option<bool>) -> bool {
    unsafe {
        // Answered by the first window of that class: Explorer's, not the one `tray` puts in front of it.
        let h = FindWindowW(CLASSES[0], null());
        if !h.is_null() && !GetPropW(h, OURS).is_null() {
            SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        let mut a: APPBARDATA = zeroed();
        a.cbSize = size_of::<APPBARDATA>() as u32;
        let was = SHAppBarMessage(ABM_GETSTATE, &mut a) as u32;
        if let Some(on) = on.filter(|on| *on != (was & ABS_AUTOHIDE != 0)) {
            a.lParam = (if on { was | ABS_AUTOHIDE } else { was & !ABS_AUTOHIDE }) as LPARAM;
            SHAppBarMessage(ABM_SETSTATE, &mut a);
        }
        was & ABS_AUTOHIDE != 0
    }
}

/// Asks Explorer to keep the room of the bar on this monitor free, if it wants any, for maximized windows and dialogs. It must find its own taskbar first, not the
/// window `tray` puts in front of it. Forgotten by Explorer when the bar's window goes.
pub fn reserve(h: HWND, mon: &Rect, scale: f64) {
    let n = kept(scale);
    if n == 0 {
        return free(h);
    }
    let r = if low() { Rect::new(mon.l, mon.b - n, mon.r, mon.b) } else { Rect::new(mon.l, mon.t, mon.r, mon.t + n) };
    unsafe {
        let mut a: APPBARDATA = zeroed();
        (a.cbSize, a.hWnd, a.uEdge) = (size_of::<APPBARDATA>() as u32, h, if low() { ABE_BOTTOM } else { ABE_TOP });
        SHAppBarMessage(ABM_NEW, &mut a);
        (a.rc.left, a.rc.top, a.rc.right, a.rc.bottom) = (r.l, r.t, r.r, r.b);
        SHAppBarMessage(ABM_SETPOS, &mut a);
    }
}

pub fn free(h: HWND) {
    unsafe {
        let mut a: APPBARDATA = zeroed();
        (a.cbSize, a.hWnd) = (size_of::<APPBARDATA>() as u32, h);
        SHAppBarMessage(ABM_REMOVE, &mut a);
    }
}
