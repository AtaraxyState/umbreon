//! The window manager. Sleeps until a key, a window or a monitor changes something; wakes up every frame only while
//! windows are moving.
use crate::keys::{self, Board};
use crate::later::Lock;
use crate::{bar, grab, keep, settings, sys, taskbar};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::mem::{size_of, take, zeroed};
use core::ptr::{null, null_mut};
use umbreon_config::{Config, Do};
use umbreon_win::clock::{Clock, micros};
use umbreon_ui::over as ui;
use umbreon_win::{corners, doors, screen, wins};
use strip_core::world::{Act, Dir, Grip, Id, Mode, Output, Win, World};
use strip_core::{Rect, desk, spring::Spring};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_PER_MONITOR_AWARE, GetAwarenessFromDpiAwarenessContext, GetDpiForWindow, GetWindowDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;


/// Something is waiting in `EVENTS`. Windows runs our callbacks inside its own wait, which then goes on sleeping.
const WAKE: u32 = WM_APP + 2;
/// The mouse stays in a corner of a monitor.
const CORNER: u32 = WM_APP + 3;
/// A settings file was written.
const CHANGED: u32 = WM_APP + 6;
/// The guard is no more.
const ALONE: u32 = WM_APP + 13;
const TIMER_SCREENS: usize = 1;
const TIMER_CHECK: usize = 2;
const TIMER_F11: usize = 3;
const TIMER_LOAD: usize = 4;
const TIMER_TRIM: usize = 5;
/// Some programs colour their own border once they took or lost the keyboard: ours goes back over theirs.
const TIMER_LIGHT: usize = 6;

/// A managed window, as Windows has it. Where it should be is `World`'s business.
struct Tracked {
    id: Id,
    x: Spring,
    y: Spring,
    size: (i32, i32),
    out: usize,
    /// Invisible resize borders around the visible frame.
    border: Rect,
    /// Last place asked for. Empty means "ask again".
    asked: Rect,
    hidden: bool,
    top: bool,
    /// The user is dragging it, by its title bar or an edge. Windows moves it.
    held: bool,
    /// The user carries it with Win and the mouse. We move it.
    carried: bool,
    /// When its size was last asked for.
    sized: i64,
    /// Jump to its place instead of sliding there.
    jump: bool,
    /// How often the present size was asked for in vain.
    tries: u8,
    /// It went full screen by itself: F11, a video, a game.
    own_full: bool,
    /// A game that hid itself because another window came to the front. It keeps its place, and comes back with the keyboard.
    asleep: bool,
    keep: Keep,
    /// It always stays in its place.
    keeps: bool,
    /// Which line of `SEEN` counts its moves.
    app: usize,
    /// Made with JUCE (SonoBus, many audio programs): it pulls itself back onto a screen whenever it is moved off one.
    juce: bool,
}

/// Whether a program that goes full screen by itself stays in its place.
#[derive(Clone, Copy, PartialEq)]
enum Keep {
    No,
    /// It was asked to go full screen.
    Next,
    /// It believes it covers the screen. How its window was made then: that changes when it leaves its full screen.
    On(u32),
}

/// What the mouse does to a window, with Win and a button or by its title bar. The points are in Windows' map.
enum Hand {
    Free,
    /// Taken there, not moved enough yet. `own`: by its title bar or an edge, and where it was then.
    Near { id: Id, from: (i32, i32), own: Option<Rect> },
    /// `by`: from its corner to the pointer. `at`: the last place it could be dropped.
    Carry { id: Id, by: (i32, i32), at: (i32, i32), tile: bool, own: Option<Rect> },
    Pull { grip: Grip, from: (i32, i32), at: (i32, i32) },
}

/// The strip scrolls while a window is held against the end of the screen: which monitor and way, since when, the last
/// step, and what was left of a pixel then.
#[derive(Clone, Copy, PartialEq)]
struct Drift {
    out: usize,
    right: bool,
    since: i64,
    last: i64,
    rest: f64,
}

/// How far the mouse goes before it is a drag; the strip's ends, how long to wait there and the pixels per second at most.
/// Umbriel's values.
const NEAR: f64 = 10.0;
const ZONE: f64 = 30.0;
const WAIT: i64 = 100_000;
const SPEED: f64 = 1500.0;

/// What a session was like, for the log.
struct Seen {
    exe: String,
    /// Frames in which one of its windows was moving, and those where it had not even done the previous step.
    moves: u32,
    behind: u32,
}

static mut SEEN: Vec<Seen> = Vec::new();
/// Frames drawn, frames that came late, and the longest wait in microseconds.
static mut PACE: (u32, u32, i64) = (0, 0, 0);

fn app_line(exe: &str) -> usize {
    unsafe {
        SEEN.iter().position(|s| s.exe == exe).unwrap_or_else(|| {
            SEEN.push(Seen { exe: exe.into(), moves: 0, behind: 0 });
            SEEN.len() - 1
        })
    }
}

fn report() {
    unsafe {
        note!("smoothness: {} frames, {} late, longest wait {} ms\r\n", PACE.0, PACE.1, PACE.2 / 1000);
        for s in SEEN.iter().filter(|s| s.behind > 0) {
            say!("          {}: did not follow on {} frames, of {}\r\n", s.exe, s.behind, s.moves);
        }
    }
}

struct Wm {
    world: World,
    cfg: Config,
    mons: screen::Mons,
    /// Where the monitors stand on the desk, by device name.
    desk: Vec<([u16; 32], Rect)>,
    clock: Clock,
    t: Vec<Tracked>,
    /// Windows that turned us down, usually because they run as administrator.
    refused: Vec<Id>,
    /// Minimized windows and the monitor they left.
    left: Vec<(Id, String)>,
    me: HWND,
    lit: Id,
    /// The one that had it before.
    dimmed: Id,
    /// Follows the moves of the front window's program, and only that one.
    near: HWINEVENTHOOK,
    /// The monitor a full-screen window that is not ours covers.
    under: Option<usize>,
    /// The window `near` is about.
    watched: HWND,
    trace: bool,
    dirty: bool,
    /// Give the keyboard to the focused window at the next sync.
    grab: bool,
    /// Windows refused that last time.
    owed: bool,
    quit: bool,
    /// Because the guard was ended: we tidy up in its stead.
    alone: bool,
    /// The window F11 is for, and until when.
    f11: (Id, i64),
    /// "error" or "warning", then a line for each thing wrong with the settings.
    wrong: String,
    board: Board,
    /// The first bar was not heard yet.
    hello: bool,
    frames: u64,
    /// What the bar was told last, per monitor.
    told: Vec<(usize, isize)>,
    /// The workspaces of each monitor then, by their keys: the bar is told which ones came and went.
    keys: Vec<Vec<u32>>,
    /// The overview: 0 closed, 1 open, 2 closing. Then the bar is told where windows are, and has the keyboard while open.
    over: u8,
    /// What it was told last.
    described: String,
    hand: Hand,
    drift: Option<Drift>,
    /// The mouse still does something to a window: one more picture.
    busy: bool,
    /// Windows follow the mouse at once instead of sliding.
    direct: bool,
    /// When to write the next report, and how long to wait after that one. Doubles each time, so the log stays short.
    report: (i64, i64),
}

// Filled by callbacks that Windows runs in the middle of our own calls, so they must not touch `Wm`.
static mut EVENTS: Vec<(u32, Id)> = Vec::new();
static mut COMMANDS: Vec<String> = Vec::new();
/// Windows are being moved by us: their reports about it are worth nothing.
static mut GLIDING: bool = false;
/// Windows just sent to a monitor with another scale. They resize themselves when Windows tells them, even while others slide,
/// so their moves are still heard then.
static mut SETTLING: Vec<Settling> = Vec::new();
/// Windows out of sight that were just made to take their monitor's scale. See `rescale_parked`.
static mut RESCALED: Vec<Id> = Vec::new();
/// The one that is being made to.
static RESCALE: Lock<Rescale> = Lock::new(Rescale { id: 0, there: Rect::new(0, 0, 0, 0), back: Rect::new(0, 0, 0, 0), scale: 1.0, until: 0, show: false });

#[derive(Clone, Copy)]
struct Rescale {
    /// 0 when there is none.
    id: Id,
    /// On its monitor, and out of sight where it goes back to.
    there: Rect,
    back: Rect,
    scale: f64,
    /// Its program does not answer: it is not waited for past this.
    until: i64,
    /// It is sent to that monitor, and slides in from `back`.
    show: bool,
}

/// Follows the scale of each monitor, and has another one than this. Programs that do not follow it never change.
fn misscaled(h: HWND, scale: f64) -> bool {
    unsafe {
        GetDpiForWindow(h) != (scale * 96.0 + 0.5) as u32 && GetAwarenessFromDpiAwarenessContext(GetWindowDpiAwarenessContext(h)) == DPI_AWARENESS_PER_MONITOR_AWARE
    }
}

