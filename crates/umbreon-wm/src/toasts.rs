//! The pile of notifications at the top right of every monitor. Its windows exist only while there is something in it.
use crate::panel::{self, Sheet};
use crate::{inbox, keep, sys};
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use umbreon_ui::canvas::*;
use umbreon_ui::edit::Key;
use umbreon_ui::font::Fonts;
use umbreon_ui::prefs::{S, num, on};
use umbreon_ui::style::*;
use umbreon_ui::toast::*;
use umbreon_ui::ui::*;
use umbreon_win::clock::micros;
use umbreon_win::screen;
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const CLASS: *const u16 = w!("UmbreonToast");
const T_LINE: usize = 1;
const T_CARET: usize = 2;
const LOST: u32 = WM_APP + 1;

struct Pane {
    h: HWND,
    /// It grows from this edge: its top, or its bottom at the bottom of the screen.
    r: Rect,
    k: f32,
    sheet: Sheet,
    hits: Vec<(R, Id)>,
    inside: bool,
}

#[derive(Default)]
struct Art(BTreeMap<(Pic, i32), Option<Picture>>);

impl Pictures for Art {
    fn get(&mut self, p: Pic, size: i32) -> Option<&Picture> {
        let size = if matches!(p, Pic::Art(_)) { 0 } else { size };
        self.0.entry((p, size)).or_insert_with(|| inbox::picture(p)).as_ref()
    }
}

struct State {
    pile: Toasts,
    panes: Vec<Pane>,
    art: Art,
    /// The moment times are counted from.
    base: i64,
    hot: Option<Id>,
    was: Option<Id>,
    turned: f32,
    held: Option<Id>,
    /// All to be drawn again, or only the lines that shrink.
    dirty: bool,
    lines: bool,
    moves: bool,
}

static mut STATE: Option<State> = None;

fn state() -> &'static mut State {
    unsafe {
        (*(&raw mut STATE)).get_or_insert_with(|| State {
            pile: Toasts::default(),
            panes: Vec::new(),
            art: Art::default(),
            base: 0,
            hot: None,
            was: None,
            turned: -1e3,
            held: None,
            dirty: false,
            lines: false,
            moves: false,
        })
    }
}

pub fn start() {
    unsafe {
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: CLASS, ..zeroed() };
        RegisterClassW(&c);
    }
}

pub fn busy() -> bool {
    let s = state();
    s.dirty || s.lines || s.moves
}

/// To be drawn again: the colours changed.
pub fn touch() {
    let s = state();
    s.dirty = !s.panes.is_empty();
}

impl State {
    fn now(&self) -> f32 {
        (micros() - self.base) as f32 / 1000.0
    }

    fn open(&mut self) {
        let m = screen::read();
        self.base = micros();
        let mut room = f32::MAX;
        let only = on(S::NoteFollow).then(crate::bar::front);
        for i in (0..m.n).filter(|i| only.is_none_or(|n| n == *i)) {
            let k = keep::scale(m.dpi[i]) * num(S::NoteScale);
            let px = |v: f32| (v * k + 0.5) as i32;
            let away = |s: S| (num(s) * m.dpi[i] as f32 / 96.0 + 0.5) as i32;
            let (mon, w, (x, y)) = (m.rect[i], px(width()), corner());
            let left = match x {
                -1 => mon.l + away(S::NoteX),
                1 => mon.r - away(S::NoteX) - w,
                _ => mon.l + (mon.w() - w) / 2,
            };
            let free = crate::taskbar::room(&mon, m.dpi[i] as f64 / 96.0);
            let r = Rect::at(left, if y > 0 { free.b - away(S::NoteY) - 1 } else { free.t + away(S::NoteY) }, w, 1);
            room = room.min((free.h() - away(S::NoteY) - px(MD)) as f32 / k);
            let Some(sheet) = Sheet::new(w, 1) else { continue };
            let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let h = unsafe { CreateWindowExW(ex, CLASS, null(), WS_POPUP, r.l, r.t, w, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null()) };
            self.panes.push(Pane { h, r, k, sheet, hits: Vec::new(), inside: false });
        }
        self.pile = Toasts::new(room, self.k());
        (self.hot, self.was, self.held, self.turned) = (None, None, None, -1e3);
    }

    fn k(&self) -> f32 {
        self.panes.iter().map(|p| p.k).fold(1.0, f32::max)
    }

