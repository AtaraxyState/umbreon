//! The bar at an edge of each monitor, as Noctalia's. Its own process (`--bar`), started and watched by the guard: if it breaks,
//! no window is lost.
//!
//! `umbreon-ui` draws it. It sleeps until something it shows changes: the window manager posts the state of the workspaces,
//! Windows posts volume, network and icons, and one timer a minute moves the clock.
use crate::sound::{self, Sound};
use crate::{annotate, audio, blue, boards, center, clip, corners, day, files, inbox, keep, later, lights, media, monitor, mouse, net, options, osd, over, panel, pick, quick, shot, sys, taskbar, toasts, tray, wall, zoom};
use umbreon_ui::control::{Act, Play};
use umbreon_ui::icons;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::{size_of, take, zeroed};
use core::ptr::{null, null_mut};
use umbreon_ui::bar::*;
use umbreon_ui::canvas::*;
use umbreon_ui::font::Fonts;
use umbreon_ui::prefs::{self, S};
use umbreon_ui::style::{FAST, NORMAL, Palette};
use umbreon_ui::ui::{Id, Move, Pic, Pictures, Tip, Ui};
use umbreon_win::clock::micros;
use umbreon_win::screen;
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::Networking::WinSock::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Power::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

/// The window the others talk to.
pub const CLASS: *const u16 = w!("UmbreonBar");
const STRIP: *const u16 = w!("UmbreonStrip");
/// Shadows and explanations: the mouse goes through them.
const GHOST: *const u16 = w!("UmbreonGhost");
/// From the window manager. wParam: monitor | workspace shown << 8 | how many << 16 | full screen << 24 | has the focus << 25.
/// lParam: one bit per workspace with windows.
pub const SPACES: u32 = WM_APP + 10;
const SOUND: u32 = WM_APP + 11; // and + 12: another output
const ICONS: u32 = WM_APP + 13;
const LINK: u32 = WM_APP + 14;
/// The list of programs was made again.
pub const APPS: u32 = WM_APP + 16;
/// Something done aside is ready.
const DONE: u32 = WM_APP + 18;
/// The lists of files are up to date.
pub const FILES: u32 = WM_APP + 19;
/// Something waits in `ASKED`.
const ASK: u32 = WM_APP + 17;
/// From the keyboard's thread: a key that stays on, and whether it is.
pub const LOCKED: u32 = WM_APP + 20;
/// The level of the microphone; and + 22: it is another one.
const MIC: u32 = WM_APP + 21;
const T_CLOCK: usize = 1;
const T_SCREENS: usize = 2;
const T_TIP: usize = 3;
const T_SHELL: usize = 4;
const T_APPS: usize = 5;
const T_NOTE: usize = 6;
const T_PLAYERS: usize = 7;
const T_DEVICES: usize = 8;
const T_FRIENDS: usize = 9;
const T_FILES: usize = 10;
// 11 is `keep::T_SAVE`.
pub const T_ROTATE: usize = 12;
const T_TRACK: usize = 13;
const T_MONITOR: usize = 14;
const T_AWAY: usize = 15;

/// While the bar is away: so much of the edge of the screen brings it back, in pixels.
const EDGE: i32 = 3;
/// How long another workspace shows it, in milliseconds.
const PEEK: u32 = 1500;

struct Strip {
    h: HWND,
    /// The shadow, which must not take clicks from what is below.
    under: HWND,
    r: Rect,
    /// The bar itself, without what hangs below its ends, and how far it is from the edge of the screen.
    low: i32,
    off: i32,
    k: f32,
    /// Only while something moves.
    sheet: Option<panel::Sheet>,
    hits: Vec<(R, Id)>,
    hot: Option<Id>,
    spaces: Spaces,
    /// A window covers the whole monitor.
    full: bool,
    /// A panel hangs from it: it shows even over a window that covers the monitor.
    lifted: bool,
    /// The pointer is on it; and it stays until the timer says otherwise.
    inside: bool,
    stays: bool,
    /// It hides beyond the edge of the screen, or is on its way there. How far it was when it began, and is.
    away: bool,
    from: f32,
    gone: f32,
    run: Move,
    motion: Motion,
    dirty: bool,
    busy: bool,
}

/// The explanation on screen.
struct Told {
    h: HWND,
    r: Rect,
    strip: usize,
    id: Id,
    tip: Tip,
    sheet: panel::Sheet,
    /// How visible it was when it began to appear or to go, and is.
    from: f32,
    shown: f32,
    coming: bool,
    run: Move,
}

static mut ME: HWND = null_mut();

/// The window that hears of everything.
pub fn me() -> HWND {
    unsafe { ME }
}
static mut STRIPS: Vec<Strip> = Vec::new();
static mut SHOWN: Shown =
    Shown { clock: String::new(), media: None, tray: Vec::new(), unread: false, quiet: false, net: Net::Off, net_name: String::new(), blue: None, sound: None, battery: None, light: None, monitor: None, more: More::NONE };
/// On the mains, for a computer with a battery.
static mut MAINS: Option<bool> = None;
static mut NET: Option<net::Link> = None;
static mut TOLD: Option<Told> = None;
static mut LEVELS: Vec<mouse::Level> = Vec::new();
static mut ASKED: Vec<String> = Vec::new();
/// Time 0 of what moves.
static mut BASE: i64 = 0;

/// Everything runs on this one thread, except the callbacks that only post a message.
fn strips() -> &'static mut Vec<Strip> {
    unsafe { &mut *(&raw mut STRIPS) }
}

fn shown() -> &'static mut Shown {
    unsafe { &mut *(&raw mut SHOWN) }
}

fn told() -> &'static mut Option<Told> {
    unsafe { &mut *(&raw mut TOLD) }
}

/// Everything is drawn again before the program sleeps, once, however many things changed.
pub fn touch() {
    strips().iter_mut().for_each(|s| s.dirty = true);
}

// ---- windows ----

/// Above everything again.
pub fn raise() {
    for s in strips() {
        panel::raise(s.under);
        panel::raise(s.h);
    }
    corners::raise();
}

fn window(class: *const u16, through: u32, r: &Rect) -> HWND {
    let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | through;
    unsafe { CreateWindowExW(ex, class, null(), WS_POPUP, r.l, r.t, r.w(), r.h(), null_mut(), null_mut(), GetModuleHandleW(null()), null()) }
}

