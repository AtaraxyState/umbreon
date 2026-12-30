//! What opens on the screen and takes the keyboard: the launcher, and Noctalia's other panels. One at a time.
//!
//! `umbreon-ui` draws them and decides what a key or a click means. Here is the window, the animation, the pictures, and what
//! Windows has to do for each choice. Nothing is kept in memory once closed but the list of programs.
use crate::{agent, annotate, apps, bar, boards, center, clip, dns, files, inbox, keep, later, lights, media, options, osd, over, pic, pick, shot, sys, taskbar, toasts, vpn, wall, wifi, zoom};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use umbreon_ui::bar::low;
use umbreon_ui::canvas::*;
use umbreon_ui::clip::{Ask, Clip};
use umbreon_ui::control::{Control, Play};
use umbreon_ui::edit::{Key, Mods};
use umbreon_ui::font::{Emoji, Font, Fonts};
use umbreon_ui::icons;
use umbreon_ui::launcher::{self, Launcher};
use umbreon_ui::prefs::{self, S};
use umbreon_ui::session::SessionPanel;
use umbreon_ui::style::*;
use umbreon_ui::ui::*;
use umbreon_ui::wall::Wall;
use umbreon_ui::theme;
use umbreon_win::clock::{Clock, micros};
use umbreon_win::{screen, wins};
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::SetSuspendState;
use windows_sys::Win32::System::Shutdown::*;
use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const CLASS: *const u16 = w!("UmbreonPanel");
/// Which side of the screen a panel is on, as `osd::side`.
fn spot(which: Which) -> (i32, i32) {
    let s = match which {
        Which::Launcher => S::LauncherSpot,
        Which::Clip => S::ClipSpot,
        Which::Control => S::ControlSpot,
        Which::Wall => S::WallSpot,
        Which::Session => S::SessionSpot,
    };
    match prefs::name(s) {
        "auto" => (0, if low() { 1 } else { -1 }),
        name => osd::side(name),
    }
}

/// Room around a panel for its shadow.
const AROUND: f32 = 20.0;
/// Another window may have taken the keyboard.
const LOST: u32 = WM_APP + 1;
const T_CARET: usize = 1;
const T_TIP: usize = 2;
const T_KEYBOARD: usize = 3;
const T_SECOND: usize = 4;

#[derive(Clone, Copy, PartialEq)]
enum Which {
    Launcher,
    Session,
    Control,
    Wall,
    Clip,
}

#[derive(Clone, Copy, PartialEq)]
enum Run {
    Opening,
    Still,
    Closing,
}

/// Pixels Windows can put on the screen.
pub struct Sheet {
    dc: HDC,
    bmp: HBITMAP,
    px: *mut u32,
    pub w: i32,
    pub h: i32,
}

impl Sheet {
    pub fn new(w: i32, h: i32) -> Option<Sheet> {
        unsafe {
            let mut i: BITMAPINFO = zeroed();
            i.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..zeroed() };
            let mut px = null_mut();
            let dc = CreateCompatibleDC(null_mut());
            let bmp = CreateDIBSection(dc, &i, DIB_RGB_COLORS, &mut px, null_mut(), 0);
            if bmp.is_null() {
                DeleteDC(dc);
                return None;
            }
            SelectObject(dc, bmp);
            Some(Sheet { dc, bmp, px: px.cast(), w, h })
        }
    }

    pub fn all(&mut self) -> &mut [u32] {
        unsafe { core::slice::from_raw_parts_mut(self.px, (self.w * self.h) as usize) }
    }

    /// The pointer, if it is there: Windows leaves it out of `grab`.
    pub fn pointer(&mut self, at: &Rect) {
        unsafe {
            let mut c = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..zeroed() };
            let mut i: ICONINFO = zeroed();
            if GetCursorInfo(&mut c) == 0 || c.flags & CURSOR_SHOWING == 0 || GetIconInfo(c.hCursor, &mut i) == 0 {
                return;
            }
            DeleteObject(i.hbmMask);
            DeleteObject(i.hbmColor);
            DrawIconEx(self.dc, c.ptScreenPos.x - i.xHotspot as i32 - at.l, c.ptScreenPos.y - i.yHotspot as i32 - at.t, c.hCursor, 0, 0, 0, null_mut(), DI_NORMAL);
            GdiFlush();
        }
    }

    /// What the screen shows there.
    pub fn grab(&mut self, at: &Rect) {
        unsafe {
            let d = GetDC(null_mut());
            BitBlt(self.dc, 0, 0, self.w, self.h, d, at.l, at.t, SRCCOPY);
            ReleaseDC(null_mut(), d);
            GdiFlush();
        }
    }

    /// What a window shows, drawn by itself: even what others hide.
    pub fn print(&self, h: HWND) -> bool {
        /// With what the graphics card draws.
        const FULL: u32 = 2;
        let done = unsafe { PrintWindow(h, self.dc, FULL) } != 0;
        unsafe { GdiFlush() };
        done
    }

    /// Into an ordinary window.
    pub fn blit(&self, d: HDC) {
        unsafe {
            GdiFlush();
            BitBlt(d, 0, 0, self.w, self.h, self.dc, 0, 0, SRCCOPY);
        }
    }

    /// Only this part, at the same place.
    pub fn blit_part(&self, d: HDC, l: i32, t: i32, w: i32, h: i32) {
        unsafe {
            GdiFlush();
            BitBlt(d, l, t, w, h, self.dc, l, t, SRCCOPY);
        }
    }

    pub fn show(&self, h: HWND, at: &Rect) {
        self.fade(h, at, 255);
    }

    /// Only this part changed since the last `show`.
    pub fn touch(&self, h: HWND, at: &Rect, part: &Rect) {
        unsafe {
            GdiFlush();
            let (at, size, from) = (POINT { x: at.l, y: at.t }, SIZE { cx: self.w, cy: self.h }, POINT { x: 0, y: 0 });
            let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let part = RECT { left: part.l, top: part.t, right: part.r, bottom: part.b };
            let i = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: null_mut(),
                pptDst: &at,
                psize: &size,
                hdcSrc: self.dc,
                pptSrc: &from,
                crKey: 0,
                pblend: &b,
                dwFlags: ULW_ALPHA,
                prcDirty: &part,
            };
            UpdateLayeredWindowIndirect(h, &i);
        }
    }

    pub fn fade(&self, h: HWND, at: &Rect, alpha: u8) {
        self.put(h, at, 0, alpha);
    }

    /// Without the first `cut` rows, on its way out of the top of `at`. `low`: without the last ones, out of its bottom.
    pub fn part(&self, h: HWND, at: &Rect, cut: i32, low: bool) {
        let cut = cut.clamp(0, self.h - 1);
        if low { self.rows(h, &Rect::at(at.l, at.t + cut, at.w(), at.h() - cut), 0, self.h - cut, 255) } else { self.put(h, at, cut, 255) }
    }

    fn put(&self, h: HWND, at: &Rect, cut: i32, alpha: u8) {
        self.rows(h, at, cut, self.h - cut, alpha);
    }

    /// `n` rows from this one.
    fn rows(&self, h: HWND, at: &Rect, first: i32, n: i32, alpha: u8) {
        unsafe {
            GdiFlush();
            let (at, size, from) = (POINT { x: at.l, y: at.t }, SIZE { cx: self.w, cy: n }, POINT { x: 0, y: first });
            let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(h, null_mut(), &at, &size, self.dc, &from, 0, &b, ULW_ALPHA);
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bmp);
        }
    }
}

