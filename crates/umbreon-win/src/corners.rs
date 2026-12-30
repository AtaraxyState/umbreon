//! Something happens when the mouse stays in a corner of a monitor. Like the doors, each is an invisible one-pixel window
//! that costs nothing until the pointer is on it.
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::ValidateRect;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const MAX: usize = strip_core::desk::MAX * 4;

struct Corners {
    /// The window, which corner, and how long to wait.
    h: [(HWND, usize, u32); MAX],
    n: usize,
    tell: (HWND, u32),
}

/// Only touched from the worker's single thread.
fn all() -> &'static mut Corners {
    unsafe { &mut *(&raw mut C) }
}

static mut C: Corners = Corners { h: [(null_mut(), 0, 0); MAX], n: 0, tell: (null_mut(), 0) };

/// Above everything again, as `doors::raise`.
pub fn raise() {
    let c = all();
    unsafe {
        for (h, ..) in &c.h[..c.n] {
            SetWindowPos(*h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let c = all();
        let Some(&(_, corner, wait)) = c.h[..c.n].iter().find(|c| c.0 == h) else { return DefWindowProcW(h, m, wp, lp) };
        match m {
            // The pointer is not moving while it waits, so this comes once.
            WM_MOUSEMOVE => _ = SetTimer(h, 1, wait.max(1), None),
            WM_TIMER => {
                KillTimer(h, 1);
                let (mut p, mut r) = (POINT { x: 0, y: 0 }, zeroed::<RECT>());
                GetCursorPos(&mut p);
                GetWindowRect(h, &mut r);
                if (p.x, p.y) == (r.left, r.top) {
                    PostMessageW(c.tell.0, c.tell.1, corner, 0);
                }
            }
            WM_PAINT => _ = ValidateRect(h, null()),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}

/// Watches these corners (0 top left, 1 top right, 2 bottom left, 3 bottom right) of every monitor. `tell` gets the message
/// with the corner's number.
pub fn open(mons: &[Rect], which: &[(usize, u32)], tell: (HWND, u32)) {
    let all = all();
    unsafe {
        for (h, ..) in &all.h[..all.n] {
            DestroyWindow(*h);
        }
        (all.n, all.tell) = (0, tell);
        let inst = GetModuleHandleW(null());
        let c = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: inst,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: w!("UmbreonCorner"),
            ..zeroed()
        };
        RegisterClassExW(&c);
        for m in mons {
            for &(corner, wait) in which.iter().filter(|c| c.0 < 4) {
                let (x, y) = (if corner & 1 == 0 { m.l } else { m.r - 1 }, if corner < 2 { m.t } else { m.b - 1 });
                let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
                let h = CreateWindowExW(ex, w!("UmbreonCorner"), null(), WS_POPUP, x, y, 1, 1, null_mut(), null_mut(), inst, null());
                if !h.is_null() && all.n < MAX {
                    all.h[all.n] = (h, corner, wait);
                    all.n += 1;
                    ShowWindow(h, SW_SHOWNOACTIVATE);
                }
            }
        }
    }
}