/// A window the mouse goes through.
pub fn ghost(r: &Rect) -> HWND {
    window(GHOST, WS_EX_TRANSPARENT, r)
}

/// The corners of the screens, as the settings want them.
pub fn round() {
    corners::lay(|i| strips().get(i).is_some_and(|s| s.full));
}

fn destroy() {
    untell(true);
    for s in strips().drain(..) {
        taskbar::free(s.h);
        unsafe {
            DestroyWindow(s.h);
            DestroyWindow(s.under);
        }
    }
}

/// The monitor in use.
pub fn front() -> usize {
    strips().iter().position(|s| s.spaces.focused).unwrap_or(0)
}

/// Where the bar of this monitor is, with what is between it and the edge of the screen. How high it is without that and what
/// hangs below its ends, and how far from the edge.
fn place(mon: &Rect, k: f32) -> (Rect, i32, i32) {
    let px = |v: f32| (v * k + 0.5) as i32;
    let (side, low) = (px(ends()).min(mon.w() / 2 - px(100.0)), taskbar::thickness(k as f64));
    let off = taskbar::off(k as f64);
    let high = off + low + px(bulge());
    (Rect::at(mon.l + side, if umbreon_ui::bar::low() { mon.b - high } else { mon.t }, mon.w() - 2 * side, high), low, off)
}

/// Where the bar is in a picture this high that begins at the edge of the screen.
fn inner(h: i32, w: i32, low: i32, off: i32) -> R {
    r(0.0, if umbreon_ui::bar::low() { h - off - low } else { off } as f32, w as f32, low as f32)
}

/// Draws the shadow of a bar into its own window, where it stays.
fn shade(under: HWND, r: &Rect, low: i32, off: i32, k: f32) {
    let px = |v: f32| (v * k + 0.5) as i32;
    let edge = px(BELOW);
    let out = Rect::at(r.l - edge, if umbreon_ui::bar::low() { r.t - edge } else { r.t }, r.w() + 2 * edge, r.h() + edge);
    if let Some(mut s) = panel::Sheet::new(out.w(), out.h()) {
        let (w, h) = (s.w, s.h);
        if prefs::on(S::BarShadow) {
            let mut b = inner(h, r.w(), low, off);
            b.x += edge as f32;
            let (form, f) = form();
            shadow(&mut Canvas::new(s.all(), w, h), b, (f * k + 0.5) as i32 as f32, form, k);
        }
        s.show(under, &out);
    }
}

/// It has another size or form since the last picture.
static mut STALE: bool = false;

/// The bar has another size or form. `last`: it stays so, and windows may move. Until then a slider moves faster than this can
/// be drawn: once per picture is enough.
pub fn reshape(last: bool) {
    if !last {
        unsafe { STALE = true };
        return touch();
    }
    unsafe { STALE = false };
    remake(true);
}

fn remake(last: bool) {
    untell(true);
    let m = screen::read();
    for (i, s) in strips().iter_mut().enumerate().filter(|s| s.0 < m.n) {
        let (r, low, off) = place(&m.rect[i], s.k);
        shade(s.under, &r, low, off, s.k);
        (s.r, s.low, s.off, s.sheet, s.dirty) = (r, low, off, None, true);
        if last {
            taskbar::reserve(s.h, &m.rect[i], s.k as f64);
        }
        s.settle();
        s.reveal();
    }
    if last {
        toasts::screens();
    }
}

fn build() {
    tray::step_aside();
    destroy();
    let m = screen::read();
    for i in 0..m.n {
        let k = m.dpi[i] as f32 / 96.0;
        let (r, low, off) = place(&m.rect[i], k);
        let under = window(GHOST, WS_EX_TRANSPARENT, &r);
        shade(under, &r, low, off, k);
        let h = window(STRIP, 0, &r);
        strips().push(Strip {
            h,
            under,
            r,
            low,
            off,
            k,
            sheet: None,
            hits: Vec::new(),
            hot: None,
            spaces: Spaces { count: 1, focused: true, ..Default::default() },
            full: false,
            lifted: false,
            inside: false,
            stays: false,
            away: false,
            from: 0.0,
            gone: 0.0,
            run: Move::default(),
            motion: Motion::default(),
            dirty: true,
            busy: false,
        });
    }
    panel::frame();
    join();
    for s in strips() {
        s.reveal();
    }
    round();
    // The window manager answers with the state of every monitor.
    sys::send("bar-ready");
    watch_monitor();
}

/// Whether this widget is on the bar.
fn there(name: &str) -> bool {
    [S::Start, S::Middle, S::End].iter().any(|l| prefs::list(*l).iter().any(|n| n == name))
}

/// The system monitor is measured while it is on a bar that shows.
fn monitor_wanted() -> bool {
    there("system-monitor") && strips().iter().any(Strip::shows)
}

/// Reads again what only some widgets show, those that are on the bar.
pub fn more() {
    let sky = center::sky_now().filter(|_| there("weather")).map(|s| (s.icon, format!("{}{}", umbreon_ui::num::round(s.now) as i32, s.units.0)));
    let m = More { awake: quick::awake(), night: there("nightlight") && quick::night(), power: if there("power-profile") { quick::power() } else { None }, light: wall::is_light(), sky };
    if shown().more != m {
        shown().more = m;
        touch();
    }
}

/// What nobody tells of: looked at once a minute, with the clock.
pub fn look_around() {
    if there("weather") {
        center::watch_sky(prefs::num(S::WeatherEvery));
    }
    more();
    day::look(false);
}

/// Starts measuring if it should; the timer stops itself once it should not.
pub fn watch_monitor() {
    if monitor_wanted() {
        if shown().monitor.is_none() {
            monitor_tick();
        }
        unsafe { SetTimer(ME, T_MONITOR, 1000, None) };
    }
}

fn monitor_tick() {
    if !monitor_wanted() {
        unsafe { KillTimer(ME, T_MONITOR) };
        monitor::rest();
        if shown().monitor.take().is_some() {
            touch();
        }
        return;
    }
    let link = unsafe { (*(&raw const NET)).as_ref().map_or(0, |l| l.index) };
    let m = Some(monitor::look(link));
    if shown().monitor != m {
        shown().monitor = m;
        touch();
    }
    if let Some(strip) = told().as_ref().filter(|t| t.id == MONITOR).map(|t| t.strip) {
        tell(strip, MONITOR);
    }
}