/// Windows gives a window its monitor's scale once over a third of it is there (measured: not at 31 %, at 39 %), within 15 ms.
/// So it goes there wholly transparent, and back. On a thread of its own: the program may be slow to answer.
unsafe extern "system" fn rescale(_: *mut core::ffi::c_void) -> u32 {
    let r = RESCALE.with(|r| *r);
    let h = hwnd(r.id);
    let go = |to: Rect| unsafe { SetWindowPos(h, null_mut(), to.l, to.t, to.w(), to.h(), SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
    if r.show {
        return unsafe { cross(h, r) };
    }
    if wins::vanish(h) {
        go(r.there);
        for _ in 0..60 {
            if !misscaled(h, r.scale) {
                break;
            }
            unsafe { Sleep(5) };
        }
        // Too late: it was given another place since.
        if micros() < r.until {
            go(r.back);
        }
        wins::sheer(h, false);
    }
    RESCALE.with(|r| r.id = 0);
    0
}

/// To a monitor with another scale, where Windows has the program multiply whatever size it was given: asked for the right one, it
/// showed at 5760x3164 on the way to the 4K monitor and at 1707x937 on the way back. So it is asked for the size that becomes the
/// right one, and is not seen until it has it: about 10 ms for Zen and Windows Terminal. No longer than that, the eye would notice.
unsafe fn cross(h: HWND, r: Rescale) -> u32 {
    let go = |to: Rect| unsafe { SetWindowPos(h, null_mut(), to.l, to.t, to.w(), to.h(), SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
    let hid = wins::vanish(h);
    let k = unsafe { GetDpiForWindow(h) } as f64 / (r.scale * 96.0);
    // In the corner first, where there is the most room: it is not seen there.
    let to = r.there;
    let began = micros();
    go(Rect::at(to.l, to.t, (to.w() as f64 * k + 0.5) as i32, (to.h() as f64 * k + 0.5) as i32));
    // When to help next: too little of it may be there, being that large, or it may have an idea of its own about its size.
    let mut help = began + 40_000;
    loop {
        let (now, o, changed) = (micros(), wins::outer(h), !misscaled(h, r.scale));
        // A border not as thick as foreseen is seen to by `settle`.
        if changed && (o.w() - to.w()).abs() <= 8 && (o.h() - to.h()).abs() <= 8 || now > began + 200_000 {
            break;
        }
        if now > help {
            go(to);
            help = now + 40_000;
        }
        // Windows rounds any sleep up to 15 ms.
        unsafe { Sleep((now > began + 20_000) as u32) };
    }
    go(r.back);
    if hid {
        wins::sheer(h, false);
    }
    RESCALE.with(|r| r.id = 0);
    0
}

/// Until when the border of the focused window is painted again and again.
static mut RELIT: i64 = 0;

struct Settling {
    id: Id,
    /// Until when.
    until: i64,
    /// Its size and border when last looked at: only a change is worth answering, or the program is flooded with requests.
    last: (i32, i32, Rect),
}
/// The monitors just changed: windows are moved, minimized and restored by Windows, so wait before believing anything.
static mut UNSETTLED: bool = false;

fn hwnd(id: Id) -> HWND {
    id as HWND
}

/// Whether a window still settles on the monitor it was sent to.
fn settling(id: Id) -> bool {
    unsafe { SETTLING.iter().any(|s| s.id == id && s.until > micros()) }
}

fn cloaked(h: HWND) -> bool {
    let mut c = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, (&raw mut c).cast(), 4) };
    c != 0
}

/// Still something to lay out: open, not minimized, not on another of Windows' own desktops.
fn alive(h: HWND) -> bool {
    unsafe { IsWindow(h) != 0 && IsWindowVisible(h) != 0 && IsIconic(h) == 0 && !cloaked(h) }
}

/// As Umbriel says it. "key Mod+Foo" and "Mod+Q: window-cloze" are how `Config` keeps them.
fn told(s: &str) -> String {
    match (s.strip_prefix("key "), s.split_once(": ")) {
        (Some(k), _) => format!("ignoring keybind '{k}' (bad chord)"),
        (_, Some((k, what))) => format!("ignoring keybind '{k}' (unknown action '{what}')"),
        _ => format!("ignoring {s}"),
    }
}

/// With an outline, with edges to pull.
fn made(h: HWND) -> u32 {
    unsafe { GetWindowLongW(h, GWL_STYLE) as u32 & (WS_BORDER | WS_THICKFRAME) }
}

fn class_of(h: HWND) -> String {
    let mut b = [0u16; 128];
    unsafe { GetClassNameW(h, b.as_mut_ptr(), 128) };
    sys::narrow(&b)
}

fn title_of(h: HWND) -> String {
    let mut b = [0u16; 256];
    unsafe { InternalGetWindowText(h, b.as_mut_ptr(), 256) };
    sys::narrow(&b)
}

/// An ordinary application window, or one that fills the screen. Dialogs, menus, tool windows and windows that insist on being on
/// top are left alone.
fn manageable(h: HWND) -> bool {
    unsafe {
        let (st, ex) = (GetWindowLongW(h, GWL_STYLE) as u32, GetWindowLongW(h, GWL_EXSTYLE) as u32);
        st & WS_VISIBLE != 0
            && st & WS_CHILD == 0
            && ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) == 0
            && (wins::titled(h) && ex & WS_EX_TOPMOST == 0 || whole(h))
            && GetWindow(h, GW_OWNER).is_null()
            && IsIconic(h) == 0
            && !cloaked(h)
    }
}

/// What Windows itself, and we, lay over a whole screen.
const LAYERS: [&str; 7] = ["Progman", "WorkerW", "Shell_TrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow", "ForegroundStaging", "MultitaskingViewFrame"];
const SHELLS: [&str; 8] = ["explorer.exe", "searchhost.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe", "lockapp.exe", "screenclippinghost.exe", "snippingtool.exe", "textinputhost.exe"];

/// A game or a video: no title bar, and exactly as large as a monitor. One that is always on top or see-through has to be in front:
/// what other programs lay over the screen, a counter of pictures for instance, never is.
fn whole(h: HWND) -> bool {
    unsafe {
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let over = ex & (WS_EX_TOPMOST | WS_EX_LAYERED) != 0 && h != GetForegroundWindow();
        if over || wins::titled(h) || ex & WS_EX_TRANSPARENT != 0 || !fills(h) {
            return false;
        }
        let (class, exe) = (class_of(h), sys::exe_of(h));
        let mut us = 0;
        GetWindowThreadProcessId(h, &mut us);
        !LAYERS.contains(&class.as_str()) && !SHELLS.contains(&exe.as_str()) && sys::path_of(us) != sys::path_of(GetCurrentProcessId())
    }
}

fn fills(h: HWND) -> bool {
    unsafe {
        let mut i: MONITORINFO = zeroed();
        i.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i) != 0 && wins::outer(h) == screen::rect(&i.rcMonitor)
    }
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, e: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    unsafe {
        // The lock screen, or the question for administrator rights: it tells of no window.
        let (h, object) = if e == EVENT_SYSTEM_DESKTOPSWITCH { (GetDesktopWindow(), OBJID_WINDOW) } else { (h, object) };
        // The desktop says when the order of windows changes, the only sign that one already in front became always on top.
        let of = if e == EVENT_OBJECT_REORDER { OBJID_CLIENT } else { OBJID_WINDOW };
        if h.is_null() || object != of || child != 0 || (e == EVENT_OBJECT_REORDER && h != GetDesktopWindow()) {
            return;
        }
        let again = EVENTS.last() == Some(&(e, h as Id));
        let settling = GLIDING && settling(h as Id);
        if (e == EVENT_OBJECT_LOCATIONCHANGE && (GLIDING && !settling || again)) || (e == EVENT_OBJECT_REORDER && again) {
            return;
        }
        if EVENTS.is_empty() {
            PostThreadMessageW(GetCurrentThreadId(), WAKE, 0, 0);
        }
        EVENTS.push((e, h as Id));
    }
}

unsafe extern "system" fn desk_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_DISPLAYCHANGE => {
                UNSETTLED = true;
                SetTimer(h, TIMER_SCREENS, 500, None);
                0
            }
            WM_SETTINGCHANGE if wp == SPI_SETWORKAREA as usize => {
                SetTimer(h, TIMER_SCREENS, 500, None);
                0
            }
            WM_ENDSESSION if wp != 0 => {
                // Windows may stop us as soon as this returns, so the guard works while we wait here.
                note!("Windows is closing\r\n");
                report();
                let [ending, ended] = sys::ending();
                SetEvent(ending);
                WaitForSingleObject(ended, 4000);
                COMMANDS.push("session-quit skip-confirmation".into());
                PostThreadMessageW(GetCurrentThreadId(), WAKE, 0, 0);
                0
            }
            WM_COPYDATA => {
                let Some(s) = sys::asked(lp) else { return 0 };
                let known = matches!(s.trim(), "dump" | "trace") || s.starts_with("bar-") || s.starts_with("over-") || umbreon_config::action(&s).is_some();
                if known {
                    COMMANDS.push(s);
                    PostThreadMessageW(GetCurrentThreadId(), WAKE, 0, 0);
                }
                known as LRESULT
            }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

impl Wm {
    // ---- windows ----

    fn find(&mut self, id: Id) -> Option<&mut Tracked> {
        self.t.iter_mut().find(|t| t.id == id)
    }

    /// Takes a window in if it is one of ours to place. `on` forces a monitor, for windows found at start.
    fn consider(&mut self, h: HWND, on: Option<usize>) {
        let id = h as Id;
        if h == self.me || self.world.has(id) || self.refused.contains(&id) || !manageable(h) {
            return;
        }
        let exe = sys::exe_of(h);
        if self.cfg.ignore.iter().any(|i| *i == exe) {
            return;
        }
        self.undress(h, &exe);
        let rule = self.cfg.rule_for(&exe, &class_of(h), &title_of(h));
        let left = self.left.iter().position(|l| l.0 == id).map(|i| self.left.swap_remove(i).1);
        let back = left.and_then(|n| self.world.outs.iter().position(|o| o.name == n));
        let out = rule.output.as_deref().and_then(|n| self.output_named(n)).or(on).or(back).unwrap_or(self.world.out);
        let resizable = unsafe { GetWindowLongW(h, GWL_STYLE) as u32 } & WS_THICKFRAME != 0;
        // It is not told where to go, it is there already: a game does not like to be moved while it starts.
        let whole = !wins::titled(h);
        let there = wins::outer(h);
        let out = self.world.output_at((there.l + there.r) / 2, (there.t + there.b) / 2).filter(|_| whole).unwrap_or(out);
        let float = !whole && (rule.float.unwrap_or(!resizable) || rule.pinned == Some(true));
        // A game may be maximized and without a title bar: made smaller, it would no longer fill the screen.
        if !whole && unsafe { IsZoomed(h) } != 0 {
            unsafe { ShowWindowAsync(h, SW_RESTORE) };
        }
        let border = wins::border(h);
        let r = wins::outer(h);
        let seen = Rect::new(r.l + border.l, r.t + border.t, r.r - border.r, r.b - border.b);
        let mut win = Win::new(id);
        let o = &self.world.outs[out];
        let px = |v: i32| (v as f64 * o.scale) as i32;
        let (w, hh) = rule.size.map_or((seen.w(), seen.h()), |(w, h)| (px(w), px(h)));
        let (aw, ah) = (o.work.w(), o.work.h());
        let (x, y) = match rule.place {
            Some(p) if !p.center => (if p.right { aw - w - px(p.x) } else { px(p.x) }, if p.bottom { ah - hh - px(p.y) } else { px(p.y) }),
            None if o.rect.has(seen.l, seen.t) && !resizable => (seen.l - o.work.l, seen.t - o.work.t),
            _ => ((aw - w) / 2, (ah - hh) / 2),
        };
        win.float = Rect::at(x, y, w, hh);
        win.pinned = rule.pinned == Some(true);
        win.extent = rule.extent.unwrap_or(0.0);
        if !resizable && !whole {
            win.min = (seen.w(), seen.h());
        }
        win.mode = match (rule.full, rule.max) {
            _ if whole => Mode::Full,
            (Some(true), _) => Mode::Full,
            (_, Some(true)) if float => Mode::Max,
            _ => Mode::Normal,
        };
        let has_keys = unsafe { GetForegroundWindow() } == h;
        self.t.push(Tracked {
            id,
            x: Spring::new(0.0),
            y: Spring::new(0.0),
            size: (0, 0),
            out,
            border,
            asked: if whole { there } else { Rect::default() },
            hidden: false,
            top: false,
            held: false,
            carried: false,
            sized: 0,
            jump: true,
            tries: 0,
            own_full: whole,
            asleep: false,
            keep: Keep::No,
            keeps: rule.windowed == Some(true),
            app: app_line(&exe),
            juce: class_of(h).starts_with("JUCE_"),
        });
        note!("window: {exe}, monitor {}{}\r\n", out + 1, if float { ", floating" } else if whole { ", full screen" } else { "" });
        // As in Umbriel, a new window gets the keyboard. Windows often refuses it that, so it is given from here.
        // Never away from a full-screen window, though: that is probably a game.
        let busy = self.world.focus();
        let busy = self.world.win(busy).is_some_and(|w| w.mode == Mode::Full);
        self.world.open(win, out, float, rule.focus != Some(false) && (has_keys || on.is_none() && !busy));
        if let Some(n) = rule.workspace {
            self.world.put(id, n);
        }
        self.grab |= has_keys != (self.world.focus() == id);
        self.dirty = true;
        self.known();
        // It may have had the keyboard since before it could be seen: nothing more will be said about that.
        self.light();
    }

