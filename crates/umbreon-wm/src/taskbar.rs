//! Explorer's taskbar: out of sight while Umbreon's bar runs, back when it stops. Nothing here outlives a sign-out.
use crate::sys;
use alloc::vec::Vec;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

/// Height of the bar on a monitor of this scale.
pub fn thickness(scale: f64) -> i32 {
    (umbreon_ui::prefs::num(umbreon_ui::prefs::S::Thickness) as f64 * scale + 0.5) as i32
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

/// Asks Explorer to keep the bar's room free, for maximized windows and dialogs. It must find its own taskbar first, not the
/// window `tray` puts in front of it. Forgotten by Explorer when the bar's window goes.
pub fn reserve(h: HWND, r: Rect) {
    unsafe {
        let mut a: APPBARDATA = zeroed();
        (a.cbSize, a.hWnd, a.uEdge) = (size_of::<APPBARDATA>() as u32, h, ABE_TOP);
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