/// Explorer's taskbar the bars are registered with, and the message a new Explorer sends to everyone.
static mut SHELL: (HWND, u32) = (null_mut(), 0);

/// Has Explorer keep the bars' room free.
fn join() {
    unsafe { SHELL.0 = taskbar::all().first().copied().unwrap_or(null_mut()) };
    tray::step_aside();
    let m = screen::read();
    for (i, s) in strips().iter().enumerate().filter(|s| s.0 < m.n) {
        taskbar::reserve(s.h, &m.rect[i], s.k as f64);
    }
    tray::tidy();
}

impl Strip {
    fn shows(&self) -> bool {
        !self.full || self.lifted
    }

    fn reveal(&self) {
        let how = |on: bool| if on { SW_SHOWNOACTIVATE } else { SW_HIDE };
        unsafe {
            // The shadow waits until the bar is there.
            ShowWindow(self.under, how(self.shows() && !self.away && self.gone <= 0.0));
            ShowWindow(self.h, how(self.shows()));
        }
        if self.full && self.lifted {
            // Above the window that covers the monitor.
            panel::raise(self.under);
            panel::raise(self.h);
        }
    }

    /// Hides or comes back, as the settings and what is going on want it.
    fn settle(&mut self) {
        let to = match prefs::pick(S::BarHide) {
            _ if self.lifted || self.inside || self.stays => false,
            0 => false,
            1 => true,
            _ => self.spaces.used >> self.spaces.shown & 1 != 0,
        };
        if core::mem::replace(&mut self.away, to) != to {
            // Counted from its next picture.
            (self.from, self.run, self.dirty) = (self.gone, Move::new(-1.0, NORMAL), true);
        }
    }

    /// It stays for so long, at least.
    fn stay(&mut self, ms: u32) {
        if prefs::pick(S::BarHide) != 0 {
            self.stays = true;
            unsafe { SetTimer(ME, T_AWAY, ms.max(10), None) };
        }
        self.settle();
    }

    fn draw(&mut self, fonts: &mut Fonts, look: &Palette, now: f32) {
        self.dirty = false;
        let low = umbreon_ui::bar::low();
        let mut moves = false;
        if self.run.ms > 0.0 {
            if self.run.start < 0.0 {
                self.run.start = now;
                self.reveal();
            }
            let (t, more) = self.run.at(now);
            (self.gone, moves) = (self.from + (if self.away { 1.0 } else { 0.0 } - self.from) * t, more);
            if !more {
                self.run = Move::default();
                self.reveal();
            }
        }
        let (w, h) = (self.r.w(), self.r.h());
        if self.away && !moves {
            // Nearly nothing is seen, but the pointer feels it.
            (self.sheet, self.busy, self.gone) = (None, false, 1.0);
            self.hits.clear();
            if let Some(mut s) = panel::Sheet::new(w, EDGE) {
                s.all().fill(0x0100_0000);
                s.show(self.h, &Rect::at(self.r.l, if low { self.r.b - EDGE } else { self.r.t }, w, EDGE));
            }
            return;
        }
        let Some(sheet) = self.sheet.take().or_else(|| panel::Sheet::new(w, h)) else { return };
        let sheet = self.sheet.insert(sheet);
        let px = sheet.all();
        px.fill(0);
        if self.off > 0 && prefs::pick(S::BarHide) != 0 {
            // The pointer that brought it back from the edge is still on it.
            let gap = (self.off * w) as usize;
            let from = if low { px.len() - gap } else { 0 };
            px[from..from + gap].fill(0x0100_0000);
        }
        self.hits.clear();
        let mut u = Ui { c: Canvas::new(px, w, h), f: fonts, p: look, k: self.k, hot: self.hot, was: None, turn: 1.0, held: None, hits: &mut self.hits, now, busy: false, inside: 1.0 };
        shown().draw(&mut u, inner(h, w, self.low, self.off), &self.spaces, &mut self.motion, &mut Art);
        self.busy = u.busy || moves;
        if self.gone > 0.0 { sheet.part(self.h, &self.r, (h as f32 * self.gone + 0.5) as i32, low) } else { sheet.show(self.h, &self.r) }
        if !self.busy {
            self.sheet = None;
            self.motion.rest();
        }
    }
}

struct Art;
impl Pictures for Art {
    fn get(&mut self, p: Pic, size: i32) -> Option<&Picture> {
        match p {
            Pic::Tray(n) => tray::all().get(n as usize)?.image.as_ref(),
            Pic::Cover => panel::art(p, size),
            _ => None,
        }
    }
}

/// A panel hangs from the bar of monitor out, or from none: that bar shows even over a window that covers the monitor,
/// as in Noctalia, where an attached panel brings its bar along.
pub fn lift(out: Option<usize>) {
    for (i, s) in strips().iter_mut().enumerate() {
        let on = out == Some(i);
        if core::mem::replace(&mut s.lifted, on) != on {
            s.dirty = true;
            s.settle();
            if s.full {
                s.reveal();
                watch_monitor();
            }
        }
    }
}

pub fn busy() -> bool {
    strips().iter().any(|s| s.shows() && (s.dirty || s.busy)) || told().as_ref().is_some_and(|t| t.run.ms > 0.0)
}

pub fn frame(fonts: &mut Fonts, look: &Palette) {
    if unsafe { take(&mut *(&raw mut STALE)) } {
        remake(false);
    }
    let time = micros();
    if !strips().iter().any(|s| s.busy) && told().as_ref().is_none_or(|t| t.run.ms <= 0.0) {
        // Nothing was moving. A small number keeps its decimals.
        unsafe { BASE = time };
    }
    let now = (time - unsafe { BASE }) as f32 / 1000.0;
    for s in strips() {
        if s.shows() && (s.dirty || s.busy) {
            s.draw(fonts, look, now);
        }
    }
    let Some(t) = told() else { return };
    if t.run.ms <= 0.0 {
        return;
    }
    if t.run.start < 0.0 {
        t.run.start = now;
        let (w, h) = (t.sheet.w, t.sheet.h);
        let px = t.sheet.all();
        px.fill(0);
        let mut hits = Vec::new();
        let k = strips()[t.strip].k;
        let mut u = Ui { c: Canvas::new(px, w, h), f: fonts, p: look, k, hot: None, was: None, turn: 1.0, held: None, hits: &mut hits, now, busy: false, inside: 1.0 };
        u.told(r(0.0, 0.0, w as f32, h as f32), &t.tip);
    }
    let (f, more) = t.run.at(now);
    t.shown = t.from + (if t.coming { 1.0 } else { 0.0 } - t.from) * f;
    t.sheet.fade(t.h, &t.r, (t.shown * 255.0) as u8);
    unsafe { ShowWindow(t.h, SW_SHOWNOACTIVATE) };
    if !more {
        t.run = Move::default();
        if !t.coming {
            untell(true);
        }
    }
}

