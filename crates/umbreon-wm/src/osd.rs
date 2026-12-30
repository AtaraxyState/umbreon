//! The note at the top of every monitor when the volume changes. Its windows exist only while it shows.
use crate::keep;
use crate::panel::{Sheet, open_shut};
use alloc::vec::Vec;
use core::ptr::{null, null_mut};
use umbreon_ui::canvas::*;
use umbreon_ui::font::Fonts;
use umbreon_ui::prefs::{S, num, on};
pub use umbreon_ui::osd::*;
use umbreon_ui::style::*;
use umbreon_ui::ui::*;
use umbreon_win::clock::micros;
use umbreon_win::screen;
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const CLASS: *const u16 = w!("UmbreonNote");

struct Pane {
    h: HWND,
    r: Rect,
    k: f32,
    sheet: Sheet,
}

static mut PANES: Vec<Pane> = Vec::new();
static mut NOTE: Option<Note> = None;
/// Since when it opens (true) or closes, in microseconds; 0 when it does neither. How open it was then, and is.
static mut MOVE: (i64, bool) = (0, true);
static mut FROM: f32 = 0.0;
static mut SHOWN: f32 = 0.0;
static mut DIRTY: bool = false;

pub fn start() {
    unsafe {
        let c = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: GetModuleHandleW(null()), lpszClassName: CLASS, ..core::mem::zeroed() };
        RegisterClassW(&c);
    }
}

pub fn busy() -> bool {
    unsafe { MOVE.0 != 0 || DIRTY }
}

/// Shows `n`, or changes what is shown. The caller hides it with `hide` after a while.
pub fn show(n: Note) {
    unsafe {
        // Of another form, it starts again.
        if (*(&raw const NOTE)).as_ref().is_some_and(|o| o.size() != n.size()) {
            for p in (*(&raw mut PANES)).drain(..) {
                DestroyWindow(p.h);
            }
        }
        let ((wide, high), (x, y)) = (n.size(), n.place());
        NOTE = Some(n);
        DIRTY = true;
        if PANES.is_empty() {
            let m = screen::read();
            let only = on(S::OsdFollow).then(crate::bar::front);
            for i in (0..m.n).filter(|i| only.is_none_or(|n| n == *i)) {
                let k = keep::scale(m.dpi[i]) * num(S::OsdScale);
                let px = |v: f32| (v * k + 0.5) as i32;
                let away = |s: S| (num(s) * m.dpi[i] as f32 / 96.0 + 0.5) as i32;
                let (w, h, mon) = (px(wide), px(high), m.rect[i]);
                let free = crate::taskbar::room(&mon, m.dpi[i] as f64 / 96.0);
                // In the middle of the screen, not of what is left of it.
                let (top, end) = if y == 0 { (mon.t, mon.b) } else { (free.t, free.b) };
                let along = |side: i32, from: i32, to: i32, size: i32, gap: i32| match side {
                    -1 => from + gap,
                    1 => to - gap - size,
                    _ => from + (to - from - size) / 2,
                };
                let r = Rect::at(along(x, mon.l, mon.r, w, away(S::OsdX)), along(y, top, end, h, away(S::OsdY)), w, h);
                let Some(sheet) = Sheet::new(w, h) else { continue };
                // The mouse goes through it.
                let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
                let hw = CreateWindowExW(ex, CLASS, null(), WS_POPUP, r.l, r.t, w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null());
                PANES.push(Pane { h: hw, r, k, sheet });
            }
            SHOWN = 0.0;
            MOVE = (0, false);
        }
        if !MOVE.1 {
            // Closed or closing: opens from where it is.
            (MOVE, FROM) = ((micros(), true), SHOWN);
        }
    }
}

/// Above everything again.
pub fn raise() {
    unsafe { PANES.iter().for_each(|p| crate::panel::raise(p.h)) };
}

pub fn hide() {
    unsafe {
        if !PANES.is_empty() {
            (MOVE, FROM) = ((micros(), false), SHOWN);
        }
    }
}

pub fn frame(fonts: &mut Fonts, look: &Palette) {
    unsafe {
        DIRTY = false;
        if MOVE.0 != 0 {
            let t = way((micros() - MOVE.0) as f32 / 1000.0, NORMAL);
            SHOWN = open_shut(FROM, MOVE.1, t);
            if t >= 1.0 {
                MOVE.0 = 0;
                if !MOVE.1 {
                    for p in PANES.drain(..) {
                        DestroyWindow(p.h);
                    }
                    NOTE = None;
                    fonts.forget();
                    return;
                }
            }
        }
        let Some(n) = &NOTE else { return };
        for p in PANES.iter_mut() {
            let (w, h) = (p.sheet.w, p.sheet.h);
            let px = p.sheet.all();
            px.fill(0);
            if SHOWN > 0.0 {
                let mut hits = Vec::new();
                let inside = ((SHOWN - 0.15) / 0.85).clamp(0.0, 1.0);
                let mut u = Ui { c: Canvas::new(px, w, h), f: fonts, p: look, k: p.k, hot: None, was: None, turn: 1.0, held: None, hits: &mut hits, now: 0.0, busy: false, inside };
                n.draw(&mut u, r(0.0, 0.0, w as f32, h as f32), SHOWN);
            }
            p.sheet.show(p.h, &p.r);
            if IsWindowVisible(p.h) == 0 {
                ShowWindow(p.h, SW_SHOWNOACTIVATE);
            }
        }
    }
}
