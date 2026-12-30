//! The settings window. An ordinary window, which the window manager places as it does any other; only its frame is ours, as
//! that of programs that draw their own.
//!
//! `umbreon-ui` draws it and decides what a click means, `keep` makes true what is chosen in it. Nothing is left of it in memory
//! once closed.
use crate::panel::{self, Sheet};
use crate::{bar, clip, install, keep, later, sys, wall};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use umbreon_ui::canvas::*;
use umbreon_ui::font::Fonts;
use umbreon_ui::prefs::{self, Kind, S, Value};
use umbreon_ui::settings::{Ask, Settings, TALL, TOP, WIDE, mirror as say};
use umbreon_ui::style::*;
use umbreon_ui::theme::Source;
use umbreon_ui::ui::*;
use umbreon_win::clock::micros;
use umbreon_win::{rt, screen};
use strip_core::Rect;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Shell::{FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::TerminateProcess;
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const CLASS: *const u16 = w!("UmbreonSettings");
const T_CARET: usize = 1;
const T_TIP: usize = 2;
/// While Windows itself moves or stretches it: nothing else of ours would move otherwise.
const T_HELD: usize = 3;
/// How far from an edge it can be taken to stretch the window.
const EDGE: f32 = 6.0;
const LEAST: (f32, f32) = (760.0, 480.0);

struct Open {
    h: HWND,
    body: Settings,
    sheet: Option<Sheet>,
    /// Of what is in it, whatever the slider says while it is held.
    scale: f32,
    base: i64,
    dirty: bool,
    busy: bool,
    hits: Vec<(R, Id)>,
    hot: Option<Id>,
    was: Option<Id>,
    turned: f32,
    held: Option<Id>,
    tip: Option<Id>,
    inside: bool,
    /// The palettes people share were asked for before they were known.
    waits: bool,
}

static mut OPEN: Option<Open> = None;
/// The section seen last.
static mut LAST: usize = 0;

fn window() -> Option<&'static mut Open> {
    unsafe { (*(&raw mut OPEN)).as_mut() }
}

pub fn start() {
    unsafe {
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: CLASS, ..zeroed() };
        RegisterClassW(&c);
    }
}

pub fn is_open() -> bool {
    window().is_some()
}

pub fn busy() -> bool {
    window().is_some_and(|o| (o.dirty || o.busy) && unsafe { IsIconic(o.h) } == 0)
}

/// What it shows may be something else.
pub fn touch() {
    if let Some(o) = window() {
        o.dirty = true;
    }
}

/// Everything in it takes the scale that was chosen.
pub fn rescale() {
    if let Some(o) = window() {
        (o.scale, o.dirty) = (prefs::num(S::UiScale), true);
    }
}

/// `settings-open`, `settings-close` and `settings-toggle`, on this monitor and at this section.
pub fn command(what: &str, section: &str, out: usize) {
    match what {
        "settings-close" => shut(),
        "settings-toggle" if is_open() => shut(),
        _ => open(section, out),
    }
}

fn shut() {
    if let Some(o) = window() {
        unsafe { DestroyWindow(o.h) };
    }
}

