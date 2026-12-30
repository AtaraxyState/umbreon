//! Other programs' windows: which ones to manage, their invisible borders, and putting them back.
use core::mem::{size_of, zeroed};
use core::ptr::null_mut;
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow};
use windows_sys::Win32::System::Threading::{CreateThread, Sleep, WaitForSingleObject};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn outer(h: HWND) -> Rect {
    unsafe {
        let mut r: RECT = zeroed();
        GetWindowRect(h, &mut r);
        crate::screen::rect(&r)
    }
}

/// The invisible resize border on each side. Windows positions include it, the eye does not.
pub fn border(h: HWND) -> Rect {
    unsafe {
        let mut r: RECT = zeroed();
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut r).cast(), size_of::<RECT>() as u32) != 0 {
            return Rect::default();
        }
        let (o, v) = (outer(h), crate::screen::rect(&r));
        let k = |a: i32| if (0..40).contains(&a) { a } else { 0 };
        Rect::new(k(v.l - o.l), k(v.t - o.t), k(o.r - v.r), k(o.b - v.b))
    }
}

/// A normal app window: visible, resizable, titled, not owned, not hidden by Windows.
pub fn ordinary(h: HWND) -> bool {
    unsafe {
        let (st, ex) = (GetWindowLongW(h, GWL_STYLE) as u32, GetWindowLongW(h, GWL_EXSTYLE) as u32);
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
        IsWindowVisible(h) != 0
            && IsIconic(h) == 0
            && st & WS_THICKFRAME != 0
            && ex & (WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE) == 0
            && GetWindow(h, GW_OWNER).is_null()
            && GetWindowTextLengthW(h) > 0
            && cloaked == 0
    }
}

/// Marks the windows we made topmost, so that the guard can undo it even after a crash.
pub const TOP: *const u16 = windows_sys::w!("UmbreonTop");

pub fn set_top(h: HWND, on: bool) {
    unsafe {
        let f = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
        SetWindowPos(h, if on { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, f);
        if on {
            SetPropW(h, TOP, 1 as HANDLE);
        } else {
            RemovePropW(h, TOP);
        }
    }
}

/// Marks the one made a little transparent while it is dragged, as `TOP`.
pub const SHEER: *const u16 = windows_sys::w!("UmbreonSheer");

/// Shows a window at 75 %, or whole again. One that already has a say in its transparency is left alone.
pub fn sheer(h: HWND, on: bool) {
    unsafe {
        let ex = GetWindowLongW(h, GWL_EXSTYLE);
        if h.is_null() || IsHungAppWindow(h) != 0 || on == (ex as u32 & WS_EX_LAYERED != 0) || (!on && GetPropW(h, SHEER).is_null()) {
            return;
        }
        if on {
            SetPropW(h, SHEER, 1 as HANDLE);
            SetWindowLongW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED as i32);
            SetLayeredWindowAttributes(h, 0, 191, LWA_ALPHA);
        } else {
            SetWindowLongW(h, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as i32));
            RemovePropW(h, SHEER);
            RedrawWindow(h, null_mut(), null_mut(), RDW_ERASE | RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN);
        }
    }
}

/// Makes a window wholly transparent, until `sheer` makes it whole again. False when it is not: it must not be shown then.
pub fn vanish(h: HWND) -> bool {
    unsafe {
        let ex = GetWindowLongW(h, GWL_EXSTYLE);
        if IsHungAppWindow(h) != 0 || ex as u32 & WS_EX_LAYERED != 0 {
            return false;
        }
        SetPropW(h, SHEER, 1 as HANDLE);
        SetWindowLongW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED as i32);
        if SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA) == 0 {
            sheer(h, false);
            return false;
        }
        true
    }
}

/// How thick the invisible border is at this scale, beside and below: Windows counts one of its visible lines in it. Measured: 7
/// pixels at 100 %, 9 at 150 %.
pub fn edge(dpi: u32) -> i32 {
    unsafe { GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) - ((dpi as i32 + 48) / 96) }
}

/// Marks those whose title bar was taken away, as `TOP`.
pub const BARE: *const u16 = windows_sys::w!("UmbreonBare");

/// With a title bar, be it one we took away.
pub fn titled(h: HWND) -> bool {
    unsafe {
        let st = GetWindowLongW(h, GWL_STYLE) as u32;
        st & WS_CAPTION == WS_CAPTION || (st & WS_BORDER != 0 && !GetPropW(h, BARE).is_null())
    }
}

/// How far below the window's edge the program's own part begins.
fn head(h: HWND) -> i32 {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { ClientToScreen(h, &mut p) };
    p.y - outer(h).t
}