// ---- explanations ----

/// What there is to say about it, if anything.
fn about(id: Id) -> Option<Tip> {
    let s = shown();
    let rows = match id {
        CLOCK => return Some(prefs::text(S::ClockTip)).filter(|p| !p.is_empty()).map(|p| Tip::Text(keep::written(p, &keep::now()))),
        CAFFEINE => return Some(Tip::Text(if s.more.awake { "Caffeine On" } else { "Caffeine Off" }.into())),
        NIGHT => return Some(Tip::Text(if s.more.night { "Night Light On" } else { "Night Light Off" }.into())),
        POWER => return s.more.power.map(|n| Tip::Text(["Power Saver", "Balanced", "Performance"][(n as usize).min(2)].into())),
        WEATHER => {
            let w = center::sky_now()?;
            let deg = |v: f32| format!("{}{}", umbreon_ui::num::round(v) as i32, w.units.0);
            let mut v = alloc::vec![("Weather".into(), w.said.clone()), ("Feels like".into(), deg(w.feels)), ("Low / High".into(), format!("{} / {}", deg(w.low), deg(w.high)))];
            if prefs::on(S::ShowPlace) {
                v.insert(0, ("Location".into(), w.place.clone()));
            }
            v
        }
        Id(TRAY, n) => return tray::all().get(n as usize).filter(|i| !i.tip.is_empty()).map(|i| Tip::Text(i.tip.clone())),
        NETWORK => net::rows(unsafe { (*(&raw const NET)).as_ref()? }),
        VOLUME => {
            let mut v = Vec::new();
            v.push(("Volume".into(), format!("{}%", (s.sound?.0 * 100.0 + 0.5) as i32)));
            let name = audio::name();
            if !name.is_empty() {
                v.push(("Device".into(), name));
            }
            v
        }
        MONITOR => monitor::rows(s.monitor.as_ref()?),
        LIGHT => alloc::vec![("Brightness".into(), format!("{}%", (s.light? * 100.0 + 0.5) as i32))],
        BATTERY => {
            let mut v = power(true).1;
            v.extend(batteries().iter().map(|l| (l.name.clone(), format!("{}%", l.percent))));
            v
        }
        _ => return None,
    };
    (!rows.is_empty()).then_some(Tip::Rows(rows))
}

/// Shows what there is to say about the thing under the pointer, in place of what was said before.
fn tell(strip: usize, id: Id) {
    if !prefs::on(S::BarTips) {
        return;
    }
    let Some(tip) = about(id) else { return untell(false) };
    if told().as_ref().is_some_and(|t| t.strip == strip && t.id == id && t.tip == tip && t.coming) {
        return;
    }
    let Some(s) = strips().get(strip) else { return };
    let Some(of) = s.hits.iter().find(|h| h.1 == id).map(|h| h.0) else { return };
    let (w, h) = tip.size(panel::fonts(), s.k);
    let (w, h) = (w as i32, h as i32);
    let px = |v: f32| (v * s.k + 0.5) as i32;
    let (l, end) = (s.r.l - px(ends()), s.r.r + px(ends()));
    let x = (s.r.l + of.cx() as i32 - w / 2).min(end - w).max(l);
    let away = s.off + s.low + px(3.0);
    let r = Rect::at(x, if low() { s.r.b - away - h } else { s.r.t + away }, w, h);
    let Some(sheet) = panel::Sheet::new(w, h) else { return };
    let was = told().take();
    let shown = was.as_ref().map_or(0.0, |t| t.shown);
    let h = was.map_or_else(|| window(GHOST, WS_EX_TRANSPARENT, &r), |t| t.h);
    // Drawn with the next picture.
    *told() = Some(Told { h, r, strip, id, tip, sheet, from: shown, shown, coming: true, run: Move::new(-1.0, FAST) });
    if id == NETWORK {
        unsafe { SetTimer(ME, T_TIP, 1000, None) };
    }
}

/// What it was about may be somewhere else now.
pub fn forget_told() {
    untell(true);
}

fn untell(now: bool) {
    unsafe { KillTimer(ME, T_TIP) };
    if now {
        if let Some(t) = told().take() {
            unsafe { DestroyWindow(t.h) };
        }
    } else if let Some(t) = told().as_mut().filter(|t| t.coming) {
        let start = (micros() - unsafe { BASE }) as f32 / 1000.0;
        (t.coming, t.from, t.run) = (false, t.shown, Move::new(start, FAST));
    }
}

fn hover(strip: usize, id: Option<Id>) {
    let s = &mut strips()[strip];
    if s.hot == id {
        return;
    }
    (s.hot, s.dirty) = (id, true);
    match id {
        Some(i) if told().as_ref().is_some_and(|t| t.coming) => tell(strip, i),
        Some(_) => unsafe {
            SetTimer(ME, T_TIP, 500, None);
        },
        None => untell(false),
    }
}

// ---- what is shown ----

unsafe extern "system" fn link_changed(_: *const core::ffi::c_void, _: NL_NETWORK_CONNECTIVITY_HINT) {
    unsafe { PostMessageW(ME, LINK, 0, 0) };
}

fn link() {
    let l = net::read();
    (shown().net, shown().net_name) = (l.kind.clone(), l.name.clone());
    unsafe { NET = Some(l) };
    touch();
    center::news();
}

/// What every bar shows now.
pub fn state() -> &'static Shown {
    shown()
}

pub fn link_now() -> Option<&'static net::Link> {
    unsafe { (*(&raw const NET)).as_ref() }
}