/// How open something is at `t` of its movement: opens quickly then slows down, closes the other way round.
pub fn open_shut(from: f32, opening: bool, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if opening { from + (1.0 - from) * (1.0 - (1.0 - t) * (1.0 - t) * (1.0 - t)) } else { from * (1.0 - t * t) }
}

/// Pictures of what is on screen.
#[derive(Default)]
struct Art {
    icons: Option<apps::Icons>,
    emoji: Option<Emoji>,
    seen: BTreeMap<(Pic, i32), Option<Picture>>,
    /// The scale of the panel that asks.
    k: f32,
}

impl Pictures for Art {
    fn get(&mut self, p: Pic, size: i32) -> Option<&Picture> {
        // Asked for once all is drawn.
        if !matches!(p, Pic::Tile(_) | Pic::Clip(_) | Pic::Clipped(_)) && !self.seen.contains_key(&(p, size)) {
            // A long list scrolled from end to end must not stay in memory.
            if self.seen.len() > 200 {
                self.seen.clear();
            }
            let made = match p {
                Pic::App(n) => self.icons.as_ref().and_then(|i| i.get(n)),
                Pic::Emoji(c) => {
                    if self.emoji.is_none() {
                        self.emoji = sys::map(&windows_font("seguiemj.ttf")).and_then(Emoji::new);
                    }
                    self.emoji.as_ref().and_then(|e| e.draw(c, size))
                }
                Pic::Window(h) => window_icon(h as HWND),
                Pic::Cover => {
                    let c = &media::now().cover;
                    if c.is_empty() { None } else { pic::cover(pic::From::Bytes(c), size, size) }
                }
                Pic::Note(_) | Pic::Art(_) => inbox::picture(p),
                Pic::Sound(pid) => file_icon(&sys::path_of(pid), size),
                Pic::Wallpaper | Pic::Avatar => {
                    center::picture(p, size, self.k);
                    None
                }
                Pic::File(n) => {
                    wall::file(n, size);
                    None
                }
                _ => None,
            };
            self.seen.insert((p, size), made);
        }
        self.seen.get(&(p, size))?.as_ref()
    }
}

struct Open {
    h: HWND,
    which: Which,
    /// It slides out of the bar, and is this far behind it for now.
    hangs: bool,
    travel: i32,
    sheet: Sheet,
    r: Rect,
    k: f32,
    run: Run,
    /// When this opening or closing began and how open it was then.
    since: f32,
    from: f32,
    shown: f32,
    /// To be drawn again, and why: something changed, or something moves by itself.
    dirty: bool,
    busy: bool,
    /// The panel with and without what is inside, while it opens or closes.
    full: Vec<u32>,
    bare: Vec<u32>,
    hot: Option<Id>,
    /// What the pointer was on before, and when it left.
    was: Option<Id>,
    turned: f32,
    held: Option<Id>,
    hits: Vec<(R, Id)>,
    tip: Option<Id>,
    inside: bool,
}

/// Every panel there is.
struct Bodies {
    launcher: Launcher,
    session: SessionPanel,
    control: Control,
    wall: Wall,
    clip: Clip,
}

impl Bodies {
    fn get(&mut self, w: Which) -> &mut dyn Panel {
        match w {
            Which::Launcher => &mut self.launcher,
            Which::Session => &mut self.session,
            Which::Control => &mut self.control,
            Which::Wall => &mut self.wall,
            Which::Clip => &mut self.clip,
        }
    }
}

struct Shell {
    all: Bodies,
    fonts: Fonts,
    look: Palette,
    /// From which colours to which, and since when.
    fade: Option<(Palette, Palette, i64)>,
    art: Art,
    open: Option<Open>,
    /// And the pace of the fastest monitor. Forgotten when they change.
    clock: Option<(Clock, u32)>,
    /// The moment times are counted from.
    base: i64,
    /// When the programs were last looked for.
    looked: i64,
    /// Whether the DNS and the private networks were asked about since it opened.
    asked: (bool, bool),
    /// The same for the files, whose lists are then in memory.
    files: bool,
}