    /// Takes its title bar away, or gives it back, as the settings say.
    fn undress(&self, h: HWND, exe: &str) {
        let t = wins::bare(h, self.cfg.no_titles && !self.cfg.titles.iter().any(|t| t == exe));
        if !t.is_null() {
            unsafe { CloseHandle(t) };
        }
    }

    /// Tells the mouse hook which windows can be taken.
    fn known(&self) {
        keys::OURS.with(|o| {
            o.clear();
            o.extend(self.t.iter().map(|t| t.id));
        });
    }

    fn drop_window(&mut self, id: Id) {
        unsafe { (*(&raw mut RESCALED)).retain(|i| *i != id) };
        if !self.world.has(id) {
            return;
        }
        if matches!(&self.hand, Hand::Near { id: i, .. } | Hand::Carry { id: i, .. } if *i == id) || matches!(&self.hand, Hand::Pull { grip, .. } if grip.id == id) {
            self.open_hand();
        }
        // What took its place may be new: a game whose launcher goes away as it starts. It keeps the keyboard.
        let front = unsafe { GetForegroundWindow() };
        if self.world.focus() == id && front != hwnd(id) {
            self.consider(front, None);
        }
        // Windows hands the keyboard to whatever lies below, perhaps on another workspace. Ours decides instead.
        self.grab |= self.world.focus() == id;
        self.world.close(id);
        if let Some(i) = self.t.iter().position(|t| t.id == id) {
            let t = self.t.swap_remove(i);
            if t.top {
                wins::set_top(hwnd(id), false);
            }
        }
        self.known();
        self.dirty = true;
    }

