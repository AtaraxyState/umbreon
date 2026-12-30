//! The overview on the screen. `umbreon-ui` says what goes where; Windows' own miniatures do the rest: it draws the windows,
//! the desktop and our sheet of small things at the place and size we ask, without a copy of them ever coming here.
//!
//! Nothing is left of it once closed. Real windows stay under it, where they should be, so that the last picture of the
//! closing is what lies beneath.
use crate::panel::{self, Sheet};
use crate::{bar, center, later, osd, pic, sys, toasts, wall};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::zeroed;
use core::ptr::{null, null_mut};
use umbreon_ui::canvas::Picture;
use umbreon_ui::edit::Key;
use umbreon_ui::font::Fonts;
use umbreon_ui::over::{self as ui, Id, Layer, Over, Say, Scene, Src};
use umbreon_win::clock::micros;
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::ValidateRect;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

/// From windows-sys' "system services".
const MK_SHIFT: usize = 4;
/// The name of Windows' own task view. Browsers stop drawing windows that are covered or off screen, except while a window
/// of this class shows: their miniatures would be still otherwise.
const CLASS: *const u16 = w!("MultitaskingViewFrame");
const SHEET: *const u16 = w!("UmbreonSheet");
const LOST: u32 = WM_APP + 1;
const T_KEYBOARD: usize = 1;

struct Pane {
    h: HWND,
    at: Rect,
    k: f32,
    /// The sheet of small things, in a window of its own outside the desktop.
    under: HWND,
    out: Rect,
    sheet: Sheet,
    parts: ui::Sheet,
    shown: Vec<(isize, Layer)>,
}

struct State {
    over: Over,
    panes: Vec<Pane>,
    desk: HWND,
    /// The top left corner of all monitors together.
    corner: (i32, i32),
    last: i64,
    moves: bool,
    /// Something is to be placed again; words may have changed too.
    dirty: bool,
    words: bool,
    /// Where the carried window is, to be said once per picture.
    above: Option<(usize, usize, i32, i32)>,
    /// Part of a notch of the wheel.
    turned: i32,
    names: HWINEVENTHOOK,
    /// How many pictures were made, and the longest one took, for the log.
    pictures: u32,
    longest: i64,
}

static mut STATE: Option<State> = None;
/// The wallpaper of each monitor, by its place.
static mut WALLS: Vec<(Rect, Vec<u16>)> = Vec::new();

fn state() -> Option<&'static mut State> {
    unsafe { (*(&raw mut STATE)).as_mut() }
}

pub fn start() {
    unsafe {
        let inst = GetModuleHandleW(null());
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: CLASS, ..zeroed() };
        RegisterClassW(&c);
        let c = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: inst, lpszClassName: SHEET, ..zeroed() };
        RegisterClassW(&c);
    }
}

pub fn busy() -> bool {
    state().is_some_and(|s| s.dirty || s.moves || s.words)
}

// ---- the blurred desktop ----

fn name(n: usize) -> String {
    format!("backdrop-{n}.raw")
}

/// The size it is kept at, for a monitor.
fn small(r: &Rect) -> (i32, i32) {
    (r.w() / ui::SMALLER, r.h() / ui::SMALLER)
}

fn blurred(n: usize, file: &[u16], r: &Rect, k: f32) -> Option<Picture> {
    let (w, h) = small(r);
    pic::made(file, w, h, &name(n), (k * 100.0) as u64, |p| ui::backdrop(&p, k))
}

/// Finds the wallpapers and makes what is missing, aside. Then the overview has everything at hand.
pub fn prepare() {
    let m = umbreon_win::screen::read();
    let mons: Vec<(Rect, f32)> = (0..m.n).map(|i| (m.rect[i], m.dpi[i] as f32 / 96.0)).collect();
    later::run(
        move || {
            let walls = walls(&mons);
            for (n, (r, file)) in walls.iter().enumerate() {
                blurred(n, file, r, mons[n].1);
            }
            walls
        },
        |walls| unsafe { WALLS = walls },
    );
}

fn walls(mons: &[(Rect, f32)]) -> Vec<(Rect, Vec<u16>)> {
    let usual = center::wallpaper().unwrap_or_default();
    let seen = wall::shown();
    mons.iter().map(|m| (m.0, seen.iter().find(|s| (s.0.l, s.0.t) == (m.0.l, m.0.t)).map_or_else(|| usual.clone(), |s| sys::wide(&s.1)))).collect()
}

// ---- opening and closing ----