static mut SHELL: Option<Shell> = None;
static mut HIGH: u16 = 0;

/// Everything runs on the bar's one thread, and no message that comes here is sent from inside another one.
fn shell() -> &'static mut Shell {
    unsafe { (*(&raw mut SHELL)).as_mut().unwrap() }
}

pub fn fonts() -> &'static mut Fonts {
    &mut shell().fonts
}

// ---- for the control centre ----

pub fn control() -> &'static mut Control {
    &mut shell().all.control
}

pub fn launcher() -> &'static mut Launcher {
    &mut shell().all.launcher
}

pub fn wall() -> &'static mut Wall {
    &mut shell().all.wall
}

pub fn clip() -> &'static mut Clip {
    &mut shell().all.clip
}

/// Something the launcher was waiting for.
pub fn found(put: impl FnOnce(&mut Launcher)) {
    let s = shell();
    // Closed since: what comes too late must not be there the next time.
    if s.open.as_ref().is_some_and(|o| o.which == Which::Launcher) {
        put(&mut s.all.launcher);
        s.all.launcher.refresh();
        s.open.as_mut().unwrap().dirty = true;
    }
}

/// Is the launcher at the files of the disks?
pub fn seeking() -> bool {
    let s = shell();
    s.files && s.open.as_ref().is_some_and(|o| o.which == Which::Launcher)
}

/// The pictures the launcher can put on the desktop.
pub fn files(v: Vec<String>) {
    let s = shell();
    if s.open.as_ref().is_some_and(|o| o.which == Which::Launcher) {
        s.all.launcher.files = v;
        s.all.launcher.refresh();
        redraw();
    }
}

/// Is it on the screen?
pub fn choosing() -> bool {
    shell().open.as_ref().is_some_and(|o| o.which == Which::Wall)
}

/// Everything takes these colours, little by little.
pub fn dress(p: &Palette) {
    let s = shell();
    if s.fade.as_ref().map_or(&s.look, |f| &f.1) != p {
        s.fade = Some((s.look, *p, micros()));
    }
}

/// The colours everything has, or is about to have.
pub fn colours() -> Palette {
    let s = shell();
    s.fade.as_ref().map_or(s.look, |f| f.1)
}

/// Now, as the panel counts it.
pub fn time() -> f32 {
    shell().now()
}

pub fn redraw() {
    if let Some(o) = &mut shell().open {
        o.dirty = true;
    }
}

/// A picture that took time is there.
pub fn made(p: Pic, size: i32, picture: Option<Picture>) {
    let s = shell();
    if s.open.is_some() {
        // Large ones are only kept as long as one looks at them.
        if matches!(p, Pic::Clipped(_)) {
            s.art.seen.retain(|k, _| !matches!(k.0, Pic::Clipped(_)));
        }
        s.art.seen.insert((p, size), picture);
        if matches!(p, Pic::Tile(_)) && s.art.seen.len() > 72 {
            let near = &s.all.wall.near;
            s.art.seen.retain(|k, _| !matches!(k.0, Pic::Tile(n) if !near.contains(&n)));
        }
        redraw();
    }
}

/// This picture is another one now.
pub fn forget(p: Pic) {
    shell().art.seen.retain(|k, _| k.0 != p);
}

/// The place in the Start menu of the program Windows knows as `id`, and its name.
pub fn app(id: &str) -> Option<(u32, String)> {
    shell().all.launcher.apps.iter().position(|a| a.id.eq_ignore_ascii_case(id)).map(|n| (n as u32, shell().all.launcher.apps[n].name.clone()))
}

pub fn app_icon(n: u32) -> Option<Picture> {
    shell().art.icons.as_ref().and_then(|i| i.get(n))
}

/// The largest scale of a notification among monitors.
pub fn largest() -> f32 {
    let m = screen::read();
    keep::scale(m.dpi[..m.n].iter().copied().max().unwrap_or(96)) * prefs::num(S::NoteScale)
}

/// For the bar, which has its own pictures otherwise.
pub fn art(p: Pic, size: i32) -> Option<&'static Picture> {
    shell().art.get(p, size)
}

fn windows_font(name: &str) -> Vec<u16> {
    let mut b = [0u16; 300];
    let n = unsafe { GetWindowsDirectoryW(b.as_mut_ptr(), 300) } as usize;
    b[..n].iter().copied().chain(sys::wide(&format!("\\Fonts\\{name}"))).collect()
}

pub fn start() {
    unsafe {
        let c = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: CLASS,
            ..zeroed()
        };
        RegisterClassW(&c);
        SHELL = Some(Shell {
            all: Bodies { launcher: Launcher::new(), session: SessionPanel::default(), control: Control::default(), wall: Wall::default(), clip: Clip::default() },
            fonts: Fonts::new(),
            look: TOKYO_NIGHT_MOON.derive(),
            fade: None,
            art: Art::default(),
            open: None,
            clock: None,
            base: micros(),
            looked: 0,
            asked: (false, false),
            files: false,
        });
    }
    let s = shell();
    if let Some(t) = sys::read(&sys::local("launcher.txt")) {
        s.all.launcher.restore(&t);
    }
    if let Some(p) = wall::start(&mut s.all.wall) {
        s.look = p;
    }
    s.load();
}

/// The list of programs was made again.
pub fn fresh() {
    let s = shell();
    (s.art.icons, s.all.launcher.apps) = (None, Vec::new());
    apps::adopt();
    s.load();
}

/// Monitors came, went or changed.
pub fn screens() {
    let s = shell();
    s.clock = None;
    s.gone();
    over::screens();
    shot::screens();
    annotate::screens();
    pick::screens();
    zoom::screens();
    toasts::screens();
    boards::screens(&mut s.fonts);
}