    /// Whether a window is there no more. A game that hides itself as soon as another one comes to the front stays.
    fn gone(&mut self, id: Id) -> bool {
        let h = hwnd(id);
        if alive(h) {
            return false;
        }
        let front = unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) };
        let other = front != h && (self.world.has(front as Id) || front == self.me && self.world.focus() != id);
        if other && unsafe { IsWindowVisible(h) != 0 && IsIconic(h) != 0 } && let Some(t) = self.find(id) && t.own_full {
            t.asleep = true;
        }
        !self.find(id).is_some_and(|t| t.asleep) || unsafe { IsIconic(h) } == 0
    }

    /// A window sent to a monitor with another scale resized itself for it, as Windows told it to: it is given its size back at
    /// once rather than at the next check, so it does not show at the wrong size for long. False when it did not resize.
    fn settle(&mut self, id: Id) -> bool {
        // Not seen yet, and `cross` looks after it.
        if RESCALE.with(|r| r.id == id) {
            return false;
        }
        let h = hwnd(id);
        let trace = self.trace;
        let Some(t) = self.find(id) else { return false };
        let r = wins::outer(h);
        if t.held || t.carried || t.hidden || t.asked == Rect::default() || unsafe { IsZoomed(h) } != 0 {
            return false;
        }
        // Its edges become as thick as the new scale makes them, a little after it resized.
        let b = wins::border(h);
        let Some(s) = (unsafe { SETTLING.iter_mut().find(|s| s.id == id) }) else { return false };
        let now = (r.w(), r.h(), b);
        // Nothing new: what it does still is what it was told, or it has not got there yet.
        if now == s.last || (r.w(), r.h()) == (t.asked.w(), t.asked.h()) && b == t.border {
            s.last = now;
            return false;
        }
        s.last = now;
        (t.border, t.asked) = (b, Rect::default());
        if trace {
            say!("{} settle {id} is {}x{} border {}\r\n", micros() / 1000, r.w(), r.h(), b.l);
        }
        self.place();
        unsafe { SetTimer(self.me, TIMER_CHECK, 300, None) };
        true
    }

    fn output_named(&self, name: &str) -> Option<usize> {
        if name == "primary" {
            return Some(self.mons.primary);
        }
        let n = name.to_ascii_lowercase();
        self.world.outs.iter().position(|o| o.name.to_ascii_lowercase().contains(&n))
    }

    fn event(&mut self, e: u32, id: Id) {
        let h = hwnd(id);
        if self.trace {
            let front = unsafe { GetForegroundWindow() } as Id;
            say!("{} {e:#06x} {id} {} front {front} focus {}\r\n", micros() / 1000, class_of(h), self.world.focus());
        }
        match e {
            EVENT_SYSTEM_FOREGROUND => {
                doors::front();
                grab::raise();
                self.watch();
                self.foreground();
            }
            EVENT_OBJECT_REORDER => grab::raise(),
            EVENT_OBJECT_LOCATIONCHANGE => {
                if settling(id) && self.settle(id) {
                    return;
                }
                match self.find(id) {
                    Some(t) if !t.held && !t.carried && wins::outer(h) != t.asked => unsafe { _ = SetTimer(self.me, TIMER_CHECK, 80, None) },
                    Some(_) => {}
                    // It fills the screen since, or shed its title bar to do so.
                    None if h == unsafe { GetForegroundWindow() } && fills(h) => self.consider(h, None),
                    None => {}
                }
            }
            EVENT_OBJECT_SHOW | EVENT_OBJECT_UNCLOAKED | EVENT_SYSTEM_MINIMIZEEND => {
                // Explorer brings its taskbar back now and then, and a new one when it restarts.
                if self.cfg.bar && e == EVENT_OBJECT_SHOW && taskbar::is_one(h) {
                    return taskbar::hide();
                }
                if unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST != 0 {
                    grab::raise();
                }
                if let Some(t) = self.find(id).filter(|t| t.asleep) {
                    (t.asleep, t.asked, self.dirty) = (false, wins::outer(h), true);
                }
                if unsafe { GetAncestor(h, GA_ROOT) } == h {
                    self.consider(h, None);
                }
            }
            EVENT_OBJECT_DESTROY | EVENT_OBJECT_HIDE | EVENT_OBJECT_CLOAKED | EVENT_SYSTEM_MINIMIZESTART => {
                if unsafe { IsWindow(h) } == 0 {
                    self.refused.retain(|&r| r != id);
                    self.left.retain(|l| l.0 != id);
                }
                if self.world.has(id) && self.gone(id) {
                    if unsafe { IsIconic(h) } != 0 && let Some(n) = self.world.home_of(id) {
                        self.left.push((id, n.into()));
                    }
                    self.drop_window(id);
                }
            }
            EVENT_SYSTEM_MOVESIZESTART => {
                if let Some(t) = self.find(id) {
                    t.held = true;
                    if matches!(self.hand, Hand::Free) {
                        self.hand = Hand::Near { id, from: pointer(), own: Some(wins::outer(h)) };
                    }
                }
            }
            EVENT_SYSTEM_MOVESIZEEND => self.dropped(id),
            // The button could go up without us knowing.
            EVENT_SYSTEM_DESKTOPSWITCH => self.let_go(true),
            _ => {}
        }
    }

    /// Maximizing or going full screen has no event of its own, only a change of place. Asking for those of every window
    /// would wake us up each time the mouse moves, so ask for the front window's thread alone.
    fn watch(&mut self) {
        unsafe {
            if !self.near.is_null() {
                UnhookWinEvent(self.near);
                self.near = null_mut();
            }
            let h = GetForegroundWindow();
            self.watched = h;
            if h.is_null() || h == self.me {
                return;
            }
            let mut pid = 0;
            let tid = GetWindowThreadProcessId(h, &mut pid);
            let e = EVENT_OBJECT_LOCATIONCHANGE;
            self.near = SetWinEventHook(e, e, null_mut(), Some(on_event), pid, tid, WINEVENT_OUTOFCONTEXT);
        }
    }

    /// Windows' own maximize becomes ours, which keeps the window in its column.
    fn unzoom(&mut self, id: Id) {
        if self.world.has(id) && unsafe { IsZoomed(hwnd(id)) } != 0 && wins::titled(hwnd(id)) {
            unsafe { ShowWindowAsync(hwnd(id), SW_RESTORE) };
            if self.world.focus() == id {
                self.world.act(Act::ToggleMax);
            }
            if let Some(t) = self.find(id) {
                t.asked = Rect::default();
            }
            self.dirty = true;
        }
    }

    fn foreground(&mut self) {
        if self.grab {
            // About to give the keyboard to someone else: this news is older than that decision.
            return;
        }
        let f = unsafe { GetForegroundWindow() };
        if self.owed && !f.is_null() {
            (self.owed, self.dirty, self.grab) = (false, true, true);
            return;
        }
        let want = self.world.focus();
        if f.is_null() || f == self.me || f as Id == want {
            return self.light();
        }
        if want != 0 && self.gone(want) {
            return self.drop_window(want);
        }
        // A dialog stands for the window it belongs to.
        let root = unsafe { GetAncestor(f, GA_ROOTOWNER) } as Id;
        if self.world.has(root) {
            if root != want {
                self.world.focused(root);
                self.dirty = true;
            }
        } else if matches!(class_of(f).as_str(), "Progman" | "WorkerW") {
            // A click on the bare desktop picks that monitor.
            let mut p = POINT { x: 0, y: 0 };
            unsafe { GetCursorPos(&mut p) };
            if let Some(o) = self.world.output_at(p.x, p.y) {
                self.world.out = o;
            }
        } else {
            self.consider(f, None);
        }
        self.light();
    }

    // ---- the mouse ----

    /// Win and a button on a window.
    fn grasp(&mut self, id: Id, p: (i32, i32), pull: bool) {
        self.let_go(true);
        if !self.world.has(id) {
            return;
        }
        self.world.hold(id);
        (self.dirty, self.grab) = (true, true);
        if !pull {
            self.hand = Hand::Near { id, from: p, own: None };
        } else if let Some(grip) = self.world.grip(id, p.0, p.1) {
            grab::hold(grip.edges);
            self.hand = Hand::Pull { grip, from: p, at: p };
        } else {
            self.world.focused(id);
        }
    }

    /// Follows the pointer, once per picture.
    fn follow(&mut self) {
        self.busy = false;
        if matches!(self.hand, Hand::Free) {
            return;
        }
        let p = pointer();
        match &mut self.hand {
            Hand::Free => {}
            Hand::Near { id, from, own } => {
                let (id, from, own) = (*id, *from, *own);
                let k = self.world.output_at(from.0, from.1).map_or(1.0, |o| self.world.outs[o].scale);
                let far = |x: i32, y: i32| (x as f64 * x as f64 + y as f64 * y as f64) >= NEAR * NEAR * k * k;
                match own {
                    None if far(p.0 - from.0, p.1 - from.1) => self.carry(id, from, None),
                    None => {}
                    Some(was) => {
                        self.busy = true;
                        let r = wins::outer(hwnd(id));
                        if (r.w(), r.h()) != (was.w(), was.h()) || self.world.is_floating(id) {
                            // By an edge, or nothing has to make room for it: only the end matters.
                            self.hand = Hand::Free;
                        } else if far(r.l - was.l, r.t - was.t) {
                            self.carry(id, from, own);
                        }
                    }
                }
            }
            Hand::Pull { grip, from, at } => {
                if *at != p {
                    *at = p;
                    self.busy = true;
                    let ok = self.world.pull(grip, p.0 - from.0, p.1 - from.1);
                    (self.dirty, self.direct) = (true, true);
                    if !ok {
                        self.open_hand();
                    }
                }
                return;
            }
            Hand::Carry { .. } => {}
        }
        let Hand::Carry { id, by, at, tile, own } = &mut self.hand else { return };
        let (id, by, tile, own) = (*id, *by, *tile, own.is_some());
        let out = self.world.output_at(p.0, p.1);
        // Not over the bar: what was last shown still holds.
        let over = out.filter(|&o| self.world.outs[o].work.has(p.0, p.1));
        let here = if over.is_some() { p } else { *at };
        let moved = here != *at;
        *at = here;
        let mut other = false;
        if let Some(t) = self.t.iter_mut().find(|t| t.id == id) {
            let to = ((p.0 - by.0) as f64, (p.1 - by.1) as f64);
            other = out.is_some_and(|o| o != t.out);
            t.out = out.unwrap_or(t.out);
            if !own {
                self.busy |= (t.x.pos, t.y.pos) != to;
                (t.x, t.y) = (Spring::new(to.0), Spring::new(to.1));
            }
        }
        self.busy |= moved || own;
        if !tile {
            return;
        }
        let slid = self.drift(p, over);
        if let Some(o) = self.world.output_at(here.0, here.1) {
            grab::hint(self.world.hint(o, self.world.outs[o].active, here.0, here.1), other);
        }
        self.dirty |= slid;
        self.direct |= slid;
        self.busy |= grab::step() || self.drift.is_some();
    }

    /// Scrolls the strip while the pointer is near one of its ends. True when it moved.
    fn drift(&mut self, p: (i32, i32), over: Option<usize>) -> bool {
        let now = micros();
        let near = over.and_then(|o| {
            let (work, k) = (self.world.outs[o].work, self.world.outs[o].scale);
            let zone = (ZONE * k).min(work.w() as f64 / 2.0);
            let (left, right) = (zone - (p.0 - work.l) as f64, zone - (work.r - p.0) as f64);
            let deep = left.max(right);
            (deep > 0.0).then(|| (o, right > left, SPEED * k * (deep / zone).min(1.0)))
        });
        let Some((out, right, speed)) = near else {
            self.drift = None;
            return false;
        };
        let d = match self.drift {
            Some(d) if (d.out, d.right) == (out, right) => d,
            _ => Drift { out, right, since: now, last: now, rest: 0.0 },
        };
        if now - d.since < WAIT {
            self.drift = Some(Drift { last: now, ..d });
            return false;
        }
        let by = speed * (now - d.last).min(50_000) as f64 / 1e6 + d.rest;
        let whole = by as i32;
        self.drift = Some(Drift { last: now, rest: by - whole as f64, ..d });
        let slid = whole != 0 && self.world.slide(out, if right { whole } else { -whole });
        if whole != 0 && !slid {
            // At the end: nothing more to wait for, until the pointer comes back here.
            self.drift = None;
        }
        slid
    }

    /// It is a drag: the window leaves its place and goes with the pointer.
    fn carry(&mut self, id: Id, from: (i32, i32), own: Option<Rect>) {
        let tile = !self.world.is_floating(id);
        let scale = self.scale_of(id);
        let Some(i) = self.t.iter().position(|t| t.id == id) else { return };
        let corner = (self.t[i].x.pos as i32, self.t[i].y.pos as i32);
        let mut by = (from.0 - corner.0, from.1 - corner.1);
        if tile {
            if !self.world.lift(id, true) {
                self.hand = Hand::Free;
                return;
            }
        } else if let Some(w) = self.world.win(id).filter(|w| w.mode != Mode::Normal) {
            // One that filled the screen gets its size back, still held by the same part of it.
            let was = self.t[i].size;
            (w.mode, self.t[i].size) = (Mode::Normal, (w.float.w(), w.float.h()));
            by.0 = (by.0 as i64 * w.float.w() as i64 / was.0.max(1) as i64) as i32;
            by.1 = by.1.min(w.float.h() - (10.0 * scale) as i32);
        }
        let t = &mut self.t[i];
        t.carried = own.is_none();
        t.hidden = false;
        // Above everything, pinned windows included. `sync` puts it back where it belongs.
        t.top = true;
        wins::set_top(hwnd(id), true);
        grab::sheer(id);
        if own.is_none() {
            grab::hold(0);
        }
        (self.dirty, self.busy, self.drift) = (true, true, None);
        self.hand = Hand::Carry { id, by, at: from, tile, own };
    }

    /// Nothing is held any more, whatever becomes of the window.
    fn open_hand(&mut self) -> Hand {
        grab::free();
        grab::sheer(0);
        (self.busy, self.drift) = (false, None);
        core::mem::replace(&mut self.hand, Hand::Free)
    }

    /// The button went up. `back`: the window returns to where it was.
    fn let_go(&mut self, back: bool) {
        // Where the pointer is now, not where it was at the last picture.
        if !back {
            self.follow();
        }
        match self.open_hand() {
            Hand::Free | Hand::Near { .. } => return,
            Hand::Pull { grip, .. } => self.world.settle(grip.id),
            Hand::Carry { id, at, tile, .. } => {
                let to = self.world.output_at(at.0, at.1).unwrap_or(self.world.out);
                let Some(t) = self.find(id) else { return };
                let seen = seen(t);
                (t.held, t.carried, t.asked) = (false, false, Rect::default());
                // Slides home from where it was dropped.
                (t.out, t.x, t.y) = (to, Spring::new(seen.l as f64), Spring::new(seen.t as f64));
                match (tile, back) {
                    (true, false) => _ = self.world.drop_on(to, self.world.outs[to].active, at, (0, 0)),
                    (true, true) => _ = self.world.drop_back(),
                    (false, false) => self.world.dragged_float(id, seen, to),
                    (false, true) => {}
                }
            }
        }
        (self.dirty, self.grab) = (true, true);
    }

    /// The user let go of a window's title bar, or of its edge.
    fn dropped(&mut self, id: Id) {
        self.follow();
        if let Hand::Carry { id: i, own: Some(was), .. } = self.hand && i == id {
            // Escape puts it back where it was.
            return self.let_go(wins::outer(hwnd(id)) == was);
        }
        if matches!(self.hand, Hand::Near { own: Some(_), .. }) {
            self.hand = Hand::Free;
        }
        let Some(t) = self.find(id) else { return };
        let (asked, b) = (t.asked, t.border);
        (t.held, t.asked, t.jump) = (false, Rect::default(), false);
        let r = wins::outer(hwnd(id));
        let seen = Rect::new(r.l + b.l, r.t + b.t, r.r - b.r, r.b - b.b);
        // Slides home from where it was dropped.
        (t.x.pos, t.y.pos, t.x.vel, t.y.vel) = (seen.l as f64, seen.t as f64, 0.0, 0.0);
        let mut p = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p) };
        let to = self.world.output_at(p.x, p.y).unwrap_or(self.world.out);
        if self.world.is_floating(id) {
            self.world.dragged_float(id, seen, to);
        } else if (r.w(), r.h()) != (asked.w(), asked.h()) && self.world.outs[to].scale == self.scale_of(id) {
            self.world.resized_tile(id, seen.w());
        }
        self.dirty = true;
    }

    /// A program's own full screen, kept in the window's place; or back from it.
    fn windowed(&mut self) {
        let id = self.world.focus();
        let Some(t) = self.t.iter_mut().find(|t| t.id == id) else { return };
        t.tries = 0;
        if t.own_full {
            (t.keep, t.own_full, t.asked) = (Keep::On(made(hwnd(id))), false, Rect::default());
            unsafe { SetTimer(self.me, TIMER_CHECK, 300, None) };
        } else {
            // Only the program can show its full screen: it is asked with the key nearly all know.
            if t.keep == Keep::No {
                t.keep = Keep::Next;
            }
            self.f11 = (id, micros() + 3_000_000);
            unsafe { SetTimer(self.me, TIMER_F11, 20, None) };
        }
        self.world.set_full(id, false);
        self.dirty = true;
    }

    /// Sends F11 once the shortcut's own keys are up, then forgets about it if nothing came of it.
    fn f11(&mut self) {
        let (id, until) = self.f11;
        let sent = until == 0;
        let late = micros() > until;
        if !sent && !late && [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].iter().any(|k| unsafe { GetAsyncKeyState(*k as i32) } < 0) {
            unsafe { SetTimer(self.me, TIMER_F11, 20, None) };
            return;
        }
        if !sent && !late && unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) } == hwnd(id) {
            unsafe {
                tap(VK_F11, 0x57, 0);
                SetTimer(self.me, TIMER_F11, 2000, None);
            }
            self.f11.1 = 0;
        } else if let Some(t) = self.t.iter_mut().find(|t| t.id == id && t.keep == Keep::Next) {
            t.keep = Keep::No;
        }
    }

    fn scale_of(&self, id: Id) -> f64 {
        self.t.iter().find(|t| t.id == id).and_then(|t| self.world.outs.get(t.out)).map_or(1.0, |m| m.scale)
    }

    // ---- actions ----

    /// Has the bar show this box, or none. False without a bar.
    fn board(&mut self, b: Board) -> bool {
        let ok = sys::ask(bar::CLASS, &alloc::format!("{} board {}", self.world.out, b as u8)) == 0;
        self.board = if ok { b } else { Board::None };
        keys::board(self.board);
        ok
    }

    fn run(&mut self, d: Do) {
        match d {
            Do::Act(a) => {
                if self.world.act(a) {
                    (self.dirty, self.grab) = (true, true);
                }
            }
            Do::Spawn(c) => sys::spawn(&c),
            Do::Shell(c) => {
                sys::ask(bar::CLASS, &alloc::format!("{} {c}", self.world.out));
            }
            Do::Over(on) => self.over(on),
            Do::Close => unsafe {
                let f = if self.over == 1 { hwnd(self.world.focus()) } else { GetForegroundWindow() };
                if !f.is_null() && f != self.me && !matches!(class_of(f).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
                    PostMessageW(f, WM_SYSCOMMAND, SC_CLOSE as usize, 0);
                }
            },
            Do::Quit(sure) => self.quit = sure || self.board == Board::Quit || !self.board(Board::Quit),
            Do::Windowed => self.windowed(),
            Do::Keys(on) => {
                let up = self.board == Board::Keys;
                if on.unwrap_or(!up) != up {
                    self.board(if up { Board::None } else { Board::Keys });
                }
            }
            Do::PassKeys => {
                let was = keys::PASS.fetch_xor(true, core::sync::atomic::Ordering::AcqRel);
                note!("shortcuts {}\r\n", if was { "taken back" } else { "left to programs" });
            }
            Do::Reload => self.load(),
        }
    }

    // ---- the overview ----

    /// Opens or closes it. The bar shows it, being the one that draws; everything else about it is here.
    fn over(&mut self, on: Option<bool>) {
        let on = on.unwrap_or(self.over != 1);
        if on == (self.over == 1) || !self.cfg.bar {
            return;
        }
        self.let_go(true);
        let ok = if on {
            self.described = self.scene();
            sys::ask(bar::CLASS, &format!("over open\n{}", self.described)) == 0
        } else {
            self.world.drop_back();
            sys::ask(bar::CLASS, "over shut") == 0
        };
        self.over = if ok { 2 - on as u8 } else { 0 };
        (self.dirty, self.grab) = (true, true);
    }

    /// Every workspace of every monitor, for the overview.
    fn scene(&mut self) -> String {
        let air = self.world.lifted();
        let mut s = ui::Scene { focused: self.world.out, air: None, screens: Vec::new() };
        for (i, o) in self.world.outs.iter().enumerate() {
            let rows = self.world.rows(i).into_iter().map(|r| ui::Row {
                key: r.key,
                focus: r.focus,
                cards: r.cards.into_iter().map(|c| ui::Card { id: c.id, r: c.rect.shift(-o.rect.l, -o.rect.t), hidden: c.hidden }).collect(),
            });
            s.screens.push(ui::Screen { at: o.rect, k: o.scale as f32, top: o.work.t - o.rect.t, active: o.active, rows: rows.collect() });
        }
        if air != 0 && let Some(t) = self.find(air) {
            s.air = Some((air, t.size.0, t.size.1));
        }
        s.write()
    }

    fn describe(&mut self) {
        let s = self.scene();
        if s != self.described {
            self.described = s;
            sys::ask(bar::CLASS, &format!("over scene\n{}", self.described));
        }
    }

    /// What was done in it.
    fn heard(&mut self, s: &str) {
        let what = s.split(' ').next().unwrap_or("");
        let v: Vec<i64> = s.split(' ').skip(1).filter_map(|v| v.parse().ok()).collect();
        let n = |i: usize| v.get(i).copied().unwrap_or(0);
        let (id, o, row) = (n(0) as Id, n(0) as usize, n(1) as usize);
        let monitor = matches!(what, "go" | "step" | "side" | "above" | "drop" | "between");
        if monitor && o >= self.world.outs.len() {
            return;
        }
        if matches!(what, "go" | "step" | "side") {
            self.world.out = o;
        }
        let (left, top) = if monitor { (self.world.outs[o].rect.l, self.world.outs[o].rect.t) } else { (0, 0) };
        let at = (n(2) as i32 + left, n(3) as i32 + top);
        match what {
            "gone" => self.over = 0,
            "shut" => return self.over(Some(false)),
            "focus" | "go" => {
                if what == "go" {
                    self.world.act(Act::Workspace(row + 1));
                } else if self.world.has(id) {
                    self.world.focused(id);
                }
                return self.over(Some(false));
            }
            "close" if self.world.has(id) => unsafe {
                PostMessageW(hwnd(id), WM_SYSCOMMAND, SC_CLOSE as usize, 0);
            },
            "step" => _ = self.world.act(Act::WorkspaceStep(n(1) as i32)),
            "side" => _ = self.world.act(Act::Focus(if n(1) < 0 { Dir::Left } else { Dir::Right })),
            "arrow" => {
                let (d, by) = match s.split(' ').nth(1) {
                    Some("left") => (Dir::Left, 0),
                    Some("right") => (Dir::Right, 0),
                    Some("up") => (Dir::Up, -1),
                    _ => (Dir::Down, 1),
                };
                if !self.world.act(Act::Focus(d)) && by != 0 {
                    self.world.act(Act::WorkspaceStep(by));
                }
            }
            "lift" => _ = self.world.lift(id, false),
            "above" => {
                let r = self.world.hint(o, row, at.0, at.1).map_or(String::new(), |r| format!(" {} {} {} {}", r.l - left, r.t - top, r.w(), r.h()));
                sys::ask(bar::CLASS, &format!("over hint {o} {row}{r}"));
                return;
            }
            "drop" => _ = self.world.drop_on(o, row, at, (n(4) as i32 + left, n(5) as i32 + top)),
            "between" => _ = self.world.drop_between(o, row),
            "back" => _ = self.world.drop_back(),
            _ => {}
        }
        (self.dirty, self.grab) = (true, true);
    }

    /// From `umbreon --do`.
    fn command(&mut self, s: &str) {
        if s.trim() == "dump" {
            sys::write(&sys::beside(sys::STATE), &self.dump());
        } else if s.trim() == "trace" {
            self.trace = !self.trace;
        } else if let Some(s) = s.strip_prefix("over-") {
            self.heard(s);
        } else if let Some(s) = s.strip_prefix("bar-") {
            let mut p = s.split(' ');
            let what = p.next();
            let out = p.next().and_then(|n| n.parse().ok()).filter(|&o: &usize| o < self.world.outs.len());
            match (what, out, p.next()) {
                (Some("ready"), ..) => {
                    self.told.clear();
                    self.dirty = true;
                    if !self.wrong.is_empty() {
                        self.warn();
                    }
                    if core::mem::take(&mut self.hello) && self.cfg.sheet {
                        self.board(Board::Keys);
                    } else {
                        // Another bar knows of nothing.
                        self.board(self.board);
                    }
                }
                // Its menu took the keyboard.
                (Some("done"), ..) if self.over == 1 => _ = sys::ask(bar::CLASS, "over keys"),
                (Some("done"), ..) => (self.dirty, self.grab) = (true, true),
                (Some("space"), Some(o), Some(n)) => {
                    (self.world.out, self.dirty, self.grab) = (o, true, true);
                    if let Ok(n) = n.parse() {
                        self.world.act(Act::Workspace(n));
                    }
                }
                (Some("focus"), ..) => {
                    if let Some(id) = s.split(' ').nth(1).and_then(|n| n.parse::<Id>().ok()).filter(|i| self.world.has(*i)) {
                        self.world.focused(id);
                        (self.dirty, self.grab) = (true, true);
                    }
                }
                (Some("step"), Some(o), Some(d)) => {
                    (self.world.out, self.dirty, self.grab) = (o, true, true);
                    self.world.act(Act::WorkspaceStep(if d == "up" { -1 } else { 1 }));
                }
                _ => {}
            }
        } else if let Some(d) = umbreon_config::action(s) {
            self.run(d);
        }
    }

    /// A mistake in the file keeps the settings in use.
    fn load(&mut self) {
        let first = self.cfg.binds.is_empty();
        // At a scale where the smallest change is seen.
        let room = || taskbar::room(&Rect::new(0, 0, 9999, 9999), 2.0);
        let was = room();
        keep::read();
        if self.cfg.bar && room() != was {
            self.world.outs.iter_mut().for_each(|o| o.work = taskbar::room(&o.rect, o.scale));
            self.dirty = true;
        }
        if !first {
            // It reads them itself.
            sys::ask(bar::CLASS, "0 prefs");
        }
        self.wrong = match settings::read(true) {
            Ok(mut c) => {
                // For the bar, which reads them itself when it shows them.
                c.written = Vec::new();
                // Umbriel's file has things Windows cannot do: only what is wrong since the last time is worth telling.
                let new: Vec<String> = c.skipped.iter().filter(|s| !first && !self.cfg.skipped.contains(s)).map(|s| told(s)).collect();
                if self.cfg != c {
                    self.take(c);
                }
                if new.is_empty() { String::new() } else { format!("warning\n{}", new.join("\n")) }
            }
            Err(e) => {
                note!("settings refused, the previous ones stay: {e}\r\n");
                if first {
                    self.take(settings::own());
                }
                format!("error\n{e}")
            }
        };
        if !first {
            self.warn();
        }
    }

    fn take(&mut self, c: Config) {
        note!("settings: {} shortcuts, {} window rules\r\n", c.binds.len(), c.windows.len());
        for s in &c.skipped {
            say!("  skipped: {s}\r\n");
        }
        keys::set(c.binds.clone());
        let mons: Vec<Rect> = self.world.outs.iter().map(|o| o.rect).collect();
        self.watch_corners(&mons, &c);
        self.world.rules = c.rules.clone();
        let titles = self.cfg.no_titles != c.no_titles || self.cfg.titles != c.titles;
        self.cfg = c;
        doors::doors().smooth = self.cfg.seamless_mouse;
        self.measure();
        if titles {
            self.t.iter().for_each(|t| self.undress(hwnd(t.id), &sys::exe_of(hwnd(t.id))));
        }
        self.dirty = true;
    }

    /// Has the bar show what is wrong with the settings, or nothing.
    fn warn(&self) {
        sys::ask(bar::CLASS, &format!("{} banner {}", self.world.out, self.wrong));
    }

    fn watch_corners(&self, mons: &[Rect], c: &Config) {
        let which: Vec<(usize, u32)> = c.corners.iter().map(|c| (c.0, c.1)).collect();
        corners::open(mons, &which, (self.me, CORNER));
    }

    /// Tells the bar which workspace each monitor shows, when that changed.
    fn tell(&mut self) {
        let keys: Vec<Vec<u32>> = self.world.outs.iter().map(|o| o.spaces.iter().map(|s| s.key).collect()).collect();
        let now: Vec<(usize, isize)> = (0..self.world.outs.len())
            .map(|i| {
                let o = &self.world.outs[i];
                let used = o.spaces.iter().take(32).enumerate().fold(0u32, |a, (n, s)| a | (!s.is_empty() as u32) << n);
                let flags = ((self.world.covered(i) || self.under == Some(i)) as usize) << 24 | ((self.world.out == i) as usize) << 25;
                // Which ones went, by their place before, and which came, by their place now.
                let (new, old) = (&keys[i], self.keys.get(i));
                let missing = |a: &[u32], b: &[u32]| a.iter().take(16).enumerate().fold(0u64, |m, (n, k)| m | (!b.contains(k) as u64) << n);
                let (gone, born) = old.filter(|o| !o.is_empty()).map_or((0, 0), |old| (missing(old, new), missing(new, old)));
                (i | o.active.min(255) << 8 | o.spaces.len().min(32) << 16 | flags, (used as u64 | gone << 32 | born << 48) as isize)
            })
            .collect();
        self.keys = keys;
        // Workspaces that came or went are always told, even when the same thing happened just before.
        let moved = now.iter().any(|(_, l)| *l as u64 >> 32 != 0);
        if moved || now != self.told {
            let b = unsafe { FindWindowW(bar::CLASS, null()) };
            for (w, l) in &now {
                if !b.is_null() {
                    unsafe { PostMessageW(b, bar::SPACES, *w, *l) };
                }
            }
            self.told = now;
        }
    }

    fn dump(&self) -> String {
        let mut s = String::new();
        let f = unsafe { GetForegroundWindow() } as Id;
        let _ = write!(s, "focus {} foreground {} out {} frames {}\n", self.world.focus(), if f == self.me as Id { 0 } else { f }, self.world.out, self.frames);
        let d = doors::doors();
        let _ = write!(s, "mouse seamless {} crossed {} dragged {} last {} px past the edge, monitors {:?} mm high\n", d.smooth, d.crossed, d.dragged, d.last, &d.mm[..self.world.outs.len()]);
        for (i, o) in self.world.outs.iter().enumerate() {
            let r = o.rect;
            let _ = write!(s, "out {i} [{}] {},{} {}x{} scale {:.2} work-h {} active {} of {}\n", o.name, r.l, r.t, r.w(), r.h(), o.scale, o.work.h(), o.active + 1, o.spaces.len());
            for (n, sp) in o.spaces.iter().enumerate() {
                let cols: Vec<Vec<Id>> = sp.cols.iter().map(|c| c.rows.iter().map(|w| w.id).collect()).collect();
                let floats: Vec<Id> = sp.floats.iter().map(|w| w.id).collect();
                let _ = write!(s, "  space {} key {} focus {} scroll {} cols {cols:?} floats {floats:?}\n", n + 1, sp.key, sp.focus, sp.scroll);
            }
        }
        for t in &self.t {
            let h = hwnd(t.id);
            let (r, b) = (wins::outer(h), t.border);
            let v = Rect::new(r.l + b.l, r.t + b.t, r.r - b.r, r.b - b.b);
            let want = Rect::at(t.x.to as i32, t.y.to as i32, t.size.0, t.size.1);
            let on = !t.hidden && self.world.outs.get(t.out).is_some_and(|m| want.hits(&m.rect));
            let ok = if on { (v.l, v.t, v.w(), v.h()) == (want.l, want.t, want.w(), want.h()) } else { !self.world.outs.iter().any(|o| o.rect.hits(&r)) };
            let _ = write!(
                s,
                "win {} [{}] {} want {},{} {}x{} is {},{} {}x{} {} top {}\n",
                t.id, sys::exe_of(h), if on { "shown" } else { "away" }, want.l, want.t, want.w(), want.h(), v.l, v.t, v.w(), v.h(),
                if ok { "OK" } else { "WRONG" }, t.top as u8
            );
        }
        s
    }

    // ---- monitors ----

    fn screens(&mut self) {
        unsafe { UNSETTLED = false };
        self.let_go(true);
        if self.cfg.bar {
            taskbar::hide();
        }
        let mut now = screen::read();
        if now.n == 0 {
            return;
        }
        if !desk::is_clear(&now.rect[..now.n]) {
            let old = now;
            self.desk = (0..old.n).map(|i| (old.dev[i], old.rect[i])).collect();
            let to = desk::staircase(&old.rect[..old.n], old.primary);
            let e = screen::arrange(&old.rect[..old.n], &to[..old.n]);
            if e != 0 {
                note!("monitors: Windows refused to place them corner to corner, code {e}\r\n");
            }
            unsafe { Sleep(500) };
            now = screen::read();
            if e == 0 && !desk::is_clear(&now.rect[..now.n]) {
                note!("monitors: still side by side, windows will show over the edge of the next one\r\n");
            }
        }

        let first = self.world.outs.is_empty();
        let mut before = [Rect::default(); desk::MAX];
        let mut outs = Vec::new();
        for i in 0..now.n {
            before[i] = self.desk.iter().find(|(d, _)| *d == now.dev[i]).map_or(now.rect[i], |d| d.1);
            let (label, n) = screen::label(&now.dev[i]);
            let name = format!("{} {}", sys::narrow(&now.dev[i]), sys::narrow(&label[..n]));
            let mut work = now.work[i];
            if self.cfg.bar {
                // The whole monitor but the bar, whatever Explorer reserves for its hidden taskbar.
                work = taskbar::room(&now.rect[i], now.dpi[i] as f64 / 96.0);
            }
            outs.push(Output { name, rect: now.rect[i], work, desk: before[i], scale: now.dpi[i] as f64 / 96.0, ..Output::default() });
        }
        self.mons = now;
        self.world.set_outputs(outs);
        if first {
            self.world.out = now.primary;
        }
        doors::open(&before[..now.n], &now.rect[..now.n]);
        self.measure();
        self.watch_corners(&now.rect[..now.n], &self.cfg);
        for t in &mut self.t {
            (t.asked, t.jump) = (Rect::default(), true);
        }
        (self.dirty, self.grab) = (true, true);
        unsafe { SetTimer(self.me, TIMER_CHECK, 1000, None) };
    }

    /// How high the monitors really are, for the mouse to cross level: what the settings say, else what the monitors say.
    fn measure(&self) {
        let m = &self.mons;
        let mut all: Vec<(Rect, usize)> = (0..m.n).map(|i| (self.desk.iter().find(|(d, _)| *d == m.dev[i]).map_or(m.rect[i], |d| d.1), i)).collect();
        all.sort_unstable_by_key(|(r, _)| (r.l, r.t));
        for (n, (r, i)) in all.into_iter().enumerate() {
            let across = ((r.w() as u64).pow(2) + (r.h() as u64).pow(2)).isqrt().max(1);
            // In tenths of an inch, from corner to corner.
            let said = self.cfg.monitor_sizes.get(n).map_or(0, |d| (*d as u64 * 254 * r.h() as u64 / 100 / across) as i32);
            doors::doors().mm[i] = if said > 0 { said } else { screen::high(&m.dev[i], &r) };
        }
    }

    // ---- placing ----

    /// Takes over what `World` decided.
    fn sync(&mut self) {
        let direct = take(&mut self.direct);
        for g in self.world.targets() {
            let Some(t) = self.t.iter_mut().find(|t| t.id == g.id && !t.carried) else { continue };
            // Nothing is seen of it under the overview, which does the sliding.
            let mut jump = take(&mut t.jump) || t.hidden || self.over != 0;
            if t.out != g.out && !jump {
                let at = Rect::at(t.x.pos as i32, t.y.pos as i32, t.size.0, t.size.1);
                jump = true;
                if let (Some(a), Some(b)) = (self.world.outs.get(t.out), self.world.outs.get(g.out)) && !g.hidden && !t.own_full && t.keep == Keep::No && g.rect.hits(&b.rect) {
                    // Dropped there by hand, it slides home from where it is.
                    jump = !at.hits(&b.rect);
                    if at.hits(&a.rect) {
                        let k = b.scale / a.scale;
                        (t.x.pos, t.y.pos) = desk::enter((a.rect, a.desk, a.scale), (b.rect, b.desk, b.scale), t.x.pos, t.y.pos);
                        (t.x.vel, t.y.vel) = (t.x.vel * k, t.y.vel * k);
                        jump = false;
                    }
                }
            }
            let was = (t.x.to, t.y.to);
            (t.x.to, t.y.to) = (g.rect.l as f64, g.rect.t as f64);
            if direct {
                (t.x.pos, t.y.pos) = (t.x.pos + t.x.to - was.0, t.y.pos + t.y.to - was.1);
            }
            if jump {
                (t.x, t.y) = (Spring::new(t.x.to), Spring::new(t.y.to));
            }
            if t.size != (g.rect.w(), g.rect.h()) || t.out != g.out {
                (t.size, t.tries) = ((g.rect.w(), g.rect.h()), 0);
            }
            // The screen it was on may be gone: unplugged, or turned off by a game changing the display.
            let scale = |o: usize| self.world.outs.get(o).map(|m| m.scale);
            if t.out != g.out && scale(t.out) != scale(g.out) {
                let (r, b) = (wins::outer(hwnd(t.id)), wins::border(hwnd(t.id)));
                unsafe { SETTLING.retain(|s| s.id != t.id) };
                unsafe { SETTLING.push(Settling { id: t.id, until: micros() + 600_000, last: (r.w(), r.h(), b) }) };
            }
            (t.out, t.hidden) = (g.out, g.hidden);
            if t.top != g.top {
                t.top = g.top;
                wins::set_top(hwnd(t.id), g.top);
                grab::raise();
            }
        }
    }

    /// Out of sight, a window keeps the scale Windows gave it last, maybe another monitor's, and would resize itself coming back
    /// into view, in front of everyone (Notepad: 2554x1393, then 1703x929 for 400 ms). Such a one is seen to by `rescale`.
    /// True when one is, and it is worth looking again.
    fn rescale_parked(&mut self) -> bool {
        for t in &self.t {
            let tried = unsafe { &mut *(&raw mut RESCALED) };
            // What covers the screen by itself, a game, is left alone.
            if t.held || t.carried || t.asleep || t.own_full || t.asked == Rect::default() || self.world.outs.iter().any(|o| o.rect.hits(&t.asked)) {
                // Seen again since: what Windows does to it next is worth another try.
                tried.retain(|i| *i != t.id);
                continue;
            }
            let (h, Some(m)) = (hwnd(t.id), self.world.outs.get(t.out)) else { continue };
            if !alive(h) || !misscaled(h, m.scale) {
                tried.retain(|i| *i != t.id);
                continue;
            }
            // One at a time.
            let now = micros();
            let (busy, until) = RESCALE.with(|r| (r.id != 0, r.until));
            if busy {
                return now < until;
            }
            // One try, until it has the right one: some may never take it.
            if tried.contains(&t.id) {
                continue;
            }
            tried.push(t.id);
            if self.trace {
                say!("{} rescale {} dpi {}\r\n", now / 1000, t.id, unsafe { GetDpiForWindow(h) });
            }
            let there = Rect::at(m.rect.l, m.rect.t, t.asked.w(), t.asked.h());
            RESCALE.with(|r| *r = Rescale { id: t.id, there, back: t.asked, scale: m.scale, until: now + 500_000, show: false });
            unsafe {
                let thread = CreateThread(null(), 0, Some(rescale), null(), 0, null_mut());
                if thread.is_null() {
                    RESCALE.with(|r| r.id = 0);
                }
                CloseHandle(thread);
            }
            return true;
        }
        false
    }
    /// Asks Windows for the present positions. A window out of sight is parked once and then left alone.
    /// True when at least one was asked to move.
    fn place(&mut self) -> bool {
        let (mut denied, mut moved) = (0, false);
        let (pulled, now) = (matches!(self.hand, Hand::Pull { .. }), micros());
        for t in &mut self.t {
            if t.held || t.asleep {
                continue;
            }
            let round = |v: f64| if v < 0.0 { (v - 0.5) as i32 } else { (v + 0.5) as i32 };
            let seen = Rect::at(round(t.x.pos), round(t.y.pos), t.size.0, t.size.1);
            let b = t.border;
            let mut to = Rect::new(seen.l - b.l, seen.t - b.t, seen.r + b.r, seen.b + b.b);
            let parked = t.hidden || !t.carried && !desk::shows(&self.mons.rect[..self.mons.n], t.out, &seen, &to);
            if parked {
                let (x, y) = desk::park(&self.mons.rect[..self.mons.n], t.out, to.w(), to.h());
                to = Rect::at(x, y, to.w(), to.h());
            }
            if to == t.asked {
                continue;
            }
            if RESCALE.with(|r| r.id == t.id && now < r.until) {
                self.busy = true;
                continue;
            }
            // Sent to a monitor with another scale. Not a game, nor what cannot be stretched.
            let own = self.world.outs.get(t.out).map_or(1.0, |m| m.scale);
            let mons = &self.mons.rect[..self.mons.n];
            let home = Rect::at(round(t.x.to), round(t.y.to), t.size.0, t.size.1);
            let goes = !t.hidden && !t.carried && !t.own_full && t.keep == Keep::No && mons.get(t.out).is_some_and(|m| home.hits(m));
            if goes && misscaled(hwnd(t.id), own) && made(hwnd(t.id)) & WS_THICKFRAME != 0 {
                let busy = RESCALE.with(|r| r.id);
                if busy == t.id {
                    continue;
                }
                // One at a time: another one goes as it can.
                if busy == 0 && desk::owner(mons, &wins::outer(hwnd(t.id))) != t.out {
                    // Its invisible borders will be others.
                    let (old, new) = (wins::edge(unsafe { GetDpiForWindow(hwnd(t.id)) }), wins::edge((own * 96.0 + 0.5) as u32));
                    let f = |v: i32| if v == old { new } else { v };
                    t.border = Rect::new(f(b.l), f(b.t), f(b.r), f(b.b));
                    let b = t.border;
                    to = Rect::new(seen.l - b.l, seen.t - b.t, seen.r + b.r, seen.b + b.b);
                    if parked {
                        let (x, y) = desk::park(mons, t.out, to.w(), to.h());
                        to = Rect::at(x, y, to.w(), to.h());
                    }
                    let there = Rect::at(mons[t.out].l, mons[t.out].t, to.w(), to.h());
                    RESCALE.with(|r| *r = Rescale { id: t.id, there, back: to, scale: own, until: now + 500_000, show: true });
                    let thread = unsafe { CreateThread(null(), 0, Some(rescale), null(), 0, null_mut()) };
                    if thread.is_null() {
                        RESCALE.with(|r| r.id = 0);
                    } else {
                        unsafe { CloseHandle(thread) };
                        if self.trace {
                            say!("{} cross {} to {},{} {}x{}\r\n", now / 1000, t.id, to.l, to.t, to.w(), to.h());
                        }
                        (t.asked, t.sized, moved) = (to, now, true);
                        continue;
                    }
                }
            }
            // Coming back into view before `rescale_parked` saw to it: it will resize itself on the way.
            if !parked && t.asked != Rect::default() && !settling(t.id) && !self.world.outs.iter().any(|o| o.rect.hits(&t.asked)) {
                if self.world.outs.get(t.out).is_some_and(|m| misscaled(hwnd(t.id), m.scale)) {
                    unsafe { SETTLING.retain(|s| s.id != t.id) };
                    unsafe { SETTLING.push(Settling { id: t.id, until: now + 600_000, last: (t.asked.w(), t.asked.h(), t.border) }) };
                }
            }
            let mut f = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
            if (t.asked.w(), t.asked.h()) == (to.w(), to.h()) {
                f |= SWP_NOSIZE;
            } else {
                // Pulled by an edge: a program that cannot keep up gets the next size once it did this one, or gave up.
                if pulled && t.asked != Rect::default() && now - t.sized < 100_000 {
                    let r = wins::outer(hwnd(t.id));
                    if (r.w(), r.h()) != (t.asked.w(), t.asked.h()) {
                        self.busy = true;
                        continue;
                    }
                }
                t.sized = now;
            }
            if matches!(t.keep, Keep::On(_)) {
                // Browsers refuse any other size than the screen's when they are asked first.
                f |= SWP_NOSENDCHANGING;
            }
            // Only moved, not stretched: some programs, JUCE's ones, use the warning that comes first to pull themselves back
            // onto a screen, and then show behind the others. Without it nothing else is lost: their size is not asked about.
            if f & SWP_NOSIZE != 0 && (parked || t.juce) {
                f |= SWP_NOSENDCHANGING;
            }
            if !t.hidden && t.asked != Rect::default() {
                let r = wins::outer(hwnd(t.id));
                let s = unsafe { &mut SEEN[t.app] };
                s.moves += 1;
                s.behind += ((r.l, r.t) != (t.asked.l, t.asked.t)) as u32;
            }
            if self.trace {
                say!("{} place {} {},{} {}x{}\r\n", now / 1000, t.id, to.l, to.t, to.w(), to.h());
            }
            (t.asked, moved) = (to, true);
            let ok = unsafe { SetWindowPos(hwnd(t.id), null_mut(), to.l, to.t, to.w(), to.h(), f) };
            if ok == 0 && unsafe { GetLastError() } == ERROR_ACCESS_DENIED {
                denied = t.id;
            }
        }
        if denied != 0 {
            note!("window left alone, it belongs to an administrator program: {}\r\n", sys::exe_of(hwnd(denied)));
            self.refused.push(denied);
            self.drop_window(denied);
        }
        moved
    }

    /// Compares what the windows did with what was asked, once they had time to do it.
    fn check(&mut self) {
        unsafe { KillTimer(self.me, TIMER_CHECK) };
        let mut again = false;
        let (mut learned, mut adopted, mut full, mut zoomed) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for t in &mut self.t {
            let h = hwnd(t.id);
            if t.held || t.carried || t.hidden || !alive(h) {
                continue;
            }
            if unsafe { IsZoomed(h) } != 0 {
                zoomed.push(t.id);
                continue;
            }
            let b = wins::border(h);
            let r = wins::outer(h);
            let Some(m) = self.world.outs.get(t.out).map(|m| m.rect) else { continue };
            let covers = r.l <= m.l && r.t <= m.t && r.r >= m.r && r.b >= m.b;
            if self.trace && r != t.asked {
                say!("{} check {} is {},{} {}x{} asked {},{} {}x{} border {} was {} tries {}\r\n", micros() / 1000, t.id, r.l, r.t, r.w(), r.h(), t.asked.l, t.asked.t, t.asked.w(), t.asked.h(), b.l, t.border.l, t.tries);
            }
            let style = made(h);
            if matches!(t.keep, Keep::On(s) if s != style) {
                t.keep = Keep::No;
            }
            if covers != t.own_full && (r.w(), r.h()) != (t.asked.w(), t.asked.h()) {
                // Twice at most: a program that insists gets the screen.
                if covers && t.tries < 2 && (t.keeps || t.keep != Keep::No) {
                    (t.keep, t.border, t.asked, t.tries, again) = (Keep::On(style), b, Rect::default(), t.tries + 1, true);
                    full.push((t.id, false));
                    continue;
                }
                (t.own_full, t.border) = (covers, b);
                t.asked = if covers { r } else { Rect::default() };
                full.push((t.id, covers));
                continue;
            }
            if b != t.border {
                (t.border, t.asked, again) = (b, Rect::default(), true);
                continue;
            }
            if r == t.asked {
                t.tries = 0;
                continue;
            }
            if t.tries < 2 {
                // Moving to a monitor with another scale makes an app resize itself afterwards. A console rounds its size to whole
                // letters, and goes back to where it was as it does: its place is asked for alone, then the size.
                let placed = (r.l, r.t) == (t.asked.l, t.asked.t);
                (t.tries, t.asked, again) = (t.tries + 1, if placed { Rect::default() } else { Rect::at(r.l, r.t, t.asked.w(), t.asked.h()) }, true);
            } else if self.world.is_floating(t.id) {
                // It has its own idea of its size, often after changing monitor. A floating window may.
                adopted.push((t.id, Rect::new(r.l + b.l, r.t + b.t, r.r - b.r, r.b - b.b)));
            } else if r.w() > t.asked.w() || r.h() > t.asked.h() {
                learned.push((t.id, r.w() - t.asked.w(), r.h() - t.asked.h(), r.w() - b.l - b.r, r.h() - b.t - b.b));
            }
        }
        for (id, on) in full {
            if !on {
                // A program that comes back from the whole screen may put its title bar back.
                self.undress(hwnd(id), &sys::exe_of(hwnd(id)));
            }
            self.dirty |= self.world.set_full(id, on);
            // A game that goes on in a window, and one that cannot be stretched: it floats, where it put itself.
            let h = hwnd(id);
            if !on && self.world.focus() == id && !self.world.is_floating(id) && unsafe { GetWindowLongW(h, GWL_STYLE) as u32 } & WS_THICKFRAME == 0 {
                let (r, b) = (wins::outer(h), wins::border(h));
                self.world.act(Act::ToggleFloating);
                self.world.floated(id, Rect::new(r.l + b.l, r.t + b.t, r.r - b.r, r.b - b.b));
            }
        }
        for id in zoomed {
            self.unzoom(id);
        }
        // A window that will not do as asked, even so, is left as it is: insisting would go on for ever.
        for (id, seen) in adopted {
            self.dirty |= self.world.floated(id, seen);
        }
        for (id, dw, dh, w, h) in learned {
            let exe = sys::exe_of(hwnd(id));
            if let Some(win) = self.world.win(id) {
                note!("window: {exe} refuses to be smaller than {w}x{h}\r\n");
                let min = (if dw > 0 { w } else { win.min.0 }, if dh > 0 { h } else { win.min.1 });
                self.dirty |= min != win.min;
                win.min = min;
            }
        }
        again |= self.rescale_parked();
        if micros() > self.report.0 {
            self.report = (micros() + self.report.1 * 2, self.report.1 * 2);
            report();
        }
        if again {
            self.place();
            unsafe { SetTimer(self.me, TIMER_CHECK, 300, None) };
        }
    }

    /// Hands the keyboard to the window `World` says has it.
    fn focus(&mut self) {
        let want = self.world.focus();
        unsafe {
            let h = if want == 0 { self.me } else { hwnd(want) };
            if self.find(want).is_some_and(|t| t.asleep) {
                ShowWindowAsync(h, SW_RESTORE);
            }
            if GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) != h {
                // Windows only listens to the program behind the latest input, so make one that does nothing.
                let mut i: INPUT = zeroed();
                i.r#type = INPUT_MOUSE;
                SendInput(1, &i, size_of::<INPUT>() as i32);
                // A window waiting for its dialog cannot take the keyboard; the dialog can.
                let to = if IsWindowEnabled(h) == 0 { GetLastActivePopup(h) } else { h };
                let ok = SetForegroundWindow(to);
                // The open Start menu never gives the keyboard up. It closes when Win is released (see `keys`): try again then.
                self.owed = ok == 0;
                if self.trace {
                    say!("{} give {} ok {ok} front now {}\r\n", micros() / 1000, to as Id, GetForegroundWindow() as Id);
                }
            }
        }
        self.light();
    }

    /// Colours the focused window's border. Windows draws it, so it costs nothing.
    fn light(&mut self) {
        let f = self.world.focus();
        if f == self.lit {
            return;
        }
        (self.dimmed, self.lit) = (self.lit, f);
        self.paint();
        // Windows Terminal, for one, sets its border again as it takes the keyboard, after us: within 15 ms, seen on film. Ours goes
        // back at once and not a quarter of a second later, which showed as a blink. The same colour again changes nothing.
        unsafe {
            RELIT = micros() + 250_000;
            SetTimer(self.me, TIMER_LIGHT, 10, None);
        }
    }

    fn paint(&self) {
        let paint = |id: Id, rgb: u32| {
            let c = (rgb & 0xFF) << 16 | rgb & 0xFF00 | rgb >> 16 & 0xFF;
            unsafe { DwmSetWindowAttribute(hwnd(id), DWMWA_BORDER_COLOR as u32, (&raw const c).cast(), 4) };
        };
        if self.dimmed != self.lit {
            paint(self.dimmed, self.cfg.unfocused);
        }
        paint(self.lit, self.cfg.focused);
    }

    // ---- loop ----

    fn message(&mut self, m: &MSG) {
        match m.message {
            ALONE if m.hwnd.is_null() => (self.quit, self.alone) = (true, true),
            // A key or a click closed it.
            keys::ANSWERED if m.hwnd.is_null() => {
                self.board(Board::None);
                self.quit |= m.wParam != 0;
            }
            keys::PRESSED if m.hwnd.is_null() => {
                if let Some(d) = keys::get(m.wParam) {
                    self.run(d);
                }
            }
            keys::TAKEN | keys::PULLED if m.hwnd.is_null() => {
                let p = (m.lParam as i16 as i32, (m.lParam >> 16) as i16 as i32);
                self.grasp(m.wParam as Id, p, m.message == keys::PULLED);
            }
            // `follow` reads where it is.
            keys::MOVED if m.hwnd.is_null() => keys::STIRRED.store(false, core::sync::atomic::Ordering::Release),
            keys::LET if m.hwnd.is_null() => self.let_go(false),
            // Written in several goes, often.
            CHANGED if m.hwnd == self.me => _ = unsafe { SetTimer(self.me, TIMER_LOAD, 250, None) },
            CORNER if m.hwnd == self.me => {
                if let Some(d) = self.cfg.corners.iter().find(|c| c.0 == m.wParam).map(|c| c.2.clone()) {
                    self.run(d);
                }
            }
            WM_TIMER if m.hwnd == self.me => {
                unsafe { KillTimer(self.me, m.wParam) };
                match m.wParam {
                    TIMER_SCREENS => self.screens(),
                    TIMER_F11 => self.f11(),
                    TIMER_LOAD => {
                        self.load();
                        umbreon_win::rt::trim();
                    }
                    TIMER_TRIM => umbreon_win::rt::trim(),
                    TIMER_LIGHT => {
                        self.paint();
                        if micros() < unsafe { RELIT } {
                            unsafe { SetTimer(self.me, TIMER_LIGHT, 10, None) };
                        }
                    }
                    _ => self.check(),
                }
            }
            WM_QUIT => self.quit = true,
            _ => unsafe {
                DispatchMessageW(m);
            },
        }
    }

    /// Handles everything waiting, without blocking.
    fn pump(&mut self) {
        unsafe {
            let mut m: MSG = zeroed();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                self.message(&m);
            }
            if !UNSETTLED {
                let some = !EVENTS.is_empty();
                for (e, id) in take(&mut EVENTS) {
                    self.event(e, id);
                }
                // Windows does not announce every change: a click on a window it announced too early, for instance.
                let front = GetForegroundWindow();
                if some && !front.is_null() && front != self.watched {
                    self.event(EVENT_SYSTEM_FOREGROUND, front as Id);
                    if !self.world.has(front as Id) && fills(front) {
                        self.consider(front, None);
                    }
                }
                // A game we were told to ignore: at least the bar gets out of its way.
                if some {
                    let r = wins::outer(front);
                    let under = (!front.is_null() && !self.world.has(front as Id) && whole(front)).then(|| self.world.output_at((r.l + r.r) / 2, (r.t + r.b) / 2)).flatten();
                    self.dirty |= under != self.under;
                    self.under = under;
                }
            }
            for s in take(&mut COMMANDS) {
                self.command(&s);
            }
        }
        self.follow();
        if take(&mut self.dirty) {
            self.sync();
            if self.cfg.bar {
                self.tell();
            }
            if self.over != 0 {
                self.describe();
            }
            match take(&mut self.grab) {
                true if self.over != 1 => self.focus(),
                true => self.light(),
                false => {}
            }
        }
    }

    /// Runs until every window is in its place. The only loop that wakes up every frame.
    fn glide(&mut self) {
        let hz = self.mons.hz[..self.mons.n].iter().copied().max().unwrap_or(60);
        let mut last = micros();
        let mut dt = 1.0 / hz as f64;
        let mut moved = false;
        unsafe { GLIDING = true };
        while !self.quit {
            let mut more = false;
            // One that crosses to another monitor starts to slide once it has its new size.
            let t0 = micros();
            let waits = RESCALE.with(|r| if r.show && t0 < r.until { r.id } else { 0 });
            more |= waits != 0;
            for t in self.t.iter_mut().filter(|t| !t.held && t.id != waits) {
                more |= t.x.step(dt) | t.y.step(dt);
            }
            moved |= self.place();
            // Windows tells of a window that resized itself for a new scale only when its program is done drawing: looked at here.
            let now = micros();
            for id in unsafe { SETTLING.iter().filter(|s| s.until > now).map(|s| s.id).collect::<Vec<_>>() } {
                self.settle(id);
            }
            // For its first quarter of a second, even if nothing else moves. Most programs resize within 100 ms.
            unsafe { SETTLING.retain(|s| s.until > now) };
            more |= unsafe { SETTLING.iter().any(|s| s.until - 350_000 > now) };
            more |= self.busy;
            if !more {
                break;
            }
            self.clock.frame(last, hz);
            let now = micros();
            (dt, last) = (((now - last) as f64 / 1e6).clamp(0.0005, 0.1), now);
            self.frames += 1;
            let took = (dt * 1e6) as i64;
            unsafe { PACE = (PACE.0 + 1, PACE.1 + (took * hz as i64 > 1_500_000) as u32, PACE.2.max(took)) };
            self.pump();
        }
        unsafe { GLIDING = false };
        if moved {
            unsafe { SetTimer(self.me, TIMER_CHECK, 300, None) };
        }
    }
}

