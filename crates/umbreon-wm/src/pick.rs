//! Taking a colour from the screen, which is shown as it was at that moment, on every monitor. Its name goes to the clipboard
//! and into a notification. What it looks like is `umbreon_ui::pick`.
use crate::panel::{self, Sheet};
use crate::{annotate, clip, inbox, shot, sys};
use alloc::vec::Vec;
use core::mem::zeroed;
use core::ptr::{null, null_mut};
use umbreon_ui::canvas::joined;
use umbreon_ui::edit::{Key, Mods};
use umbreon_ui::font::Fonts;
use umbreon_ui::pick::{LEVEL, LEVELS, Loupe, disc, name};
use umbreon_ui::style::Palette;
use umbreon_win::clock::micros;
use umbreon_win::screen;
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const CLASS: *const u16 = w!("UmbreonPick");
const LOST: u32 = WM_APP + 1;

struct Pane {
    h: HWND,
    at: Rect,
    sheet: Sheet,
    loupe: Loupe,
    /// The loupe is, or was, on it.
    has: bool,
}

struct State {
    panes: Vec<Pane>,
    /// The monitor and the pixel of it that is magnified.
    on: usize,
    at: (i32, i32),
    /// How far the arrows took it from the pointer, on that monitor.
    off: (i32, i32),
    /// Of `LEVELS`.
    level: usize,
    /// Parts of a turn of the wheel.
    turned: i32,
    rgb: u32,
    dirty: bool,
}

static mut STATE: Option<State> = None;

fn state() -> &'static mut Option<State> {
    unsafe { &mut *(&raw mut STATE) }
}

pub fn start() {
    unsafe {
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), lpszClassName: CLASS, ..zeroed() };
        RegisterClassW(&c);
    }
}

pub fn busy() -> bool {
    state().as_ref().is_some_and(|s| s.dirty)
}

pub fn is_open() -> bool {
    state().is_some()
}

pub fn open() {
    if is_open() || shot::is_open() || annotate::refuses() {
        return;
    }
    let (begun, m) = (micros(), screen::read());
    // All of them at the same moment, before anything of ours shows.
    let copies: Vec<Option<Sheet>> = m.rect[..m.n].iter().map(shot::copy).collect();
    let mut panes = Vec::new();
    for (n, sheet) in copies.into_iter().enumerate() {
        let (at, Some(mut sheet)) = (m.rect[n], sheet) else { continue };
        // The screen has nothing behind it.
        sheet.all().iter_mut().for_each(|p| *p |= 0xFF00_0000);
        let loupe = Loupe::new(at.w(), at.h(), m.dpi[n] as f32 / 96.0, panel::fonts());
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let h = unsafe { CreateWindowExW(ex, CLASS, null(), WS_POPUP, at.l, at.t, at.w(), at.h(), null_mut(), null_mut(), GetModuleHandleW(null()), null()) };
        panes.push(Pane { h, at, sheet, loupe, has: true });
    }
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    let Some(on) = panes.iter().position(|q| q.at.has(p.x, p.y)).or((!panes.is_empty()).then_some(0)) else { return };
    let q = &panes[on];
    let (h, at) = (q.h, ((p.x - q.at.l).clamp(0, q.at.w() - 1), (p.y - q.at.t).clamp(0, q.at.h() - 1)));
    *state() = Some(State { panes, on, at, off: (0, 0), level: LEVEL, turned: 0, rgb: 0, dirty: true });
    // Whole from the first moment.
    panel::draw_loupe();
    if let Some(s) = state() {
        for p in &s.panes {
            p.sheet.show(p.h, &p.at);
            unsafe { ShowWindow(p.h, SW_SHOWNOACTIVATE) };
            panel::raise(p.h);
        }
    }
    panel::keyboard(h);
    note!("colour picker: opened in {} ms\r\n", (micros() - begun) / 1000);
}

