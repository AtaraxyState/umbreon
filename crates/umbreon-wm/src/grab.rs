//! What is seen while a window is moved with the mouse: where it would go, the pointer's shape, and the window itself a
//! little transparent. Umbriel's look. Everything here exists for the length of a drag only.
use crate::later::Lock;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use umbreon_win::clock::micros;
use umbreon_win::{doors, wins};
use strip_core::Rect;
use strip_core::world::{BOTTOM, LEFT, RIGHT, TOP};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateThread;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

/// Umbriel's `insert_hint`, #7FC8FF at half strength. As Windows writes colours: blue first.
const COLOUR: u32 = 0xFFC87F;
const STRENGTH: f64 = 128.0;
/// Appearing, and going to another place, in microseconds.
const FADE: i64 = 100_000;
const MORPH: i64 = 75_000;

/// Only touched from the worker's thread.
struct Look {
    hint: HWND,
    sheet: HWND,
    cursor: HCURSOR,
    /// The place shown: from, to, since when. And when it appeared.
    from: Rect,
    to: Rect,
    since: i64,
    born: i64,
    seen: (Rect, u8),
}

static mut L: Look = Look {
    hint: null_mut(),
    sheet: null_mut(),
    cursor: null_mut(),
    from: Rect::new(0, 0, 0, 0),
    to: Rect::new(0, 0, 0, 0),
    since: 0,
    born: 0,
    seen: (Rect::new(0, 0, 0, 0), 0),
};

fn look() -> &'static mut Look {
    unsafe { &mut *(&raw mut L) }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_SETCURSOR {
            SetCursor(look().cursor);
            return 1;
        }
        DefWindowProcW(h, m, wp, lp)
    }
}

unsafe fn window(name: *const u16, ex: u32, r: Rect) -> HWND {
    unsafe {
        let inst = GetModuleHandleW(null());
        let c = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(proc), hInstance: inst, hbrBackground: CreateSolidBrush(COLOUR), lpszClassName: w!("UmbreonGrab"), ..zeroed() };
        // Refused the second time, which is as well.
        RegisterClassExW(&c);
        CreateWindowExW(ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("UmbreonGrab"), name, WS_POPUP, r.l, r.t, r.w(), r.h(), null_mut(), null_mut(), inst, null())
    }
}

/// Puts an invisible window under the pointer, so that it keeps this shape and nothing below hears of it.
/// `edges`: what is pulled, 0 when the window is carried.
pub fn hold(edges: u8) {
    let l = look();
    let shape = match edges {
        0 => IDC_SIZEALL,
        LEFT | RIGHT => IDC_SIZEWE,
        TOP | BOTTOM => IDC_SIZENS,
        e if e == LEFT | TOP || e == RIGHT | BOTTOM => IDC_SIZENWSE,
        _ => IDC_SIZENESW,
    };
    unsafe {
        l.cursor = LoadCursorW(null_mut(), shape);
        if l.sheet.is_null() {
            let [x, y, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|i| GetSystemMetrics(i));
            // NOREDIRECTIONBITMAP: Windows keeps no picture of it, however large.
            l.sheet = window(w!("Umbreon grab"), WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP, Rect::at(x, y, w, h));
            ShowWindow(l.sheet, SW_SHOWNOACTIVATE);
            SetCursor(l.cursor);
        }
    }
    raise();
}

/// Puts what must be above everything back there: that window, then the ways to the other monitors.
pub fn raise() {
    let sheet = look().sheet;
    if !sheet.is_null() {
        unsafe { SetWindowPos(sheet, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
    }
    doors::raise();
}

/// Shows where the window would go, or nothing. `jump`: on another monitor than before.
pub fn hint(r: Option<Rect>, jump: bool) {
    let l = look();
    unsafe {
        let Some(r) = r else {
            if !l.hint.is_null() {
                DestroyWindow(l.hint);
                l.hint = null_mut();
            }
            return;
        };
        let now = micros();
        if l.hint.is_null() {
            l.hint = window(w!("Umbreon place"), WS_EX_LAYERED | WS_EX_TRANSPARENT, r);
            let (round, none) = (DWMWCP_ROUND, DWMWA_COLOR_NONE);
            DwmSetWindowAttribute(l.hint, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const round).cast(), 4);
            DwmSetWindowAttribute(l.hint, DWMWA_BORDER_COLOR as u32, (&raw const none).cast(), 4);
            SetLayeredWindowAttributes(l.hint, 0, 0, LWA_ALPHA);
            (l.from, l.to, l.since, l.born, l.seen) = (r, r, now, now, (r, 0));
            ShowWindow(l.hint, SW_SHOWNOACTIVATE);
        } else if r != l.to {
            (l.from, l.to, l.since) = (if jump { r } else { l.seen.0 }, r, now);
        }
    }
}

/// One more picture of that. True while it still changes.
pub fn step() -> bool {
    let l = look();
    if l.hint.is_null() {
        return false;
    }
    let now = micros();
    // Fast, then slower: 1 - (1 - t)^3.
    let ease = |since: i64, len: i64| {
        let left = 1.0 - ((now - since) as f64 / len as f64).clamp(0.0, 1.0);
        1.0 - left * left * left
    };
    let k = ease(l.since, MORPH);
    let mix = |a: i32, b: i32| a + ((b - a) as f64 * k) as i32;
    let r = if k >= 1.0 { l.to } else { Rect::new(mix(l.from.l, l.to.l), mix(l.from.t, l.to.t), mix(l.from.r, l.to.r), mix(l.from.b, l.to.b)) };
    let alpha = (STRENGTH * ease(l.born, FADE)) as u8;
    unsafe {
        if alpha != l.seen.1 {
            SetLayeredWindowAttributes(l.hint, 0, alpha, LWA_ALPHA);
        }
        if r != l.seen.0 {
            SetWindowPos(l.hint, null_mut(), r.l, r.t, r.w(), r.h(), SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
    }
    l.seen = (r, alpha);
    r != l.to || alpha < STRENGTH as u8
}

/// The drag is over.
pub fn free() {
    hint(None, false);
    let l = look();
    if !l.sheet.is_null() {
        unsafe { DestroyWindow(l.sheet) };
        l.sheet = null_mut();
    }
}

/// The window to show through, the one that is so now, and whether a thread sees to it. A program that is busy answers
/// late to this, and must not hold up everything else.
static SHEER: Lock<(isize, isize, bool)> = Lock::new((0, 0, false));

/// Shows through this window and no other, 0 for none.
pub fn sheer(id: isize) {
    unsafe extern "system" fn run(_: *mut core::ffi::c_void) -> u32 {
        loop {
            let (want, now) = SHEER.with(|s| {
                s.2 = s.0 != s.1;
                (s.0, s.1)
            });
            if want == now {
                return 0;
            }
            wins::sheer(now as HWND, false);
            wins::sheer(want as HWND, true);
            SHEER.with(|s| s.1 = want);
        }
    }
    let start = SHEER.with(|s| {
        s.0 = id;
        s.0 != s.1 && !core::mem::replace(&mut s.2, true)
    });
    if start {
        unsafe {
            let t = CreateThread(null(), 0, Some(run), null(), 0, null_mut());
            if t.is_null() {
                SHEER.with(|s| s.2 = false);
            }
            CloseHandle(t);
        }
    }
}