/// Presses a key and lets it go.
unsafe fn tap(key: u16, scan: u16, flags: u32) {
    unsafe {
        let mut k: [INPUT; 2] = zeroed();
        for (n, k) in k.iter_mut().enumerate() {
            k.r#type = INPUT_KEYBOARD;
            k.Anonymous.ki = KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags | if n == 1 { KEYEVENTF_KEYUP } else { 0 }, ..zeroed() };
        }
        SendInput(2, k.as_ptr(), size_of::<INPUT>() as i32);
    }
}

fn pointer() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// The visible part of a window, where it is now.
fn seen(t: &Tracked) -> Rect {
    let (r, b) = (wins::outer(hwnd(t.id)), t.border);
    Rect::new(r.l + b.l, r.t + b.t, r.r - b.r, r.b - b.b)
}

/// Windows open at start with their monitor, from left to right.
fn adopt() -> Vec<(HWND, i32, HMONITOR)> {
    unsafe extern "system" fn each(h: HWND, p: LPARAM) -> i32 {
        unsafe {
            if manageable(h) {
                (*(p as *mut Vec<(HWND, i32, HMONITOR)>)).push((h, wins::outer(h).l, MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)));
            }
        }
        1
    }
    let mut v = Vec::new();
    unsafe { EnumWindows(Some(each), &raw mut v as LPARAM) };
    v.sort_by_key(|w: &(HWND, i32, HMONITOR)| w.1);
    v
}