/// Takes away the title bar Windows draws (`on`), or gives it back. A program that draws its own keeps it, and so does a window
/// that cannot be stretched. Only one bit of its style goes: without the others the outline and the shadow would go too.
///
/// On a thread of its own, which is returned: the program is asked, and may be slow to answer.
pub fn bare(h: HWND, on: bool) -> HANDLE {
    unsafe extern "system" fn give(p: *mut core::ffi::c_void) -> u32 {
        unsafe {
            RemovePropW(p, BARE);
            let st = GetWindowLongW(p, GWL_STYLE) as u32;
            // Without any outline now: the program did that itself, to fill the screen.
            if st & WS_BORDER != 0 {
                restyle(p, st | WS_DLGFRAME);
            }
        }
        0
    }
    unsafe extern "system" fn take(p: *mut core::ffi::c_void) -> u32 {
        unsafe {
            let st = GetWindowLongW(p, GWL_STYLE) as u32;
            if st & WS_CAPTION != WS_CAPTION || st & WS_THICKFRAME == 0 || head(p) <= GetSystemMetricsForDpi(SM_CYCAPTION, GetDpiForWindow(p)) {
                return 0;
            }
            SetPropW(p, BARE, 1 as HANDLE);
            restyle(p, st & !WS_DLGFRAME);
            // Some only begin to draw their own a moment after they show themselves, and count on what we took.
            Sleep(1000);
            if head(p) <= 1 && !GetPropW(p, BARE).is_null() {
                give(p);
            }
        }
        0
    }
    unsafe fn restyle(h: HWND, st: u32) {
        unsafe {
            SetWindowLongW(h, GWL_STYLE, st as i32);
            let f = SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            SetWindowPos(h, null_mut(), 0, 0, 0, 0, f);
        }
    }
    unsafe {
        if IsHungAppWindow(h) != 0 || (!on && GetPropW(h, BARE).is_null()) {
            return null_mut();
        }
        CreateThread(core::ptr::null(), 0, Some(if on { take } else { give }), h, 0, null_mut())
    }
}

/// Whether Windows arranges windows that are dragged to an edge of the screen. For this session only.
pub fn arranges() -> bool {
    let mut on = 0i32;
    unsafe { SystemParametersInfoW(SPI_GETWINARRANGING, 0, (&raw mut on).cast(), 0) };
    on != 0
}

pub fn arrange(on: bool) {
    unsafe { SystemParametersInfoW(SPI_SETWINARRANGING, on as u32, null_mut(), 0) };
}

/// Windows opened since `Saved::fill` may be parked off screen, topmost, without title bar or with a coloured border. Undoes all
/// of it.
pub fn rescue(work: Rect) {
    unsafe extern "system" fn each(h: HWND, p: LPARAM) -> i32 {
        unsafe {
            if !GetPropW(h, TOP).is_null() {
                set_top(h, false);
            }
            sheer(h, false);
            let t = bare(h, false);
            if !t.is_null() {
                WaitForSingleObject(t, 500);
                CloseHandle(t);
            }
            if IsWindowVisible(h) == 0 || GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION || !GetWindow(h, GW_OWNER).is_null() {
                return 1;
            }
            let plain = DWMWA_COLOR_DEFAULT;
            DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR as u32, (&raw const plain).cast(), 4);
            let r = outer(h);
            if IsIconic(h) == 0 && windows_sys::Win32::Graphics::Gdi::MonitorFromWindow(h, 0).is_null() {
                let w = *(p as *const Rect);
                let (cw, ch) = (r.w().min(w.w()), r.h().min(w.h()));
                let f = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
                SetWindowPos(h, null_mut(), w.l + (w.w() - cw) / 2, w.t + (w.h() - ch) / 2, cw, ch, f);
            }
            1
        }
    }
    unsafe { EnumWindows(Some(each), &raw const work as LPARAM) };
}

pub struct Saved {
    n: usize,
    w: [(HWND, WINDOWPLACEMENT, Rect); 200],
}

unsafe extern "system" fn each(h: HWND, p: LPARAM) -> i32 {
    unsafe {
        let s = &mut *(p as *mut Saved);
        if s.n < s.w.len() && ordinary(h) {
            let mut pl = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..zeroed() };
            if GetWindowPlacement(h, &mut pl) != 0 {
                s.w[s.n] = (h, pl, outer(h));
                s.n += 1;
            }
        }
        1
    }
}

impl Saved {
    pub const EMPTY: Saved = unsafe { zeroed() };

    pub fn fill(&mut self) {
        self.n = 0;
        unsafe { EnumWindows(Some(each), &raw mut *self as LPARAM) };
    }

    /// Asynchronous, so one frozen app cannot stop the others from coming back.
    pub fn restore(&self) {
        for (h, pl, r) in &self.w[..self.n] {
            unsafe {
                if IsWindow(*h) == 0 || IsIconic(*h) != 0 || outer(*h) == *r {
                    continue;
                }
                let mut pl = *pl;
                pl.flags |= WPF_ASYNCWINDOWPLACEMENT;
                SetWindowPlacement(*h, &pl);
                // A snapped window reports its unsnapped position above, so the exact place is set as well.
                if pl.showCmd == SW_SHOWNORMAL as u32 {
                    let f = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
                    SetWindowPos(*h, null_mut(), r.l, r.t, r.w(), r.h(), f);
                }
            }
        }
    }
}