    fn shut(&mut self) {
        for p in self.panes.drain(..) {
            unsafe { DestroyWindow(p.h) };
        }
        self.art.0.clear();
        (self.pile, self.dirty, self.lines, self.moves) = (Toasts::default(), false, false, false);
    }

    fn said(&mut self, s: Say, pane: HWND) {
        match s {
            Say::Nothing => return,
            // In its turn: this pile is in use.
            Say::Closed(id) if !on(S::NoteKeep) => crate::later::here(move || inbox::drop([id].into())),
            Say::Draw | Say::Closed(_) => {}
            Say::Opened(id) => {
                unsafe { AllowSetForegroundWindow(ASFW_ANY) };
                inbox::answer(id, None, None);
            }
            Say::Answered(id, n, text) => {
                unsafe { AllowSetForegroundWindow(ASFW_ANY) };
                inbox::answer(id, Some(n), text);
            }
            Say::Typing => unsafe {
                panel::keyboard(pane);
                SetTimer(pane, T_CARET, 530, None);
                self.pile.lit = true;
            },
        }
        // Whoever had the keyboard gets it back.
        if !self.pile.typing() && unsafe { GetForegroundWindow() } == pane {
            sys::send("bar-done");
        }
        self.dirty = true;
    }

    fn frame(&mut self, fonts: &mut Fonts, look: &Palette) {
        let now = self.now();
        let before = self.pile.len();
        let pace = self.pile.step(now, self.k());
        if self.pile.len() != before {
            crate::center::notes();
        }
        if self.pile.is_empty() {
            self.shut();
            fonts.forget();
            return;
        }
        let turn = way(now - self.turned, FAST);
        let whole = self.dirty || self.moves || pace.moves;
        (self.moves, self.dirty, self.lines) = (pace.moves || turn < 1.0, false, false);
        let high = self.pile.height();
        for p in &mut self.panes {
            let need = (high * p.k + 0.5) as i32;
            let mut whole = whole;
            if need > p.sheet.h || need < p.sheet.h / 2 {
                let Some(s) = Sheet::new(p.sheet.w, need.max(1)) else { continue };
                (p.sheet, p.r, whole) = (s, if corner().1 > 0 { Rect::new(p.r.l, p.r.b - need.max(1), p.r.r, p.r.b) } else { Rect::at(p.r.l, p.r.t, p.r.w(), need.max(1)) }, true);
            }
            let (w, h) = (p.sheet.w, p.sheet.h);
            let rows = if whole { Vec::new() } else { self.pile.shrinking(p.k, h) };
            let px = p.sheet.all();
            if whole {
                px.fill(0);
                p.hits.clear();
            }
            rows.iter().for_each(|(a, b)| px[(a * w) as usize..(b * w) as usize].fill(0));
            let mut u = Ui { c: Canvas::new(px, w, h), f: fonts, p: look, k: p.k, hot: self.hot, was: self.was, turn, held: self.held, hits: &mut p.hits, now, busy: false, inside: 1.0 };
            self.pile.draw(&mut u, r(0.0, 0.0, w as f32, h as f32), &mut self.art, !whole);
            if whole {
                p.sheet.show(p.h, &p.r);
            }
            for (a, b) in rows {
                p.sheet.touch(p.h, &p.r, &Rect { l: 0, t: a, r: w, b });
            }
            if unsafe { IsWindowVisible(p.h) } == 0 {
                unsafe { ShowWindow(p.h, SW_SHOWNOACTIVATE) };
            }
        }
        // Cards moved below the pointer, which did not.
        if whole && !self.moves && let Some(h) = self.panes.iter().find(|p| p.inside).map(|p| p.h) {
            let mut at = POINT { x: 0, y: 0 };
            unsafe {
                GetCursorPos(&mut at);
                ScreenToClient(h, &mut at);
                PostMessageW(h, WM_MOUSEMOVE, 0, ((at.y as u32) << 16 | at.x as u32 & 0xFFFF) as LPARAM);
            }
        }
        if let (Some(ms), Some(p)) = (pace.next, self.panes.first()) {
            unsafe { SetTimer(p.h, T_LINE, (ms as u32).max(16), None) };
        }
    }