fn device(m: HMONITOR) -> [u16; 32] {
    unsafe {
        let mut i: MONITORINFOEXW = zeroed();
        i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        GetMonitorInfoW(m, (&raw mut i).cast());
        i.szDevice
    }
}

pub fn main() -> u32 {
    // Read before the monitors move: their handles and the windows' places change with them.
    let found: Vec<_> = adopt().into_iter().map(|(h, _, m)| (h, device(m))).collect();
    let front = unsafe { GetForegroundWindow() };
    let me = unsafe {
        let inst = GetModuleHandleW(null());
        let c = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(desk_proc), hInstance: inst, lpszClassName: sys::CLASS, ..zeroed() };
        RegisterClassExW(&c);
        // Holds the keyboard when a workspace is empty. Off screen and one pixel, but it must be visible for that.
        CreateWindowExW(WS_EX_TOOLWINDOW, sys::CLASS, windows_sys::w!("Umbreon"), WS_POPUP | WS_VISIBLE, -32000, -32000, 1, 1, null_mut(), null_mut(), inst, null())
    };
    let mut w = Wm {
        world: World::default(),
        cfg: Config::default(),
        mons: screen::read(),
        desk: Vec::new(),
        clock: Clock::new(),
        t: Vec::new(),
        refused: Vec::new(),
        left: Vec::new(),
        me,
        lit: 0,
        dimmed: 0,
        near: null_mut(),
        watched: null_mut(),
        under: None,
        trace: false,
        dirty: false,
        grab: false,
        owed: false,
        quit: false,
        alone: false,
        f11: (0, 0),
        wrong: String::new(),
        board: Board::None,
        hello: umbreon_win::rt::arg("--again").is_none(),
        frames: 0,
        told: Vec::new(),
        keys: Vec::new(),
        over: 0,
        described: String::new(),
        hand: Hand::Free,
        drift: None,
        busy: false,
        direct: false,
        report: (micros() + 60_000_000, 60_000_000),
    };
    note!("start\r\n");
    w.load();
    if w.hello && w.cfg.num && unsafe { GetKeyState(VK_NUMLOCK as i32) } & 1 == 0 {
        unsafe { tap(VK_NUMLOCK, 0x45, KEYEVENTF_EXTENDEDKEY) };
    }
    w.screens();
    if w.world.outs.is_empty() {
        note!("no monitor\r\n");
        return 2;
    }
    for (i, o) in w.world.outs.iter().enumerate() {
        let (r, z) = (o.rect, (o.scale * 100.0) as i32);
        note!("monitor {}: {}x{} at {},{}, scale {z}, {} Hz\r\n", o.name, r.w(), r.h(), r.l, r.t, w.mons.hz[i]);
    }
    for (h, dev) in found {
        // Left so by one that crashed.
        wins::sheer(h, false);
        let on = (0..w.mons.n).find(|&i| w.mons.dev[i] == dev);
        w.consider(h, on);
    }
    if w.world.has(front as Id) {
        w.world.focused(front as Id);
    }
    (w.dirty, w.grab) = (true, true);
    unsafe {
        let f = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        for (a, b) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_CAPTUREEND, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH), (EVENT_OBJECT_DESTROY, EVENT_OBJECT_REORDER), (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)] {
            SetWinEventHook(a, b, null_mut(), Some(on_event), 0, 0, f);
        }
    }
    // We may be an administrator; the bar and `--do` are not, and must still be heard.
    unsafe { ChangeWindowMessageFilterEx(me, WM_COPYDATA, MSGFLT_ALLOW, null_mut()) };
    // First to be told that Windows closes, before the programs whose windows we moved.
    unsafe { SetProcessShutdownParameters(0x3FF, 0) };
    w.watch();
    keys::start();
    settings::watch(me, CHANGED);
    unsafe { SetTimer(me, TIMER_TRIM, 5000, None) };
    unsafe {
        let t = CreateThread(null(), 0, Some(guarded), GetCurrentThreadId() as usize as _, 0, null_mut());
        CloseHandle(t);
    }
    if w.hello {
        w.cfg.start.iter().for_each(|c| sys::spawn(c));
    }
    while !w.quit {
        w.pump();
        w.glide();
        if !w.quit && unsafe { (EVENTS.is_empty() || UNSETTLED) && COMMANDS.is_empty() } && !w.dirty {
            let mut m: MSG = unsafe { zeroed() };
            if unsafe { GetMessageW(&mut m, null_mut(), 0, 0) } > 0 {
                w.message(&m);
            } else {
                break;
            }
        }
    }
    w.let_go(true);
    for t in &w.t {
        if t.top {
            wins::set_top(hwnd(t.id), false);
        }
    }
    if w.alone {
        crate::guard::relieve();
    } else {
        note!("asked to leave\r\n");
    }
    report();
    0
}

/// Waits for the guard to end. Usually it outlives us.
unsafe extern "system" fn guarded(main: *mut core::ffi::c_void) -> u32 {
    unsafe {
        let m = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, crate::guard::ALIVE);
        if !m.is_null() && matches!(WaitForSingleObject(m, INFINITE), WAIT_OBJECT_0 | WAIT_ABANDONED) {
            PostThreadMessageW(main as usize as u32, ALONE, 0, 0);
        }
    }
    0
}