/// Bluetooth is on, off, or there is none.
pub fn blue(on: Option<bool>) {
    // What it was before anyone asked is a guess.
    static mut KNOWN: bool = false;
    let was = shown().blue;
    shown().blue = on.map(|on| (on, was.map_or(0, |b| b.1)));
    if shown().blue != was {
        touch();
        if let Some(on) = on.filter(|_| unsafe { KNOWN }) {
            let icon = if on { icons::BLUETOOTH } else { icons::BLUETOOTH_OFF };
            note(osd::Note::said(S::OsdBlue, icon, if on { "Bluetooth On" } else { "Bluetooth Off" }, on));
        }
    }
    unsafe { KNOWN |= on.is_some() };
}

/// How bright the first screen that says it is, when the bar shows it.
pub fn light(v: Option<f32>) {
    if prefs::on(S::LightCable) && core::mem::replace(&mut shown().light, v) != v {
        touch();
    }
}

pub fn look_at_light() {
    if prefs::on(S::LightCable) {
        later::run(lights::read, |v| light(v.into_iter().flatten().next()));
    } else if shown().light.take().is_some() {
        touch();
    }
}

pub fn quiet(on: bool) {
    if core::mem::replace(&mut shown().quiet, on) != on {
        touch();
    }
}

pub fn is_quiet() -> bool {
    shown().quiet
}

pub fn unread(on: bool) {
    if core::mem::replace(&mut shown().unread, on) != on {
        touch();
    }
}

/// Something else plays, or it stopped.
pub fn playing() {
    let to = media::now().media.as_ref().map(|m| Playing {
        text: match (m.artist.is_empty() || prefs::on(S::TuneWho), prefs::on(S::TuneFirst)) {
            (true, _) => m.title.clone(),
            (_, true) => format!("{} - {}", m.artist, m.title),
            _ => format!("{} - {}", m.title, m.artist),
        },
        playing: m.playing,
        art: Pic::Cover,
    });
    panel::forget(Pic::Cover);
    shown().media = to;
    track();
    touch();
    center::news();
}

/// Whose track was last told, and which; then one that waits: players say several times what they are about to play.
static mut TRACK: (String, String, String) = (String::new(), String::new(), String::new());

/// Tells of another track once it holds, as Noctalia does. The first one of a player is no news.
fn track() {
    let (who, told, next) = unsafe { &mut *(&raw mut TRACK) };
    let Some(m) = &shown().media else { return };
    let player = media::now().who.clone();
    if told.is_empty() || *who != player {
        (*who, *told) = (player, m.text.clone());
    } else if *told != m.text && m.playing {
        if *next != m.text {
            *next = m.text.clone();
            unsafe { SetTimer(ME, T_TRACK, 400, None) };
        }
        return;
    }
    next.clear();
    unsafe { KillTimer(ME, T_TRACK) };
}

/// Bluetooth devices came or went: the bar says whether one is connected.
fn friends() {
    // Devices come with many messages at once: one look at a time, and one more after it if some came meanwhile.
    static mut ASKING: u8 = 0;
    unsafe {
        ASKING = (ASKING + 1).min(2);
        if ASKING > 1 {
            return;
        }
    }
    later::run(blue::connected, |n| {
        if unsafe { core::ptr::replace(&raw mut ASKING, 0) } > 1 {
            friends();
        }
        if let Some((_, was)) = &mut shown().blue
            && core::mem::replace(was, n) != n
        {
            touch();
        }
    });
}

/// How full the mouse is. `look`: something was plugged in or out.
fn levels(look: bool) {
    if !look && !mouse::any() {
        return;
    }
    later::run(
        move || mouse::levels(look),
        move |v| unsafe {
            if *(&raw const LEVELS) != v {
                if look {
                    v.iter().for_each(|l| note!("battery: {} {} %{}\r\n", l.name, l.percent, if l.charging { ", charging" } else { "" }));
                }
                LEVELS = v;
                shown().battery = battery();
                weak();
                touch();
                center::batteries();
            }
        },
    );
}

/// The batteries of what is connected, for whoever shows them.
pub fn batteries() -> &'static [mouse::Level] {
    unsafe { &*(&raw const LEVELS) }
}

/// The one on the bar: the computer's, else the first of the others.
fn battery() -> Option<(u8, bool)> {
    power(false).0.or_else(|| batteries().first().map(|l| (l.percent, l.charging)))
}


/// Tells once of each battery that is nearly empty, until it is charged again.
fn weak() {
    static mut TOLD: Vec<String> = Vec::new();
    let told = unsafe { &mut *(&raw mut TOLD) };
    let least = prefs::num(S::BatWarn);
    let own = power(false).0.map(|(l, charging)| (String::from("Battery"), l, charging || plugged() == Some(true)));
    for (name, level, charging) in own.into_iter().chain(batteries().iter().map(|l| (l.name.clone(), l.percent, l.charging))) {
        let low = level as f32 <= least && least > 0.0 && !charging;
        let known = told.iter().position(|t| *t == name);
        match (low, known) {
            (true, None) => {
                inbox::own_urgent("Battery low", &format!("{name}: {level}%"));
                told.push(name);
            }
            (false, Some(n)) => _ = told.remove(n),
            _ => {}
        }
    }
}

/// Whether the computer is on the mains, None without a battery.
fn plugged() -> Option<bool> {
    let mut p: SYSTEM_POWER_STATUS = unsafe { zeroed() };
    (unsafe { GetSystemPowerStatus(&mut p) } != 0 && p.BatteryFlag & 128 == 0 && p.ACLineStatus < 2).then_some(p.ACLineStatus == 1)
}

/// The battery's level and whether it charges, None without one; and that in words.
fn power(words: bool) -> (Option<(u8, bool)>, Vec<(String, String)>) {
    let mut v: Vec<(String, String)> = Vec::new();
    let mut p: SYSTEM_POWER_STATUS = unsafe { zeroed() };
    if unsafe { GetSystemPowerStatus(&mut p) } == 0 || p.BatteryFlag & 128 != 0 || p.BatteryLifePercent > 100 {
        return (None, v);
    }
    let charging = p.BatteryFlag & 8 != 0;
    if words {
        v.push(("Battery".into(), format!("{}%", p.BatteryLifePercent)));
        v.push(("Status".into(), if charging { "Charging" } else if p.ACLineStatus == 1 { "Plugged in" } else { "Discharging" }.into()));
        if p.BatteryLifeTime != u32::MAX {
            v.push(("Time left".into(), format!("{}h {}m", p.BatteryLifeTime / 3600, p.BatteryLifeTime / 60 % 60)));
        }
    }
    (Some((p.BatteryLifePercent, charging)), v)
}