/// Looks for programs added or removed since.
pub fn look() {
    let m = screen::read();
    let dpi = m.dpi[..m.n].iter().copied().max().unwrap_or(96);
    shell().looked = micros();
    apps::look((40 * dpi as i32 + 48) / 96);
}

/// A panel moves or has to be drawn again.
pub fn busy() -> bool {
    shell().open.as_ref().is_some_and(|o| o.run != Run::Still || o.dirty || o.busy)
}

/// Something on the screen moves or has to be drawn.
pub fn moving() -> bool {
    shell().fade.is_some() || bar::busy() || busy() || osd::busy() || toasts::busy() || over::busy() || shot::busy() || annotate::busy() || options::busy() || pick::busy() || zoom::busy() || center::moves()
}

/// One picture of everything that moves, then waits for the screen if there is more to come.
pub fn frame() {
    let s = shell();
    let start = micros();
    if let Some((a, b, since)) = &s.fade {
        let t = 1.0 - way((start - since) as f32 / 1000.0, SLOW);
        s.look = theme::between(a, b, 1.0 - t * t * t);
        if t <= 0.0 {
            (s.look, s.fade) = (*b, None);
        }
        bar::touch();
        toasts::touch();
        options::touch();
        redraw();
    }
    if bar::busy() {
        bar::frame(&mut s.fonts, &s.look);
    }
    if center::moves() && center::frame() {
        redraw();
    }
    if busy() {
        s.frame();
    }
    if osd::busy() {
        osd::frame(&mut s.fonts, &s.look);
    }
    if toasts::busy() {
        toasts::frame(&mut s.fonts, &s.look);
    }
    if over::busy() {
        over::frame(&mut s.fonts);
    }
    if shot::busy() {
        shot::frame(&mut s.fonts, &s.look);
    }
    if annotate::busy() {
        annotate::frame(&mut s.fonts, &s.look);
    }
    if options::busy() {
        options::frame(&mut s.fonts, &s.look);
    }
    if pick::busy() {
        pick::frame(&mut s.fonts, &s.look);
    }
    if zoom::busy() {
        zoom::frame();
    }
    if moving() {
        let (clock, hz) = s.clock.get_or_insert_with(|| {
            let m = screen::read();
            (Clock::new(), m.hz[..m.n].iter().copied().max().unwrap_or(60))
        });
        clock.frame(start, *hz);
    }
}

pub fn settings() {
    options::open("", usize::MAX);
}

/// The settings window, now and not with the next picture.
pub fn draw_options() {
    let s = shell();
    options::frame(&mut s.fonts, &s.look);
}

/// "MONITOR panel-toggle launcher /emo"
pub fn command(line: &str) {
    let mut p = line.split_whitespace();
    let (out, what, which) = (p.next().and_then(|n| n.parse().ok()).unwrap_or(0), p.next().unwrap_or(""), p.next().unwrap_or(""));
    // "5", "5%" or "0.05".
    let step = which.trim_end_matches('%').parse::<f32>().map_or(0.05, |v| if v > 1.0 || which.ends_with('%') { v / 100.0 } else { v });
    match what {
        "volume-up" => return bar::volume(Some(step)),
        "volume-down" => return bar::volume(Some(-step)),
        "volume-mute" => return bar::volume(None),
        "brightness-up" => return lights::step(out, step),
        "brightness-down" => return lights::step(out, -step),
        "zoom-in" | "zoom-out" | "zoom-reset" => return zoom::command(what),
        w if w.starts_with("wallpaper-") || w.starts_with("theme-") || w.starts_with("color-scheme-") => {
            return wall::command(what, line.split_once(what).map_or("", |l| l.1).trim());
        }
        "media" => {
            return media::play(match which {
                "next" => Play::Next,
                "previous" => Play::Previous,
                _ => Play::Toggle,
            });
        }
        // From the window manager, which knows when it closes.
        "board" => return if which == "0" { boards::hide() } else { boards::show(which == "2", out, &mut shell().fonts) },
        "annotate" => return annotate::file(line.split_once("annotate ").map_or("", |l| l.1)),
        "settings-open" | "settings-close" | "settings-toggle" => return options::command(what, which, out),
        "settings-folder" => return options::chosen(line.split_once("settings-folder ").map_or("", |l| l.1)),
        "banner" => return boards::banner(line.split_once("banner ").map_or("", |l| l.1), out, &mut shell().fonts),
        "screenshot-region" => return shot::region(shot::For::Me),
        "color-pick" => return pick::open(),
        "agent-screen" => return shot::region(shot::For::Agent),
        "vpn-switch" => return vpn::switch(out),
        "screenshot-fullscreen" => return shot::whole(if which == "all" { None } else { Some(out) }),
        _ => {}
    }
    let s = shell();
    let which = match which {
        "launcher" => Which::Launcher,
        "session" => Which::Session,
        "control-center" => Which::Control,
        "wallpaper" => Which::Wall,
        "clipboard" if prefs::on(S::ClipOn) => Which::Clip,
        _ => return,
    };
    match (what, s.open.as_ref().is_some_and(|o| o.which == which && o.run != Run::Closing)) {
        ("panel-toggle", true) => s.close(true),
        ("panel-toggle" | "panel-open", false) => s.show(which, out, p.next().unwrap_or("")),
        _ => {}
    }
}

impl Shell {
    fn load(&mut self) {
        if let Some((apps, icons)) = apps::load() {
            (self.all.launcher.apps, self.art.icons) = (apps, Some(icons));
        }
        self.art.seen.clear();
        if let Some(o) = &mut self.open {
            self.all.launcher.refresh();
            o.dirty = true;
        }
    }

    fn now(&self) -> f32 {
        (micros() - self.base) as f32 / 1000.0
    }