pub fn frame(f: &mut Fonts, look: &Palette) {
    let Some(s) = state() else { return };
    if !core::mem::take(&mut s.dirty) {
        return;
    }
    for (n, p) in s.panes.iter_mut().enumerate() {
        let on = n == s.on;
        if !on && !core::mem::take(&mut p.has) {
            continue;
        }
        p.has |= on;
        let (parts, rgb) = p.loupe.show(p.sheet.all(), on.then_some(s.at), s.level, f, look);
        if on {
            s.rgb = rgb;
        }
        for q in joined(parts) {
            p.sheet.touch(p.h, &p.at, &Rect::new(q.x as i32, q.y as i32, q.right() as i32, q.bottom() as i32));
        }
    }
}

fn close() {
    if let Some(s) = state().take() {
        s.panes.iter().for_each(|p| _ = unsafe { DestroyWindow(p.h) });
        sys::send("bar-done");
    }
}

/// Monitors came, went or changed: what is shown is not the desktop any more.
pub fn screens() {
    close();
}

fn take() {
    let Some(rgb) = state().as_ref().map(|s| s.rgb) else { return };
    close();
    let hex = name(rgb);
    if clip::copy(&hex) {
        inbox::own_small("Color copied", &hex, disc(rgb), false);
    } else {
        // Not lost for that.
        inbox::own_small("Could not copy color", &hex, disc(rgb), true);
    }
}

impl State {
    fn go(&mut self, on: usize, x: i32, y: i32) {
        let r = &self.panes[on].at;
        let to = (x.clamp(0, r.w() - 1), y.clamp(0, r.h() - 1));
        self.dirty |= (on, to) != (self.on, self.at);
        (self.on, self.at) = (on, to);
    }

    /// The pointer is there on this monitor.
    fn pointer(&mut self, on: usize, x: i32, y: i32) {
        if on != self.on {
            self.off = (0, 0);
        }
        self.go(on, x + self.off.0, y + self.off.1);
        // At an edge, what goes past it is forgotten.
        self.off = (self.at.0 - x, self.at.1 - y);
    }

    fn step(&mut self, x: i32, y: i32) {
        let was = self.at;
        self.go(self.on, was.0 + x, was.1 + y);
        self.off = (self.off.0 + self.at.0 - was.0, self.off.1 + self.at.1 - was.1);
    }

    fn key(&mut self, k: Key, m: Mods) {
        let n = if m.shift { 10 } else { 1 };
        match k {
            Key::Left => self.step(-n, 0),
            Key::Right => self.step(n, 0),
            Key::Up => self.step(0, -n),
            Key::Down => self.step(0, n),
            _ => {}
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let Some((s, n)) = state().as_mut().and_then(|s| s.panes.iter().position(|p| p.h == h).map(|n| (s, n))) else { return DefWindowProcW(h, m, wp, lp) };
        match m {
            WM_MOUSEMOVE => s.pointer(n, lp as i16 as i32, (lp >> 16) as i16 as i32),
            WM_LBUTTONDOWN => {
                s.pointer(n, lp as i16 as i32, (lp >> 16) as i16 as i32);
                // The colour that is there now, not at the picture before.
                panel::draw_loupe();
                take();
            }
            WM_MOUSEWHEEL => {
                s.turned += (wp >> 16) as i16 as i32;
                let steps = s.turned / 120;
                s.turned -= steps * 120;
                let to = (s.level as i32 - steps).clamp(0, LEVELS.len() as i32 - 1) as usize;
                s.dirty |= to != s.level;
                s.level = to;
            }
            WM_KEYDOWN | WM_CHAR => match panel::typed(m, wp) {
                Some((Key::Escape, _)) => close(),
                Some((Key::Enter | Key::Char(' '), _)) => {
                    panel::draw_loupe();
                    take();
                }
                Some((k, m)) => s.key(k, m),
                None => {}
            },
            // The loupe is the pointer.
            WM_SETCURSOR => {
                SetCursor(null_mut());
                return 1;
            }
            WM_ACTIVATE => {
                if wp & 0xFFFF == WA_INACTIVE as usize {
                    PostMessageW(h, LOST, 0, 0);
                }
            }
            LOST => {
                let f = GetForegroundWindow();
                if !s.panes.iter().any(|p| p.h == f) {
                    close();
                }
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}