fn trays() {
    // Drawn from the right: the first one is the nearest to the bell.
    shown().tray = tray::all().iter().enumerate().filter(|(_, i)| !i.hidden && i.image.is_some()).map(|(n, _)| Pic::Tray(n as u32)).collect();
    touch();
}

/// Moves the clock, and wakes up when what it says changes, not before. True when the minute is another one.
pub fn minute() -> bool {
    static mut LAST: u16 = 99;
    // The bar may have its own.
    let pattern = Some(prefs::text(S::ClockLook)).filter(|p| !p.is_empty()).unwrap_or(prefs::text(S::TimeFormat));
    let t = keep::now();
    shown().clock = keep::written(pattern, &t);
    touch();
    unsafe {
        let left = if umbreon_ui::when::seconds(pattern) { 1010 } else { 60_050 - t.wSecond as u32 * 1000 };
        SetTimer(ME, T_CLOCK, left - t.wMilliseconds as u32, None);
        if core::mem::replace(&mut *(&raw mut LAST), t.wMinute) == t.wMinute {
            return false;
        }
        shown().battery = battery();
        MAINS = plugged();
        weak();
    }
    true
}

// ---- clicks ----

pub fn press(keys: &[u16]) {
    unsafe {
        let mut v: Vec<INPUT> = Vec::new();
        for (up, k) in keys.iter().map(|k| (false, k)).chain(keys.iter().rev().map(|k| (true, k))) {
            let mut i: INPUT = zeroed();
            i.r#type = INPUT_KEYBOARD;
            // Not the one of the numbers.
            let grey = if *k == VK_INSERT { KEYEVENTF_EXTENDEDKEY } else { 0 };
            i.Anonymous.ki = KEYBDINPUT { wVk: *k, dwFlags: grey | if up { KEYEVENTF_KEYUP } else { 0 }, ..zeroed() };
            v.push(i);
        }
        SendInput(v.len() as u32, v.as_ptr(), size_of::<INPUT>() as i32);
    }
}

fn click(strip: usize, id: Id, right: bool, double: bool) {
    untell(false);
    let open = |what: &str| panel::command(&format!("{strip} panel-toggle {what}"));
    match id {
        Id(TRAY, n) => tray::click(n as usize, right, double),
        VOLUME if right => volume(None),
        MEDIA if right => media::play(Play::Toggle),
        NETWORK if right => {
            if let Some(on) = crate::wifi::on() {
                center::act(Act::Wifi(!on));
            }
        }
        BLUETOOTH if right => {
            if let Some((on, _)) = shown().blue {
                center::act(Act::Bluetooth(!on));
            }
        }
        BELL if right => center::act(Act::Quiet(!shown().quiet)),
        // Windows' own menu.
        LAUNCHER if right => press(&[VK_CONTROL, VK_ESCAPE]),
        CAPTURE if right => shot::whole(Some(strip)),
        _ if right || double => {}
        LAUNCHER => open("launcher"),
        WALLPAPER => open("wallpaper"),
        Id(SPACE, n) => {
            unsafe { AllowSetForegroundWindow(ASFW_ANY) };
            sys::send(&format!("bar-space {strip} {}", n + 1));
        }
        CLOCK => open("control-center calendar"),
        MEDIA => open("control-center media"),
        BELL => open("control-center notifications"),
        CLIPBOARD => open("clipboard"),
        NETWORK => open("control-center network"),
        BLUETOOTH => open("control-center bluetooth"),
        VOLUME => open("control-center audio"),
        LIGHT => open("control-center monitor"),
        MONITOR => open("control-center system"),
        BATTERY => open("control-center power"),
        CONTROL => open("control-center home"),
        SESSION => open("session"),
        CAFFEINE => center::act(Act::Caffeine(!shown().more.awake)),
        NIGHT => center::act(Act::NightLight(!shown().more.night)),
        // From one to the next.
        POWER => {
            if let Some(n) = shown().more.power {
                center::act(Act::Power((n + 1) % 3));
            }
        }
        CAPTURE => shot::region(shot::For::Me),
        SETTINGS => panel::settings(),
        THEME => wall::command("theme-mode-toggle", ""),
        WEATHER => open("control-center weather"),
        _ => {}
    }
}

/// Louder or softer by this much, or muted and back.
pub fn volume(by: Option<f32>) {
    let Some((l, m)) = shown().sound else { return };
    match by {
        // On whole steps, whatever other programs did before.
        Some(d) => audio::set_level(l + d),
        None => audio::set_mute(!m),
    }
    // Nothing changes at the ends, and Windows says nothing. Show it all the same.
    if by.is_some_and(|d| (l + d).clamp(0.0, 1.0) == l) {
        note(osd::Note::volume(l, m));
    }
}

/// Shows this for a moment, unless someone does not want to see such things.
pub fn note(n: osd::Note) {
    if n.wanted() {
        osd::show(n);
        unsafe { SetTimer(ME, T_NOTE, prefs::num(S::OsdDelay) as u32, None) };
    }
}

/// The volume is now this, whoever changed it.
fn heard(now: Option<(f32, bool)>) {
    let was = core::mem::replace(&mut shown().sound, now);
    if let (Some((l, m)), true) = (now, now != was) {
        note(osd::Note::volume(l, m));
        if !m && was.is_some_and(|w| w.0 != l) {
            sound::play(Sound::Volume);
        }
    }
    touch();
    center::news();
}

/// Follows the microphone's level if someone wants to see it.
pub fn hear_mic() {
    mic(audio::mic(if prefs::on(S::OsdMic) { MIC } else { 0 }), true);
}

/// It is now this. `other`: of another microphone, which is no news.
fn mic(now: Option<(f32, bool)>, other: bool) {
    static mut WAS: Option<(f32, bool)> = None;
    let was = unsafe { core::mem::replace(&mut *(&raw mut WAS), now) };
    if let (Some((l, m)), false) = (now, other || now == was) {
        note(osd::Note::mic(l, m));
    }
}

/// A turn of the wheel in whole notches, counted as Noctalia does: up or not, and true for the first notch of a movement. A
/// pause ends the movement, and so does turning back.
fn notch(by: i32) -> Option<(bool, bool)> {
    static mut TURN: (i32, i64, i32) = (0, 0, 0);
    let (kept, last, way) = unsafe { &mut *(&raw mut TURN) };
    if micros() - core::mem::replace(last, micros()) > 100_000 {
        (*kept, *way) = (0, 0);
    }
    if *kept * by < 0 {
        *kept = 0;
    }
    let n = sys::notches(kept, by).signum();
    (n != 0).then(|| (n > 0, core::mem::replace(way, n) != n))
}