    fn show(&mut self, which: Which, out: usize, context: &str) {
        if self.open.is_some() {
            self.gone();
        }
        // Counted from here: a small number keeps its decimals.
        self.base = micros();
        if self.fonts.more.is_empty() {
            let names = ["segoeui.ttf", "seguisym.ttf", "YuGothR.ttc", "msyh.ttc", "malgun.ttf", "LeelawUI.ttf", "Nirmala.ttf"];
            self.fonts.more = names.iter().filter_map(|n| sys::map(&windows_font(n))).map(Font::new).collect();
        }
        if which == Which::Launcher {
            wall::rates();
            self.all.launcher.windows = windows();
            if micros() - self.looked > 600_000_000 {
                look();
            }
        }
        if which == Which::Control {
            center::open(&mut self.all.control);
        }
        if which == Which::Wall {
            wall::open();
        }
        self.all.get(which).open(context, 0.0);
        let m = screen::read();
        let i = if out < m.n { out } else { m.primary };
        let k = keep::scale(m.dpi[i]);
        let (w, h) = self.all.get(which).size();
        let px = |v: f32| (v * k + 0.5) as i32;
        let (mon, edge) = (m.rect[i], px(AROUND));
        let hangs = self.all.get(which).hangs();
        let real = m.dpi[i] as f64 / 96.0;
        let bar = taskbar::off(real) + taskbar::thickness(real);
        let (w, h) = (px(w).min(mon.w() - 2 * edge), px(h).min(mon.h() - 2 * edge - if hangs { bar } else { 0 }));
        let (x, y) = spot(which);
        let gap = (prefs::num(S::FloatGap) as f64 * real + 0.5) as i32;
        // From the ends of the bar, its corners left out.
        let side = if hangs { ((umbreon_ui::bar::ends() + 2.0 * prefs::num(S::BarRadius)) as f64 * real) as i32 + gap } else { gap };
        let middle = mon.l + (mon.w() - w) / 2;
        let left = match x {
            -1 => (mon.l + side).min(middle),
            1 => (mon.r - side - w).max(middle),
            _ => middle,
        };
        let r = if hangs {
            let top = if low() { mon.b - bar + 1 - h - edge } else { mon.t + bar - 1 };
            Rect::at(left - edge, top, w + 2 * edge, h + edge)
        } else {
            let free = taskbar::room(&mon, real);
            let top = match y {
                -1 => free.t + gap,
                1 => free.b - gap - h,
                _ => mon.t + (mon.h() - h) / 2,
            };
            Rect::at(left - edge, top - edge, w + 2 * edge, h + 2 * edge)
        };
        let Some(sheet) = Sheet::new(r.w(), r.h()) else { return };
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let hw = unsafe { CreateWindowExW(ex, CLASS, w!("Umbreon"), WS_POPUP, r.l, r.t, r.w(), r.h(), null_mut(), null_mut(), GetModuleHandleW(null()), null()) };
        self.open = Some(Open {
            h: hw,
            which,
            hangs,
            travel: 0,
            sheet,
            r,
            k,
            run: Run::Opening,
            since: 0.0,
            from: 0.0,
            shown: 0.0,
            dirty: true,
            busy: false,
            full: Vec::new(),
            bare: Vec::new(),
            hot: None,
            was: None,
            turned: -1e3,
            held: None,
            hits: Vec::new(),
            tip: None,
            inside: false,
        });
        self.art.k = k;
        bar::lift(hangs.then_some(i));
        if which == Which::Control {
            center::tab(self.all.control.tab);
            unsafe { SetTimer(hw, T_SECOND, 1000, None) };
        }
        self.frame();
        unsafe {
            ShowWindow(hw, SW_SHOW);
            keyboard(hw);
            SetTimer(hw, T_CARET, 530, None);
            SetTimer(hw, T_KEYBOARD, 60, None);
        }
    }

    /// `give`: the keyboard goes back to the window that had it.
    fn close(&mut self, give: bool) {
        let now = self.now();
        let Some(o) = &mut self.open else { return };
        if o.run == Run::Closing {
            return;
        }
        let redraw = o.full.is_empty() && !o.hangs;
        (o.run, o.since, o.from, o.dirty) = (Run::Closing, now, o.shown, redraw);
        if give {
            unsafe { AllowSetForegroundWindow(ASFW_ANY) };
            sys::send("bar-done");
        }
        if core::mem::take(&mut self.all.launcher.changed) {
            sys::write(&sys::local("launcher.txt"), &self.all.launcher.save());
            keep::follow();
        }
    }

    fn gone(&mut self) {
        if let Some(o) = self.open.take() {
            unsafe { DestroyWindow(o.h) };
            if o.hangs {
                bar::lift(None);
            }
            if o.which == Which::Control {
                center::closed();
            }
            if o.which == Which::Wall {
                wall::closed(&mut self.all.wall);
            }
            if o.which == Which::Clip {
                self.all.clip.closed();
            }
        }
        (self.all.launcher.windows, self.all.launcher.files) = Default::default();
        (self.all.launcher.dns, self.all.launcher.vpns, self.asked) = Default::default();
        self.all.launcher.forget_files();
        if core::mem::take(&mut self.files) {
            files::closed();
        }
        wall::forget();
        self.art.seen.clear();
        self.fonts.forget();
        umbreon_win::rt::trim();
    }