    fn mouse(&mut self, pane: HWND, m: u32, x: i32, y: i32) {
        let now = self.now();
        let Some(p) = self.panes.iter_mut().find(|p| p.h == pane) else { return };
        let id = if m == WM_MOUSELEAVE { None } else { p.hits.iter().rev().find(|h| h.0.has(x as f32, y as f32)).map(|h| h.1) };
        p.inside = m != WM_MOUSELEAVE;
        if id != self.hot {
            (self.was, self.turned, self.hot, self.dirty) = (self.hot, now, id, true);
            self.pile.hover(id, now);
        }
        match m {
            WM_LBUTTONDOWN => (self.held, self.dirty) = (id, true),
            WM_LBUTTONUP | WM_RBUTTONUP => {
                let was = self.held.take();
                self.dirty = true;
                if let Some(id) = id.filter(|_| m == WM_RBUTTONUP || was == id) {
                    let s = self.pile.click(id, m == WM_RBUTTONUP, now);
                    self.said(s, pane);
                }
            }
            _ => {}
        }
    }

    fn key(&mut self, pane: HWND, k: Key, m: umbreon_ui::edit::Mods) {
        let now = self.now();
        let s = match k {
            Key::Char('v') if m.ctrl => {
                if let Some(t) = crate::clip::text() {
                    self.pile.paste(&t);
                }
                Say::Draw
            }
            Key::Char('c') if m.ctrl => {
                let t = self.pile.selected();
                if !t.is_empty() {
                    crate::clip::copy(&t);
                }
                Say::Nothing
            }
            _ => self.pile.key(k, m, now),
        };
        self.pile.lit = true;
        self.said(s, pane);
    }
}

/// Shows this one, in place of `old` if that one is still there.
pub fn add(mut t: Toast, old: Option<u32>, art: Option<Picture>) {
    let s = state();
    if s.panes.is_empty() {
        s.open();
    }
    s.art.0.retain(|k, _| !matches!(k.0, Pic::Note(i) | Pic::Art(i) if i == t.id));
    if let Some(p) = art {
        t.art = Some((p.w as f32, p.h as f32));
        s.art.0.insert((Pic::Art(t.id), 0), Some(p));
    }
    let now = s.now();
    s.pile.add(t, old, panel::fonts(), now);
    s.dirty = true;
}

pub fn has(id: u32) -> bool {
    state().pile.has(id)
}

pub fn close(id: u32) {
    let s = state();
    if s.pile.has(id) {
        let now = s.now();
        s.pile.close(id, now);
        s.dirty = true;
    }
}

/// Not to be disturbed any more: they all leave.
pub fn clear() {
    let s = state();
    let now = s.now();
    s.pile.clear(now);
    s.dirty = !s.panes.is_empty();
}

/// Above everything again.
pub fn raise() {
    state().panes.iter().for_each(|p| panel::raise(p.h));
}

/// Monitors came, went or changed.
pub fn screens() {
    let s = state();
    if !s.panes.is_empty() {
        let (pile, base) = (core::mem::take(&mut s.pile), s.base);
        s.shut();
        s.open();
        let (room, k) = (s.pile.room, s.k());
        (s.pile, s.base) = (pile, base);
        (s.pile.room, s.pile.k, s.dirty) = (room, k, true);
        let now = s.now();
        s.pile.measure(panel::fonts(), now);
    }
}

pub fn frame(fonts: &mut Fonts, look: &Palette) {
    state().frame(fonts, look);
}

/// WM_MOUSELEAVE, which windows-sys keeps with the common controls.
const WM_MOUSELEAVE: u32 = 0x02A3;

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let s = state();
        match m {
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSELEAVE => {
                if m == WM_MOUSEMOVE && s.panes.iter().any(|p| p.h == h && !p.inside) {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                }
                s.mouse(h, m, lp as i16 as i32, (lp >> 16) as i16 as i32);
            }
            WM_KEYDOWN | WM_CHAR => {
                if let Some((k, m)) = panel::typed(m, wp) {
                    s.key(h, k, m);
                }
            }
            WM_ACTIVATE => {
                if wp & 0xFFFF == WA_INACTIVE as usize {
                    PostMessageW(h, LOST, 0, 0);
                }
            }
            LOST => {
                if GetForegroundWindow() != h && s.pile.typing() {
                    let now = s.now();
                    s.pile.leave(now);
                    s.dirty = true;
                }
            }
            WM_TIMER if wp == T_LINE => {
                KillTimer(h, T_LINE);
                s.lines = true;
            }
            WM_TIMER if wp == T_CARET => {
                if s.pile.typing() {
                    (s.pile.lit, s.dirty) = (!s.pile.lit, true);
                } else {
                    KillTimer(h, T_CARET);
                }
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}