fn wheel(strip: usize, id: Id, up: bool, first: bool) {
    match id {
        VOLUME => volume(Some(if up { 0.05 } else { -0.05 })),
        LIGHT => lights::step(strip, if up { 0.05 } else { -0.05 }),
        // One step for the whole movement, however long.
        MEDIA if first => media::play(if up { Play::Next } else { Play::Previous }),
        Id(SPACE, _) if first => {
            sys::send(&format!("bar-step {strip} {}", if up { "up" } else { "down" }));
        }
        _ => {}
    }
}

// ---- messages ----

unsafe extern "system" fn strip_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let Some(n) = strips().iter().position(|s| s.h == h) else { return DefWindowProcW(h, m, wp, lp) };
        let find = |x: i32, y: i32| strips()[n].hits.iter().find(|(r, _)| r.has(x as f32, y as f32)).map(|x| x.1);
        let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
        match m {
            WM_MOUSEMOVE => {
                let s = &mut strips()[n];
                if !core::mem::replace(&mut s.inside, true) {
                    s.settle();
                    TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                } else if s.hot.is_none() {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                }
                hover(n, find(x, y));
            }
            WM_MOUSELEAVE => {
                hover(n, None);
                let s = &mut strips()[n];
                s.inside = false;
                // Only the bar that hides by itself is asked to wait.
                s.stay(if prefs::pick(S::BarHide) == 1 { prefs::num(S::BarWait) as u32 } else { 0 });
            }
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
            WM_LBUTTONUP | WM_RBUTTONUP | WM_LBUTTONDBLCLK => {
                match find(x, y) {
                    Some(id) => click(n, id, m == WM_RBUTTONUP, m == WM_LBUTTONDBLCLK),
                    // Where there is nothing.
                    None if m == WM_RBUTTONUP => panel::command(&format!("{n} panel-toggle control-center home")),
                    None => {}
                }
            }
            WM_MOUSEWHEEL => {
                let r = strips()[n].r;
                if let Some(id) = find(x - r.l, y - r.t) {
                    if let Some((up, first)) = notch((wp >> 16) as i16 as i32) {
                        wheel(n, id, up, first);
                    }
                }
            }
            // The settings, and the buttons under the thumb.
            WM_MBUTTONUP if find(x, y).is_some() => {
                untell(false);
                panel::settings();
            }
            WM_XBUTTONUP if find(x, y) == Some(MEDIA) => media::play(if (wp >> 16) as u16 == XBUTTON1 { Play::Previous } else { Play::Next }),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}

/// WM_MOUSELEAVE, which windows-sys keeps with the common controls.
const WM_MOUSELEAVE: u32 = 0x02A3;