    /// Draws into `px`. `inside`: how visible the contents are.
    fn paint(&mut self, px: &mut [u32], inside: f32) {
        let now = self.now();
        let Some(o) = &mut self.open else { return };
        px.fill(0);
        o.hits.clear();
        let edge = (AROUND * o.k + 0.5) as i32 as f32;
        let (w, h) = (o.sheet.w, o.sheet.h);
        let turn = way(now - o.turned, FAST);
        let mut u = Ui { c: Canvas::new(px, w, h), f: &mut self.fonts, p: &self.look, k: o.k, hot: o.hot, was: o.was, turn, held: o.held, hits: &mut o.hits, now, busy: turn < 1.0, inside };
        // Nothing around it where it leaves the bar.
        let top = if o.hangs && !low() { 0.0 } else { edge };
        let end = if o.hangs && low() { 0.0 } else { edge };
        let b = r(edge, top, w as f32 - 2.0 * edge, h as f32 - top - end);
        if o.which == Which::Clip {
            clip::tick(&mut self.all.clip);
        }
        let body = self.all.get(o.which);
        body.draw(&mut u, b, &mut self.art);
        if let Some(id) = o.tip
            && let Some(t) = body.tip(id)
            && let Some(q) = u.hits.iter().find(|h| h.1 == id).map(|h| h.0)
        {
            u.tip(&q, t, &r(0.0, 0.0, w as f32, h as f32));
        }
        o.busy = u.busy;
        if o.which == Which::Wall {
            wall::want(&self.all.wall);
        }
        if o.which == Which::Clip {
            clip::want(&self.all.clip);
        }
        if o.which == Which::Launcher {
            let l = &mut self.all.launcher;
            if l.wants_files() {
                wall::files();
            }
            // Asked once per opening.
            if l.wants_dns() && !core::mem::replace(&mut self.asked.0, true) {
                later::run(dns::state, |on| found(|l| l.dns = Some(on)));
            }
            if l.wants_vpns() && !core::mem::replace(&mut self.asked.1, true) {
                later::run(wifi::vpns, |v| found(|l| l.vpns = Some(v)));
            }
            if l.in_files() && !core::mem::replace(&mut self.files, true) {
                files::begin();
            }
            if let Some(q) = l.seeks() {
                files::search(q);
            }
        }
    }

    fn frame(&mut self) {
        let now = self.now();
        let Some(o) = &mut self.open else { return };
        if o.run == Run::Still {
            o.dirty = false;
            let px = unsafe { core::slice::from_raw_parts_mut(o.sheet.px, (o.sheet.w * o.sheet.h) as usize) };
            self.paint(px, 1.0);
            let Some(o) = &self.open else { return };
            return o.sheet.show(o.h, &o.r);
        }
        if o.hangs {
            return self.slide(now);
        }
        if o.dirty || o.full.is_empty() {
            let n = (o.sheet.w * o.sheet.h) as usize;
            let (mut full, mut bare) = (core::mem::take(&mut o.full), core::mem::take(&mut o.bare));
            o.dirty = false;
            if bare.is_empty() {
                bare.resize(n, 0);
                self.paint(&mut bare, 0.0);
            }
            full.resize(n, 0);
            self.paint(&mut full, 1.0);
            let Some(o) = &mut self.open else { return };
            (o.full, o.bare) = (full, bare);
        }
        let Some(o) = &mut self.open else { return };
        let t = way(now - o.since, NORMAL);
        o.shown = open_shut(o.from, o.run == Run::Opening, t);
        if t >= 1.0 {
            if o.run == Run::Closing {
                return self.gone();
            }
            (o.run, o.dirty, o.full, o.bare) = (Run::Still, true, Vec::new(), Vec::new());
            return self.frame();
        }
        let (w, h) = (o.sheet.w as usize, o.sheet.h as usize);
        let cut = (h as f32 * o.shown + 0.5) as usize * w;
        let k = (((o.shown - 0.15) / 0.85).clamp(0.0, 1.0) * 256.0) as u32;
        let px = o.sheet.all();
        for (p, (a, b)) in px[..cut].iter_mut().zip(o.bare.iter().zip(&o.full)) {
            *p = if a == b {
                *a
            } else {
                let mix = |a: u32, b: u32| (a * (256 - k) + b * k) >> 8 & 0x00FF_00FF;
                mix(a & 0x00FF_00FF, b & 0x00FF_00FF) | mix(a >> 8 & 0x00FF_00FF, b >> 8 & 0x00FF_00FF) << 8
            };
        }
        px[cut..].fill(0);
        o.sheet.show(o.h, &o.r);
    }

    /// The whole panel is drawn, but only the part that came out of the bar is shown: nothing is copied.
    fn slide(&mut self, now: f32) {
        let Some(o) = &mut self.open else { return };
        if o.dirty || o.busy {
            o.dirty = false;
            let px = unsafe { core::slice::from_raw_parts_mut(o.sheet.px, (o.sheet.w * o.sheet.h) as usize) };
            self.paint(px, 1.0);
        }
        let Some(o) = &mut self.open else { return };
        let t = way(now - o.since, NORMAL);
        o.shown = match o.run {
            Run::Opening => open_shut(o.from, true, t),
            _ => o.from * (1.0 - if t < 0.5 { 2.0 * t * t } else { 1.0 - 2.0 * (1.0 - t) * (1.0 - t) }),
        };
        let edge = (AROUND * o.k + 0.5) as i32;
        o.travel = ((o.r.h() - edge) as f32 * (1.0 - o.shown) + 0.5) as i32;
        o.sheet.part(o.h, &o.r, o.travel, low());
        if t >= 1.0 {
            if o.run == Run::Closing {
                return self.gone();
            }
            (o.run, o.travel) = (Run::Still, 0);
        }
    }

    // ---- what the user does ----