/// From the window manager: "open" or "scene" with what there is below, "shut", "keys", "hint ...".
pub fn command(line: &str) {
    let (what, rest) = line.split_once('\n').unwrap_or((line, ""));
    match (what, state()) {
        ("open", None) => {
            let made = Scene::read(rest).is_some_and(open);
            if !made {
                sys::send("over-gone");
            }
        }
        ("open" | "scene", Some(s)) => {
            if let Some(scene) = Scene::read(rest) {
                s.over.update(scene);
                (s.words, s.dirty) = (true, true);
            }
            if what == "open" {
                s.over.open(true);
                s.keyboard();
            }
        }
        ("shut", Some(s)) => {
            s.over.open(false);
            s.dirty = true;
        }
        ("shut", None) => _ = sys::send("over-gone"),
        ("keys", Some(s)) => s.keyboard(),
        (w, Some(s)) if w.starts_with("hint ") => {
            let v: Vec<i32> = w.split(' ').skip(1).filter_map(|v| v.parse().ok()).collect();
            if let [o, n, more @ ..] = &v[..] {
                s.over.hint(*o as usize, *n as usize, if let [x, y, w, h] = more { Some(Rect::at(*x, *y, *w, *h)) } else { None });
                s.dirty = true;
            }
        }
        _ => {}
    }
}

fn open(scene: Scene) -> bool {
    unsafe {
        let inst = GetModuleHandleW(null());
        let corner = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let (right, bottom) = (corner.0 + GetSystemMetrics(SM_CXVIRTUALSCREEN), corner.1 + GetSystemMetrics(SM_CYVIRTUALSCREEN));
        let mut panes = Vec::new();
        for (n, m) in scene.screens.iter().enumerate() {
            let r = m.at;
            // The backdrop as it was made in advance. Without it the plain desktop does.
            let file = (*(&raw const WALLS)).iter().find(|w| w.0 == r).map(|w| w.1.clone());
            let back = file.and_then(|f| {
                let (w, h) = small(&r);
                pic::ready(&f, w, h, &name(n), (m.k * 100.0) as u64)
            });
            let mut parts = ui::Sheet::new(back.as_ref().map(|b| (b.w, b.h)), (640.0 * m.k) as i32);
            // Enough for a dozen windows. It grows by itself.
            let high = parts.h + (400.0 * m.k) as i32;
            let Some(mut sheet) = Sheet::new(parts.w, high) else { return false };
            parts.h = parts.h.min(high);
            if let Some(b) = &back {
                parts.lay(b, sheet.all());
            }
            let out = Rect::at(right + 200, bottom + 200 + n as i32 * 100, sheet.w, sheet.h);
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let under = CreateWindowExW(ex, SHEET, null(), WS_POPUP, out.l, out.t, out.w(), out.h(), null_mut(), null_mut(), inst, null());
            // Windows keeps no picture of this one: there is nothing in it but miniatures.
            let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP;
            let h = CreateWindowExW(ex, CLASS, w!("Umbreon"), WS_POPUP, r.l, r.t, r.w(), r.h(), null_mut(), null_mut(), inst, null());
            let yes: i32 = 1;
            DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED as u32, (&raw const yes).cast(), 4);
            panes.push(Pane { h, at: r, k: m.k, under, out, sheet, parts, shown: Vec::new() });
        }
        STATE = Some(State {
            over: Over::new(scene),
            panes,
            desk: FindWindowW(w!("Progman"), null()),
            corner,
            last: micros(),
            moves: true,
            dirty: true,
            words: true,
            above: None,
            turned: 0,
            names: SetWinEventHook(EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE, null_mut(), Some(renamed), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS),
            pictures: 0,
            longest: 0,
        });
        let s = state().unwrap();
        // All in place before it is seen: closed, it looks like what it covers.
        s.place(panel::fonts(), true);
        for p in &s.panes {
            ShowWindow(p.under, SW_SHOWNOACTIVATE);
            ShowWindow(p.h, SW_SHOWNOACTIVATE);
        }
        bar::raise();
        osd::raise();
        toasts::raise();
        s.keyboard();
        s.last = micros();
        true
    }
}

/// Everything goes. The window manager is told, for it to stop describing.
fn gone() {
    unsafe {
        if let Some(s) = (*(&raw mut STATE)).take() {
            UnhookWinEvent(s.names);
            note!("vue d'ensemble : {} images, la plus longue à faire {} ms\r\n", s.pictures, s.longest / 1000);
            for p in s.panes {
                p.shown.iter().for_each(|t| _ = DwmUnregisterThumbnail(t.0));
                DestroyWindow(p.h);
                DestroyWindow(p.under);
            }
            sys::send("over-gone");
        }
    }
}