pub fn open(section: &str, out: usize) {
    if let Some(o) = window() {
        o.body.go(section);
        o.dirty = true;
        return panel::keyboard(o.h);
    }
    keep::mirror();
    // Windows takes its time to say.
    later::run(install::starts, |on| {
        say(S::AtStart, Value::On(on));
        touch();
    });
    let mut body = Settings::default();
    body.go(umbreon_ui::prefs::SECTIONS[unsafe { LAST }].0);
    body.go(section);
    let m = screen::read();
    let i = if out < m.n { out } else { m.primary };
    let (k, on) = (m.dpi[i] as f32 / 96.0, m.work[i]);
    let px = |v: f32| (v * k + 0.5) as i32;
    let (w, h) = (px(WIDE).min(on.w()), px(TALL).min(on.h()));
    unsafe {
        let h = CreateWindowExW(0, CLASS, w!("Settings"), WS_OVERLAPPEDWINDOW, on.l + (on.w() - w) / 2, on.t + (on.h() - h) / 2, w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        OPEN = Some(Open {
            h,
            body,
            sheet: None,
            scale: prefs::num(S::UiScale),
            base: micros(),
            dirty: true,
            busy: false,
            hits: Vec::new(),
            hot: None,
            was: None,
            turned: -1e3,
            held: None,
            tip: None,
            inside: false,
            waits: false,
        });
        // Windows only draws the outline and the shadow of a window that has some frame left.
        DwmExtendFrameIntoClientArea(h, &MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 });
        // The frame is only asked about again when told that it changed.
        SetWindowPos(h, null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        panel::draw_options();
        ShowWindow(h, SW_SHOW);
        panel::keyboard(h);
        SetTimer(h, T_CARET, 530, None);
    }
    wall::catalogue();
}

/// Draws it if anything changed, and shows it.
pub fn frame(fonts: &mut Fonts, look: &Palette) {
    let Some(o) = window() else { return };
    o.dirty = false;
    let mut c: RECT = unsafe { zeroed() };
    unsafe { GetClientRect(o.h, &mut c) };
    let (w, h) = (c.right, c.bottom);
    if w < 1 || h < 1 {
        o.busy = false;
        return;
    }
    let now = o.now();
    let sheet = match o.sheet.take().filter(|s| (s.w, s.h) == (w, h)).or_else(|| Sheet::new(w, h)) {
        Some(s) => o.sheet.insert(s),
        None => return,
    };
    let k = unsafe { GetDpiForWindow(o.h) } as f32 / 96.0 * o.scale;
    o.hits.clear();
    let turn = way(now - o.turned, FAST);
    let mut u = Ui { c: Canvas::new(sheet.all(), w, h), f: fonts, p: look, k, hot: o.hot, was: o.was, turn, held: o.held, hits: &mut o.hits, now, busy: turn < 1.0, inside: 1.0 };
    let b = r(0.0, 0.0, w as f32, h as f32);
    o.body.draw(&mut u, b, &mut None_);
    if let Some(id) = o.tip
        && let Some(t) = o.body.tip(id)
        && let Some(q) = u.hits.iter().find(|h| h.1 == id).map(|h| h.0)
    {
        u.tip(&q, t, &b);
    }
    o.busy = u.busy;
    unsafe {
        let d = GetDC(o.h);
        sheet.blit(d);
        ReleaseDC(o.h, d);
    }
}

/// There are no pictures in it.
struct None_;
impl Pictures for None_ {
    fn get(&mut self, _: Pic, _: i32) -> Option<&Picture> {
        None
    }
}

/// The palettes people share are known.
pub fn known() {
    if let Some(o) = window().filter(|o| o.waits) {
        o.waits = false;
        o.palettes(S::Community);
    }
}

impl Open {
    fn now(&self) -> f32 {
        (micros() - self.base) as f32 / 1000.0
    }

    fn palettes(&mut self, s: S) {
        let from = match s {
            S::Builtin => Source::Builtin,
            S::Scheme => Source::Wallpaper,
            _ => Source::Community,
        };
        self.waits = from == Source::Community && panel::wall().community.is_empty();
        if self.waits {
            wall::catalogue();
        }
        let (title, all) = panel::wall().palettes(from);
        let now = self.now();
        self.body.offer(s, title, all, now);
        self.dirty = true;
    }

    fn act(&mut self, g: Go) {
        match g {
            Go::Stay => return,
            Go::Close => return unsafe { _ = PostMessageW(self.h, WM_CLOSE, 0, 0) },
            Go::Copy(s) => _ = clip::copy(&s),
            Go::Paste => {
                if let Some(t) = clip::text() {
                    let now = self.now();
                    self.body.paste(&t, now);
                }
            }
            Go::Settings(Ask::Changed(all, last)) => {
                keep::changed(&all, last);
                if last && all.contains(&S::UiScale) {
                    rescale();
                }
            }
            Go::Settings(Ask::Palettes(s)) => self.palettes(s),
            Go::Settings(Ask::Browse(s)) => browse(self.h, s),
            Go::Settings(Ask::Push(s)) => keep::push(s),
            _ => {}
        }
        self.dirty = true;
    }

    fn mouse(&mut self, m: u32, x: i32, y: i32, up: f32, fonts: &Fonts) {
        let now = self.now();
        let (x, y) = (x as f32, y as f32);
        // The last drawn is on top.
        let id = if m == WM_MOUSELEAVE { None } else { self.hits.iter().rev().find(|h| h.0.has(x, y)).map(|h| h.1) };
        if id != self.hot {
            (self.was, self.turned, self.hot, self.dirty, self.tip) = (self.hot, now, id, true, None);
            unsafe { SetTimer(self.h, T_TIP, 500, None) };
        }
        self.inside = m != WM_MOUSELEAVE;
        let mut a = At { f: fonts, now, x, y, id, held: self.held };
        let g = match m {
            WM_MOUSEMOVE => self.body.moved(&a),
            WM_LBUTTONDOWN => {
                unsafe { SetCapture(self.h) };
                (self.held, a.held, self.dirty, self.tip) = (id, id, true, None);
                self.body.press(&a)
            }
            WM_LBUTTONUP => {
                unsafe { ReleaseCapture() };
                self.dirty = true;
                let was = self.held.take();
                a.id = id.filter(|_| was == id);
                self.body.click(&a, false)
            }
            WM_RBUTTONUP => self.body.click(&a, true),
            WM_MOUSEWHEEL => self.body.wheel(&a, up),
            _ => Go::Stay,
        };
        self.act(g);
    }

    /// What of the frame is there, in the window's own pixels.
    fn part(&self, x: i32, y: i32) -> u32 {
        let mut c: RECT = unsafe { zeroed() };
        unsafe { GetClientRect(self.h, &mut c) };
        let e = (EDGE * unsafe { GetDpiForWindow(self.h) } as f32 / 96.0) as i32;
        if unsafe { IsZoomed(self.h) } == 0 {
            let side = |v: i32, end: i32| if v < e { 0 } else if v >= end - e { 2 } else { 1 };
            match (side(x, c.right), side(y, c.bottom)) {
                (0, 0) => return HTTOPLEFT,
                (1, 0) => return HTTOP,
                (2, 0) => return HTTOPRIGHT,
                (0, 1) => return HTLEFT,
                (2, 1) => return HTRIGHT,
                (0, 2) => return HTBOTTOMLEFT,
                (1, 2) => return HTBOTTOM,
                (2, 2) => return HTBOTTOMRIGHT,
                _ => {}
            }
        }
        let on = self.hits.iter().rev().find(|h| h.0.has(x as f32, y as f32)).map(|h| h.1);
        if on == Some(TOP) && self.held.is_none() { HTCAPTION } else { HTCLIENT }
    }
}

/// Windows' own window to choose a folder. It has a process of its own, `umbreon --folder WINDOW SETTING`: it brings half the
/// Explorer with it, and that would stay with the bar.
fn browse(owner: HWND, s: S) {
    unbrowse();
    unsafe { ASKS = rt::spawn(&format!("--folder {} {}", owner as usize, s.entry().path), 0) };
}

static mut ASKS: HANDLE = null_mut();

/// Not without the window it is asked for.
fn unbrowse() {
    unsafe {
        if !ASKS.is_null() {
            TerminateProcess(ASKS, 1);
            CloseHandle(core::mem::replace(&mut *(&raw mut ASKS), null_mut()));
        }
    }
}

/// `--folder`: asks, and tells the bar.
pub fn folder(rest: &str) -> u32 {
    let Some((owner, path)) = rest.trim().split_once(' ') else { return 1 };
    let owner = windows::Win32::Foundation::HWND(owner.parse::<usize>().unwrap_or(0) as _);
    let ask = || -> windows::core::Result<String> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            if S::named(path).is_some_and(|s| s.entry().kind == Kind::Picture) {
                // A picture, of the kinds Windows can read.
                let (name, kinds) = (sys::wide("Pictures"), sys::wide("*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp"));
                let f = [windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC { pszName: windows::core::PCWSTR(name.as_ptr()), pszSpec: windows::core::PCWSTR(kinds.as_ptr()) }];
                d.SetFileTypes(&f)?;
                d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)?;
            } else {
                d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
            }
            d.Show(Some(owner))?;
            let p = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            Ok(p.to_string().unwrap_or_default())
        }
    };
    // Closed without a choice: that is an error too.
    ask().map_or(1, |to| sys::ask(bar::CLASS, &format!("0 settings-folder {path} {to}")))
}