    fn act(&mut self, g: Go) {
        match g {
            Go::Stay => {}
            Go::Draw => {
                if let Some(o) = &mut self.open {
                    o.dirty = true;
                }
            }
            Go::Act(a) => {
                center::act(a);
                self.act(Go::Draw);
            }
            Go::Wall(a) => {
                wall::ask(a);
                self.act(Go::Draw);
            }
            Go::Clip(a) => {
                let (close, pastes) = match a {
                    Ask::Put(_, pastes) => (true, pastes && prefs::pick(S::ClipPaste) != 0),
                    Ask::Keep(_, close) => (close, false),
                };
                clip::ask(a);
                self.act(if close { Go::Close } else { Go::Draw });
                // What is pasted goes to whoever has the keyboard: nothing of this is in its way any more.
                if pastes {
                    self.gone();
                }
            }
            Go::Close => self.close(true),
            Go::Copy(s) => {
                _ = clip::copy(&s);
                self.act(Go::Draw);
            }
            Go::Paste => {
                let (now, w) = (self.now(), self.open.as_ref().map(|o| o.which));
                if let (Some(t), Some(w)) = (clip::text(), w) {
                    self.all.get(w).paste(&t, now);
                    self.act(Go::Draw);
                }
            }
            // Only the settings window says that.
            Go::Settings(_) | Go::Files(_) => {}
            Go::Do(What::Copy(s)) => {
                let how = if clip::copy(&s) { prefs::pick(S::LaunchPaste) } else { 0 };
                self.close(true);
                if how != 0 {
                    self.gone();
                    clip::hand_over(how);
                }
            }
            Go::Do(w) => {
                self.close(!matches!(w, What::Window(_)));
                run(w);
            }
        }
    }

    fn key(&mut self, k: Key, m: Mods) {
        let now = self.now();
        if let Some(o) = &self.open.as_ref().filter(|o| o.run != Run::Closing) {
            let w = o.which;
            let g = self.all.get(w).key(k, m, now);
            self.act(g);
        }
    }

    fn mouse(&mut self, m: u32, x: i32, y: i32, up: f32) {
        let now = self.now();
        let Some(o) = self.open.as_mut().filter(|o| o.run != Run::Closing) else { return };
        let (x, y) = (x as f32, (y + o.travel) as f32);
        // The last drawn is on top.
        let id = if m == WM_MOUSELEAVE { None } else { o.hits.iter().rev().find(|h| h.0.has(x, y)).map(|h| h.1) };
        if id != o.hot {
            (o.was, o.turned, o.hot, o.dirty, o.tip) = (o.hot, now, id, true, None);
            unsafe { SetTimer(o.h, T_TIP, 500, None) };
        }
        o.inside = m != WM_MOUSELEAVE;
        let body = self.all.get(o.which);
        let mut a = At { f: &self.fonts, now, x, y, id, held: o.held };
        let g = match m {
            WM_MOUSEMOVE => body.moved(&a),
            WM_LBUTTONDOWN => {
                unsafe { SetCapture(o.h) };
                (o.held, a.held, o.dirty, o.tip) = (id, id, true, None);
                body.press(&a)
            }
            WM_LBUTTONUP => {
                unsafe { ReleaseCapture() };
                o.dirty = true;
                let was = o.held.take();
                a.id = id.filter(|_| was == id);
                body.click(&a, false)
            }
            WM_RBUTTONUP => body.click(&a, true),
            WM_MOUSEWHEEL => body.wheel(&a, up),
            _ => Go::Stay,
        };
        self.act(g);
    }
}

/// Above every window, those that always are too.
pub fn raise(h: HWND) {
    unsafe { SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
}

/// Takes the keyboard. Windows only listens to the program behind the latest input, so make one that does nothing.
pub fn keyboard(h: HWND) {
    unsafe {
        let mut i: INPUT = zeroed();
        i.r#type = INPUT_MOUSE;
        SendInput(1, &i, size_of::<INPUT>() as i32);
        SetForegroundWindow(h);
        SetFocus(h);
    }
}

/// Windows with a title, as the taskbar would show them.
fn windows() -> Vec<launcher::Window> {
    unsafe extern "system" fn each(h: HWND, p: LPARAM) -> i32 {
        unsafe {
            let mut t = [0u16; 300];
            let n = GetWindowTextW(h, t.as_mut_ptr(), 300);
            if n > 0 && wins::ordinary(h) {
                let exe = sys::exe_of(h);
                let exe = exe.strip_suffix(".exe").unwrap_or(&exe).into();
                (*(p as *mut Vec<launcher::Window>)).push(launcher::Window { id: h as isize, title: sys::narrow(&t), exe });
            }
        }
        1
    }
    let mut v = Vec::new();
    unsafe { EnumWindows(Some(each), &raw mut v as LPARAM) };
    v
}

/// The icon a window shows, for programs the list does not know.
fn window_icon(h: HWND) -> Option<Picture> {
    unsafe {
        let mut i = 0;
        for size in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
            SendMessageTimeoutW(h, WM_GETICON, size as usize, 0, SMTO_ABORTIFHUNG, 50, &mut i);
            if i != 0 {
                break;
            }
        }
        for class in [GCLP_HICON, GCLP_HICONSM] {
            if i == 0 {
                i = GetClassLongPtrW(h, class);
            }
        }
        if i == 0 {
            return None;
        }
        icon(i as HICON, 48)
    }
}

/// The icon of a program.
fn file_icon(path: &str, size: i32) -> Option<Picture> {
    unsafe {
        let mut i: HICON = null_mut();
        let n = PrivateExtractIconsW(sys::wide260(path).as_ptr(), 0, size, size, &mut i, null_mut(), 1, 0);
        if n == 0 || n == u32::MAX || i.is_null() {
            return None;
        }
        let p = icon(i, size);
        DestroyIcon(i);
        p
    }
}

/// The icon as a picture, `n` pixels wide and high.
pub fn icon(i: HICON, n: i32) -> Option<Picture> {
    unsafe {
        let mut s = Sheet::new(n, n)?;
        if DrawIconEx(s.dc, 0, 0, i, n, n, 0, null_mut(), DI_NORMAL) == 0 {
            return None;
        }
        GdiFlush();
        let mut px = s.all().to_vec();
        // Old icons have no transparency of their own.
        if px.iter().all(|p| p >> 24 == 0) {
            px.iter_mut().filter(|p| **p != 0).for_each(|p| *p |= 0xFF00_0000);
        }
        Some(Picture { w: n, h: n, px })
    }
}