unsafe extern "system" fn main_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            SPACES => {
                if let Some(s) = strips().get_mut(wp & 0xFF) {
                    let to = Spaces { shown: wp >> 8 & 0xFF, count: wp >> 16 & 0xFF, focused: wp >> 25 & 1 != 0, used: lp as u32 };
                    // Which workspaces went and came, so that their pills shrink and grow in their places.
                    s.dirty |= s.motion.shift((lp as u64 >> 32) as u16, (lp as u64 >> 48) as u16);
                    let full = wp >> 24 & 1 != 0;
                    s.dirty |= s.spaces != to || s.full != full;
                    let turned = s.spaces.shown != to.shown;
                    s.spaces = to;
                    if turned && prefs::on(S::BarSwitch) { s.stay(PEEK) } else { s.settle() }
                    if core::mem::replace(&mut s.full, full) != full {
                        watch_monitor();
                        s.reveal();
                        corners::cover(wp & 0xFF, full);
                    }
                }
            }
            SOUND => heard(Some((f32::from_bits(lp as u32), wp != 0))),
            _ if m == SOUND + 1 => heard(audio::open(h, SOUND)),
            MIC => mic(Some((f32::from_bits(lp as u32), wp != 0)), false),
            _ if m == MIC + 1 => hear_mic(),
            LOCKED => {
                let on = lp != 0;
                let (icon, name) = match wp as u16 {
                    VK_CAPITAL => (icons::CAPSLOCK, "Caps"),
                    VK_NUMLOCK => (icons::NUMLOCK, "Num"),
                    _ => (icons::SCROLLLOCK, "Scroll"),
                };
                note(osd::Note::said(S::OsdLocks, icon, &format!("{name} Lock {}", if on { "On" } else { "Off" }), on));
            }
            WM_TIMER if wp == keep::T_SAVE => {
                KillTimer(h, keep::T_SAVE);
                keep::save();
            }
            WM_TIMER if wp == T_ROTATE => wall::rotate(),
            WM_TIMER if wp == T_TRACK => {
                KillTimer(h, T_TRACK);
                let t = &mut *(&raw mut TRACK);
                t.1 = take(&mut t.2);
                note(osd::Note::said(S::OsdMedia, icons::DISC, &t.1, true));
            }
            WM_TIMER if wp == T_MONITOR => monitor_tick(),
            WM_TIMER if wp == T_AWAY => {
                KillTimer(h, T_AWAY);
                for s in strips() {
                    s.stays = false;
                    s.settle();
                }
            }
            WM_TIMER if wp == T_NOTE => {
                KillTimer(h, T_NOTE);
                osd::hide();
            }
            WM_TIMER if wp == T_TIP => {
                KillTimer(h, T_TIP);
                if let Some((n, id)) = strips().iter().enumerate().find_map(|(n, s)| Some((n, s.hot?))) {
                    tell(n, id);
                }
            }
            ICONS => trays(),
            LINK => link(),
            DONE => later::heard(lp),
            WM_TIMER if wp == T_PLAYERS => {
                KillTimer(h, T_PLAYERS);
                clip::start();
                media::start(playing);
                later::run(quick::hush, |on| {
                    quiet(on);
                    inbox::start();
                });
            }
            APPS => panel::fresh(),
            FILES => files::fresh(),
            WM_TIMER if wp == T_FILES => {
                KillTimer(h, T_FILES);
                files::first();
            }
            // Sent, maybe while we are in the middle of something: looked at in its turn.
            WM_COPYDATA => {
                let Some(s) = sys::asked(lp) else { return 0 };
                (*(&raw mut ASKED)).push(s);
                PostMessageW(h, ASK, 0, 0);
                return 1;
            }
            ASK => {
                for s in take(&mut *(&raw mut ASKED)) {
                    match s.strip_prefix("over ") {
                        Some(s) => over::command(s),
                        // From the window manager, which watches the files.
                        None if s == "0 prefs" => keep::again(),
                        None => panel::command(&s),
                    }
                }
            }
            WM_TIMER if wp == T_APPS => {
                KillTimer(h, T_APPS);
                panel::look();
                over::prepare();
                wall::settle();
                wall::rotation();
                look_at_light();
                look_around();
                hear_mic();
                levels(true);
                if shown().blue.is_some() {
                    friends();
                }
                umbreon_win::rt::trim();
            }
            WM_TIMER if wp == T_SCREENS => {
                KillTimer(h, T_SCREENS);
                panel::screens();
                build();
            }
            _ if m == SHELL.1 => {
                SetTimer(h, T_SHELL, 1500, None);
            }
            WM_TIMER if wp == T_SHELL => {
                KillTimer(h, T_SHELL);
                // Our own call for icons is the same message. Only a new taskbar matters.
                if taskbar::all().first().is_some_and(|&t| t != SHELL.0) {
                    // It may have forgotten what the guard asked of the last one.
                    taskbar::by_itself(Some(true));
                    join();
                    taskbar::hide();
                }
            }
            // Something was plugged in or out: a dozen of these at once.
            WM_DEVICECHANGE => {
                match wp {
                    7 => SetTimer(h, T_DEVICES, 1500, None),
                    0x8006 => SetTimer(h, T_FRIENDS, 300, None),
                    _ => 0,
                };
                return 1;
            }
            WM_TIMER if wp == T_DEVICES => {
                KillTimer(h, T_DEVICES);
                levels(true);
                if shown().blue.is_none() && blue::follow(h) {
                    shown().blue = Some((true, 0));
                    touch();
                    friends();
                }
            }
            WM_TIMER if wp == T_FRIENDS => {
                KillTimer(h, T_FRIENDS);
                friends();
            }
            WM_TIMER | WM_TIMECHANGE => {
                if !minute() && m == WM_TIMER {
                    return 0;
                }
                levels(false);
                look_around();
                // The signal's strength; the rest comes by itself.
                if matches!(shown().net, Net::Wifi(_)) {
                    link();
                }
                tray::tidy();
            }
            WM_POWERBROADCAST => {
                shown().battery = battery();
                weak();
                more();
                let now = plugged();
                match (core::mem::replace(&mut *(&raw mut MAINS), now), now) {
                    (Some(false), Some(true)) => sound::play(Sound::Plug),
                    (Some(true), Some(false)) => sound::play(Sound::Unplug),
                    _ => {}
                }
                touch();
                return 1;
            }
            WM_CLIPBOARDUPDATE => clip::changed(),
            WM_RENDERFORMAT => clip::asked(wp as u32),
            WM_DESTROYCLIPBOARD => clip::emptied(),
            WM_SETTINGCHANGE if wp == SPI_SETDESKWALLPAPER as usize => wall::changed(),
            WM_DISPLAYCHANGE => {
                SetTimer(h, T_SCREENS, 700, None);
            }
            _ if m == TONGUE.0 => {
                if wp == HSHELL_LANGUAGE as usize {
                    tongue();
                }
            }
            WM_CLOSE => {
                keep::save();
                tray::close();
                destroy();
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}

/// The message of Windows that says so, and the layout shown last.
static mut TONGUE: (u32, isize) = (0, 0);

/// The keyboard types in another language.
fn tongue() {
    unsafe {
        let l = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), null_mut())) as isize;
        if core::mem::replace(&mut TONGUE.1, l) != l {
            let name = keep::language(l as u32 & 0xFFFF);
            note(osd::Note::said(S::OsdLayout, icons::KEYBOARD, &name, true));
        }
    }
}

pub fn main() -> u32 {
    unsafe {
        keep::read();
        let inst = GetModuleHandleW(null());
        let c = WNDCLASSW { lpfnWndProc: Some(main_proc), hInstance: inst, lpszClassName: CLASS, ..zeroed() };
        RegisterClassW(&c);
        let c = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(strip_proc), hInstance: inst, hCursor: LoadCursorW(null_mut(), IDC_HAND), lpszClassName: STRIP, ..zeroed() };
        RegisterClassW(&c);
        let c = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: inst, lpszClassName: GHOST, ..zeroed() };
        RegisterClassW(&c);
        ME = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), inst, null());
        SHELL.1 = RegisterWindowMessageW(w!("TaskbarCreated"));
        ChangeWindowMessageFilterEx(ME, SHELL.1, MSGFLT_ALLOW, null_mut());
        later::open(ME, DONE);
        later::run(crate::dns::after_restart, |_| {});
        shown().sound = audio::open(ME, SOUND);
        shown().blue = blue::follow(ME).then_some((true, 0));
        link();
        minute();
        panel::start();
        options::start();
        osd::start();
        toasts::start();
        over::start();
        shot::start();
        annotate::start();
        pick::start();
        zoom::start();
        boards::start();
        build();
        let mut n = null_mut();
        NotifyNetworkConnectivityHintChange(Some(link_changed), null(), false, &mut n);
        tray::open(ME, ICONS);
        // Only for whoever types in several languages: it speaks each time a window does anything.
        if GetKeyboardLayoutList(0, null_mut()) > 1 {
            TONGUE = (RegisterWindowMessageW(w!("SHELLHOOK")), GetKeyboardLayout(0) as isize);
            RegisterShellHookWindow(ME);
        }
        // Once the rest has started.
        SetTimer(ME, T_APPS, 3000, None);
        SetTimer(ME, T_PLAYERS, 1000, None);
        SetTimer(ME, T_FILES, 30_000, None);
        let mut m: MSG = zeroed();
        'all: loop {
            if !panel::moving() {
                if GetMessageW(&mut m, null_mut(), 0, 0) <= 0 {
                    break;
                }
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if m.message == WM_QUIT {
                    break 'all;
                }
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            if panel::moving() {
                panel::frame();
            }
        }
        note!("bar closed, icons: {}\r\n", tray::names());
    }
    0
}