/// Monitors came, went or changed.
pub fn screens() {
    gone();
    prepare();
}

/// True for a window of the overview.
pub fn is_ours(h: HWND) -> bool {
    state().is_some_and(|s| s.panes.iter().any(|p| p.h == h))
}

unsafe extern "system" fn renamed(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW && let Some(s) = state() {
        s.words |= s.over.has(h as Id);
    }
}

fn title(id: Id) -> String {
    let mut b = [0u16; 200];
    let n = unsafe { InternalGetWindowText(id as HWND, b.as_mut_ptr(), 200) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

impl State {
    fn keyboard(&self) {
        if let Some(p) = self.panes.get(self.over.scene.focused) {
            panel::keyboard(p.h);
        }
    }

    /// One picture. True when it was the last.
    fn frame(&mut self, fonts: &mut Fonts) -> bool {
        let now = micros();
        let dt = if self.moves { ((now - self.last) as f64 / 1e6).clamp(0.0005, 0.1) } else { 0.004 };
        (self.last, self.dirty) = (now, false);
        self.moves = self.over.step(dt);
        if self.over.gone() {
            return true;
        }
        if let Some((o, n, x, y)) = self.above.take() {
            sys::send(&format!("over-above {o} {n} {x} {y}"));
        }
        let words = core::mem::take(&mut self.words);
        self.place(fonts, words);
        (self.pictures, self.longest) = (self.pictures + 1, self.longest.max(micros() - now));
        false
    }

    fn place(&mut self, fonts: &mut Fonts, words: bool) {
        for (o, p) in self.panes.iter_mut().enumerate() {
            if o >= self.over.scene.screens.len() {
                break;
            }
            let mut whole = p.shown.is_empty();
            if words {
                self.over.furnish(o, &mut p.parts, fonts, &mut title);
                if p.parts.h > p.sheet.h {
                    // Same width: what is there keeps its place.
                    let Some(mut more) = Sheet::new(p.sheet.w, p.parts.h + (150.0 * p.k) as i32) else { continue };
                    let n = p.sheet.all().len();
                    more.all()[..n].copy_from_slice(p.sheet.all());
                    (p.sheet, whole) = (more, true);
                    p.out = Rect::at(p.out.l, p.out.t, p.sheet.w, p.sheet.h);
                }
            }
            let changed = self.over.draw(o, &mut p.parts, fonts, p.sheet.all());
            match changed {
                _ if whole => p.sheet.show(p.under, &p.out),
                Some(r) => p.sheet.touch(p.under, &p.out, &r),
                None => {}
            }
            let layers = self.over.layers(o, &p.parts);
            p.show(layers, self.desk, (p.at.l - self.corner.0, p.at.t - self.corner.1));
        }
    }

    fn said(&mut self, s: Say) {
        self.dirty |= s != Say::Nothing;
        let line = match s {
            Say::Nothing | Say::Draw => {
                self.words |= s == Say::Draw;
                return;
            }
            Say::Shut => "over-shut".into(),
            Say::Focus(id) => format!("over-focus {id}"),
            Say::Go(o, n) => format!("over-go {o} {n}"),
            Say::Close(id) => format!("over-close {id}"),
            Say::Step(o, d) => format!("over-step {o} {d}"),
            Say::Side(o, d) => format!("over-side {o} {d}"),
            Say::Arrow(k) => format!("over-arrow {}", match k { Key::Left => "left", Key::Right => "right", Key::Up => "up", _ => "down" }),
            Say::Lift(id) => format!("over-lift {id}"),
            Say::Above(o, n, x, y) => {
                self.above = Some((o, n, x, y));
                return;
            }
            Say::Drop(o, n, at, c) => format!("over-drop {o} {n} {} {} {} {}", at.0, at.1, c.0, c.1),
            Say::Between(o, n) => format!("over-between {o} {n}"),
            Say::Back => "over-back".into(),
        };
        self.above = None;
        sys::send(&line);
    }
}

impl Pane {
    /// Has Windows show exactly these, in this order. Only what changed is said again.
    fn show(&mut self, layers: Vec<Layer>, desk: HWND, corner: (i32, i32)) {
        let source = |s: Src| match s {
            Src::Desk => desk,
            Src::Sheet => self.under,
            Src::Win(id) => id as HWND,
        };
        // The order is that of registration, so from the first difference on they are all made again. The old ones go last,
        // for nothing to be missing in between.
        let same = self.shown.iter().zip(&layers).take_while(|(a, b)| a.1.src == b.src).count();
        let old: Vec<isize> = self.shown.drain(same..).map(|t| t.0).collect();
        for (i, l) in layers.into_iter().enumerate() {
            let new = i >= self.shown.len();
            if new {
                let mut t = 0;
                unsafe { DwmRegisterThumbnail(self.h, source(l.src), &mut t) };
                self.shown.push((t, l));
            } else if self.shown[i].1 == l {
                continue;
            }
            self.shown[i].1 = l;
            let from = if l.src == Src::Desk { l.from.shift(corner.0, corner.1) } else { l.from };
            let rect = |r: &Rect| RECT { left: r.l, top: r.t, right: r.r, bottom: r.b };
            let whole = from.w() <= 0;
            let p = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE | if whole { 0 } else { DWM_TNP_RECTSOURCE },
                rcDestination: rect(&l.to),
                rcSource: rect(&from),
                opacity: l.alpha,
                fVisible: (l.alpha > 0) as i32,
                fSourceClientAreaOnly: 0,
            };
            unsafe { DwmUpdateThumbnailProperties(self.shown[i].0, &p) };
        }
        old.iter().for_each(|t| unsafe { _ = DwmUnregisterThumbnail(*t) });
    }
}

pub fn frame(fonts: &mut Fonts) {
    if state().is_some_and(|s| s.frame(fonts)) {
        gone();
        // The wallpaper may have changed without a word: next time it is ready.
        prepare();
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let Some(s) = state() else { return DefWindowProcW(h, m, wp, lp) };
        let Some(at) = s.panes.iter().find(|p| p.h == h).map(|p| p.at) else { return DefWindowProcW(h, m, wp, lp) };
        let (x, y) = (at.l + lp as i16 as i32, at.t + (lp >> 16) as i16 as i32);
        match m {
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
            WM_ERASEBKGND => return 1,
            WM_PAINT => _ = ValidateRect(h, null()),
            // Taking the keyboard would put it above the bar.
            WM_WINDOWPOSCHANGING if IsWindowVisible(h) != 0 => (*(lp as *mut WINDOWPOS)).flags |= SWP_NOZORDER,
            WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN => {
                SetCapture(h);
                let r = s.over.press(x, y, m == WM_LBUTTONDOWN);
                s.said(r);
            }
            WM_LBUTTONUP | WM_MBUTTONUP | WM_RBUTTONUP => {
                let r = s.over.release(x, y, m == WM_LBUTTONUP);
                ReleaseCapture();
                s.said(r);
            }
            WM_MOUSEMOVE => {
                let r = s.over.moved(x, y);
                s.said(r);
            }
            WM_CAPTURECHANGED => {
                let r = s.over.lost();
                s.said(r);
            }
            WM_MOUSEWHEEL => {
                let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
                let n = sys::notches(&mut s.turned, (wp >> 16) as i16 as i32);
                for _ in 0..n.abs() {
                    let r = s.over.wheel(x, y, n > 0, wp & MK_SHIFT != 0);
                    s.said(r);
                }
            }
            WM_KEYDOWN => {
                let digit = match wp as u16 {
                    c @ 0x30..=0x39 => Some(c as u8 as char),
                    c @ VK_NUMPAD0..=VK_NUMPAD9 => Some((b'0' + (c - VK_NUMPAD0) as u8) as char),
                    _ => None,
                };
                let r = match digit {
                    Some(c) => s.over.digit(c),
                    None => panel::typed(m, wp).map_or(Say::Nothing, |(k, m)| s.over.key(k, m)),
                };
                s.said(r);
            }
            WM_ACTIVATE => {
                if wp & 0xFFFF == WA_INACTIVE as usize {
                    PostMessageW(h, LOST, 0, 0);
                }
            }
            // A new window took the keyboard. One of our own panels may keep it.
            LOST => {
                let mut pid = 0;
                GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
                if s.over.opening() && pid != windows_sys::Win32::System::Threading::GetCurrentProcessId() {
                    SetTimer(h, T_KEYBOARD, 150, None);
                }
            }
            WM_TIMER => {
                KillTimer(h, T_KEYBOARD);
                if s.over.opening() && !is_ours(GetForegroundWindow()) {
                    s.keyboard();
                }
            }
            WM_CLOSE => s.said(Say::Shut),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}