/// What was chosen there: the setting's name and the folder.
pub fn chosen(line: &str) {
    let Some((path, to)) = line.split_once(' ') else { return };
    if let (Some(o), Some(s)) = (window(), S::named(path)) {
        let g = o.body.found(s, to);
        o.act(g);
    }
}

/// WM_MOUSELEAVE, which windows-sys keeps with the common controls.
const WM_MOUSELEAVE: u32 = 0x02A3;

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let Some(o) = window().filter(|o| o.h == h) else {
            // No frame from the first moment on.
            return if m == WM_NCCALCSIZE && wp != 0 { 0 } else { DefWindowProcW(h, m, wp, lp) };
        };
        let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
        match m {
            WM_NCCALCSIZE if wp != 0 => {
                // Maximized by Windows itself, it would stick out of the screen by a frame.
                if IsZoomed(h) != 0 {
                    let p = &mut *(lp as *mut NCCALCSIZE_PARAMS);
                    let mut i: MONITORINFO = zeroed();
                    i.cbSize = size_of::<MONITORINFO>() as u32;
                    GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i);
                    p.rgrc[0] = i.rcWork;
                }
                return 0;
            }
            // Nothing of the old frame shows for an instant when it gets or loses the keyboard.
            WM_NCACTIVATE => return DefWindowProcW(h, m, wp, -1),
            WM_NCHITTEST => {
                let mut p = POINT { x, y };
                ScreenToClient(h, &mut p);
                return o.part(p.x, p.y) as LRESULT;
            }
            WM_GETMINMAXINFO => {
                let k = GetDpiForWindow(h) as f32 / 96.0;
                (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: (LEAST.0 * k) as i32, y: (LEAST.1 * k) as i32 };
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut p: PAINTSTRUCT = zeroed();
                let d = BeginPaint(h, &mut p);
                let mut c: RECT = zeroed();
                GetClientRect(h, &mut c);
                match o.sheet.as_ref().filter(|s| (s.w, s.h) == (c.right, c.bottom)) {
                    Some(s) => s.blit(d),
                    None => panel::draw_options(),
                }
                EndPaint(h, &p);
            }
            WM_SIZE => {
                o.dirty = true;
                InvalidateRect(h, null(), 0);
            }
            WM_DPICHANGED => {
                let r: Rect = screen::rect(&*(lp as *const RECT));
                SetWindowPos(h, null_mut(), r.l, r.t, r.w(), r.h(), SWP_NOZORDER | SWP_NOACTIVATE);
                o.dirty = true;
            }
            WM_ENTERSIZEMOVE => _ = SetTimer(h, T_HELD, 15, None),
            WM_EXITSIZEMOVE => _ = KillTimer(h, T_HELD),
            WM_KEYDOWN | WM_CHAR => {
                if let Some((k, m)) = panel::typed(m, wp) {
                    let now = o.now();
                    let g = o.body.key(k, m, now);
                    o.act(g);
                }
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSELEAVE => {
                if m == WM_MOUSEMOVE && !o.inside {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                }
                o.mouse(m, x, y, 0.0, panel::fonts());
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT { x, y };
                ScreenToClient(h, &mut p);
                o.mouse(m, p.x, p.y, (wp >> 16) as i16 as f32 / 120.0, panel::fonts());
            }
            WM_SETFOCUS | WM_KILLFOCUS => o.dirty = true,
            WM_TIMER => match wp {
                T_CARET => o.dirty |= o.body.blinks() && GetFocus() == h,
                T_TIP => {
                    KillTimer(h, T_TIP);
                    (o.tip, o.dirty) = (o.hot, true);
                }
                _ => {
                    if panel::moving() {
                        panel::frame();
                    }
                }
            },
            WM_CLOSE => {
                LAST = o.body.section();
                DestroyWindow(h);
            }
            WM_DESTROY => {
                OPEN = None;
                unbrowse();
                wall::uncatalogue();
                panel::fonts().forget();
                umbreon_win::rt::trim();
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}