pub fn run(w: What) {
    match w {
        What::App(id) => sys::spawn(&format!("shell:AppsFolder\\{id}")),
        What::Window(id) => {
            unsafe { AllowSetForegroundWindow(ASFW_ANY) };
            sys::send(&format!("bar-focus {id}"));
        }
        What::Copy(s) => _ = clip::copy(&s),
        What::File(p) => sys::spawn(&format!("\"{p}\"")),
        What::Folder(p) => sys::spawn(&format!("explorer.exe /select,\"{p}\"")),
        What::Settings => settings(),
        What::Panel(p) => command(&format!("{} panel-open {p}", screen::read().primary)),
        What::Wallpaper(p) => wall::everywhere(p),
        What::Prefix(_) => {}
        What::Dns => later::run(
            || dns::switch(!dns::state()),
            |r| match r {
                Ok(done) => inbox::own("DNS", done, icons::WORLD, &[], None, |_| {}),
                Err(why) => inbox::own_urgent("DNS", &why),
            },
        ),
        What::Vpn(name, on) => vpn::set(name, on),
        What::Ask(request) => agent::open("new", &request),
        What::Agent(Agent::New) => agent::open("new", ""),
        What::Agent(Agent::Resume) => agent::open("resume", ""),
        What::Agent(Agent::Screen) => shot::region(shot::For::Agent),
        What::Session(s) => session(s),
    }
}

pub fn session(s: Session) {
    unsafe {
        match s {
            Session::Lock => {
                LockWorkStation();
            }
            Session::LogOut => {
                ExitWindowsEx(EWX_LOGOFF, SHTDN_REASON_FLAG_PLANNED);
            }
            Session::Suspend => {
                LockWorkStation();
                SetSuspendState(false, false, false);
            }
            Session::Reboot => sys::spawn("shutdown /r /t 0"),
            Session::ShutDown => sys::spawn("shutdown /s /t 0"),
            Session::Quit => {
                sys::send("session-quit skip-confirmation");
            }
        }
    }
}

/// The annotation editor, before its window shows.
pub fn draw_annotation() {
    let s = shell();
    annotate::frame(&mut s.fonts, &s.look);
}

/// The loupe that takes a colour, at once.
pub fn draw_loupe() {
    let s = shell();
    pick::frame(&mut s.fonts, &s.look);
}

/// What a WM_KEYDOWN or a WM_CHAR means, if anything.
pub fn typed(m: u32, wp: WPARAM) -> Option<(Key, Mods)> {
    let down = |k: u16| unsafe { GetKeyState(k as i32) } < 0;
    if m == WM_CHAR {
        let c = wp as u16;
        let c = unsafe {
            match c {
                0xD800..=0xDBFF => {
                    HIGH = c;
                    None
                }
                0xDC00..=0xDFFF => char::decode_utf16([HIGH, c]).next().and_then(|c| c.ok()),
                _ => char::from_u32(c as u32),
            }
        };
        return c.filter(|c| *c >= ' ' && *c != '\u{7f}').map(|c| (Key::Char(c), Mods::default()));
    }
    let k = match wp as u16 {
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_BACK => Key::Back,
        VK_DELETE => Key::Delete,
        VK_RETURN => Key::Enter,
        VK_ESCAPE => Key::Escape,
        VK_TAB => Key::Tab,
        // The other keys come as characters, but for these the letter is what counts.
        c @ 0x41..=0x5A if down(VK_CONTROL) && !down(VK_MENU) => Key::Char((c as u8 + 32) as char),
        _ => return None,
    };
    Some((k, Mods { shift: down(VK_SHIFT), ctrl: down(VK_CONTROL), alt: down(VK_MENU) }))
}

/// WM_MOUSELEAVE, which windows-sys keeps with the common controls.
const WM_MOUSELEAVE: u32 = 0x02A3;

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
        match m {
            // Sent while we are busy opening or closing: looked at later.
            WM_ACTIVATE => {
                if wp & 0xFFFF == WA_INACTIVE as usize {
                    PostMessageW(h, LOST, 0, 0);
                }
            }
            LOST => {
                if GetForegroundWindow() != h {
                    shell().close(false);
                }
            }
            WM_KEYDOWN | WM_CHAR => {
                if let Some((k, m)) = typed(m, wp) {
                    shell().key(k, m);
                }
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MOUSELEAVE => {
                if m == WM_MOUSEMOVE && shell().open.as_ref().is_some_and(|o| !o.inside) {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                }
                shell().mouse(m, x, y, 0.0);
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT { x, y };
                ScreenToClient(h, &mut p);
                shell().mouse(m, p.x, p.y, (wp >> 16) as i16 as f32 / 120.0);
            }
            WM_TIMER => {
                let s = shell();
                let blinks = s.open.as_ref().map(|o| o.which).is_some_and(|w| s.all.get(w).blinks());
                let Some(o) = &mut s.open else { return 0 };
                match wp {
                    T_CARET => o.dirty |= blinks,
                    T_SECOND => center::tick(),
                    T_TIP => {
                        KillTimer(h, T_TIP);
                        (o.tip, o.dirty) = (o.hot, true);
                    }
                    _ => {
                        KillTimer(h, T_KEYBOARD);
                        // Start gives the keyboard up only once it is closed.
                        if o.run != Run::Closing && GetForegroundWindow() != h {
                            keyboard(h);
                        }
                    }
                }
            }
            WM_CLOSE => shell().close(true),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}
