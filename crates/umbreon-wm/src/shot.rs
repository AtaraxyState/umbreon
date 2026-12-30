//! Pictures of the screen. Every monitor is copied as it is at that moment and shown still and dark; the part chosen with the
//! mouse goes to a file, to the clipboard and into a notification. Nothing is left of it afterwards.
use crate::panel::{self, Sheet};
use crate::sound::{self, Sound};
use crate::{agent, annotate, clip, inbox, keep, later, pic, pick, sys, wall};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::Cell;
use core::mem::zeroed;
use core::ptr::{null, null_mut};
use umbreon_ui::canvas::Picture;
use umbreon_ui::font::Fonts;
use umbreon_ui::icons;
use umbreon_ui::mark::{self, Backdrop};
use umbreon_ui::prefs::{self, S};
use umbreon_ui::shot::{Shade, between, is_nothing};
use umbreon_ui::style::Palette;
use umbreon_ui::toast::art_size;
use umbreon_win::clock::micros;
use umbreon_win::screen;
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const CLASS: *const u16 = w!("UmbreonShot");
const LOST: u32 = WM_APP + 1;

/// What a part of the screen is chosen for.
#[derive(Clone, Copy, PartialEq)]
pub enum For {
    /// To be kept.
    Me,
    Agent,
    /// To be drawn upon. The window used before.
    Editor(isize),
}

struct Pane {
    h: HWND,
    at: Rect,
    /// As it was, and as it is shown.
    clear: Sheet,
    seen: Sheet,
    shade: Shade,
}

struct State {
    panes: Vec<Pane>,
    mons: Vec<Rect>,
    from: Option<(i32, i32)>,
    to: (i32, i32),
    dirty: bool,
    what: For,
    /// Chosen, and waiting for Enter.
    held: Option<Rect>,
}

/// What was chosen last, for whoever wants it again.
static mut LAST: Option<Rect> = None;

static mut STATE: Option<State> = None;

fn state() -> &'static mut Option<State> {
    unsafe { &mut *(&raw mut STATE) }
}

pub fn start() {
    unsafe {
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), hCursor: LoadCursorW(null_mut(), IDC_CROSS), lpszClassName: CLASS, ..zeroed() };
        RegisterClassW(&c);
    }
}

pub fn is_open() -> bool {
    state().is_some()
}

pub fn busy() -> bool {
    state().as_ref().is_some_and(|s| s.dirty)
}

/// Lets a part of the screen be chosen.
pub fn region(what: For) {
    if is_open() || pick::is_open() || annotate::refuses() {
        return;
    }
    let (start, m) = (micros(), screen::read());
    let mons = m.rect[..m.n].to_vec();
    // All of them at the same moment, before anything of ours shows.
    let copies: Vec<Option<Sheet>> = mons.iter().map(seen).collect();
    let copied = micros();
    let mut panes = Vec::new();
    for (n, clear) in copies.into_iter().enumerate() {
        let at = mons[n];
        let (Some(mut clear), Some(mut seen)) = (clear, Sheet::new(at.w(), at.h())) else { continue };
        let shade = Shade::new(at.w(), at.h(), m.dpi[n] as f32 / 96.0, clear.all(), seen.all());
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let h = unsafe { CreateWindowExW(ex, CLASS, null(), WS_POPUP, at.l, at.t, at.w(), at.h(), null_mut(), null_mut(), GetModuleHandleW(null()), null()) };
        seen.show(h, &at);
        panes.push(Pane { h, at, clear, seen, shade });
    }
    panes.iter().for_each(|p| _ = unsafe { ShowWindow(p.h, SW_SHOWNOACTIVATE) });
    let to = pointer();
    let held = unsafe { LAST }.filter(|l| prefs::on(S::ShotAgain) && mons.iter().any(|m| m.hits(l)));
    let under = panes.iter().find(|p| p.at.has(to.0, to.1)).or(panes.first()).map(|p| p.h);
    *state() = Some(State { panes, mons, from: None, to, dirty: held.is_some(), what, held });
    match under {
        Some(h) => panel::keyboard(h),
        None => *state() = None,
    }
    note!("screenshot: monitors copied in {} ms, shown in {}\r\n", (copied - start) / 1000, (micros() - start) / 1000);
}

/// A whole monitor, or all of them.
pub fn whole(which: Option<usize>) {
    if is_open() || pick::is_open() || annotate::refuses() {
        return;
    }
    let m = screen::read();
    let mons = &m.rect[..m.n];
    let one = which.map(|n| mons.get(n).unwrap_or(&mons[m.primary]));
    let all = mons.iter().fold(mons[0], |a, r| Rect::new(a.l.min(r.l), a.t.min(r.t), a.r.max(r.r), a.b.max(r.b)));
    let part = *one.unwrap_or(&all);
    let copies = mons.iter().filter(|r| r.hits(&part)).filter_map(|r| Some((*r, seen(r)?))).collect::<Vec<_>>();
    take(cut(copies.into_iter(), &part), if which.is_some() { "fullscreen" } else { "all" });
}

/// With the pointer, if someone wants it.
fn seen(r: &Rect) -> Option<Sheet> {
    let mut s = copy(r)?;
    if prefs::on(S::ShotPointer) {
        s.pointer(r);
    }
    Some(s)
}

pub fn copy(r: &Rect) -> Option<Sheet> {
    let mut s = Sheet::new(r.w(), r.h())?;
    s.grab(r);
    Some(s)
}

/// This part of the desktop. Nothing where there is no monitor.
fn cut(from: impl Iterator<Item = (Rect, Sheet)>, part: &Rect) -> Picture {
    let mut px = Vec::new();
    px.resize(part.w() as usize * part.h() as usize, 0);
    for (at, mut sheet) in from {
        let (l, r) = (at.l.max(part.l), at.r.min(part.r));
        for y in at.t.max(part.t)..at.b.min(part.b) {
            if l < r {
                let (a, b) = (((y - at.t) * at.w() + l - at.l) as usize, ((y - part.t) * part.w() + l - part.l) as usize);
                let n = (r - l) as usize;
                px[b..b + n].iter_mut().zip(&sheet.all()[a..a + n]).for_each(|(o, c)| *o = c | 0xFF00_0000);
            }
        }
    }
    Picture { w: part.w(), h: part.h(), px }
}

fn pointer() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

pub fn frame(fonts: &mut Fonts, look: &Palette) {
    let Some(s) = state() else { return };
    s.dirty = false;
    let part = s.from.map(|f| between(f, s.to, &s.mons)).or(s.held);
    // Its size is written once, where the pointer is or where it begins.
    let at = s.held.map_or(s.to, |r| (r.l, r.t));
    let at = if s.panes.iter().any(|p| p.at.has(at.0, at.1)) { at } else { s.to };
    for p in &mut s.panes {
        let size = part.filter(|_| p.at.has(at.0, at.1)).map(|r| (r.w(), r.h()));
        p.shade.asks = s.held.is_some();
        let changed = p.shade.choose(part.map(|r| r.shift(-p.at.l, -p.at.t)), size, p.clear.all(), p.seen.all(), fonts, look);
        changed.iter().for_each(|r| p.seen.touch(p.h, &p.at, r));
    }
}

/// Everything goes. Whoever had the keyboard gets it back, unless something else of ours comes next.
fn close(next: bool) -> Option<State> {
    let s = state().take()?;
    // Even of what was given up.
    if let Some(r) = s.held {
        unsafe { LAST = Some(r) };
    }
    s.panes.iter().for_each(|p| _ = unsafe { DestroyWindow(p.h) });
    if !next {
        sys::send("bar-done");
    }
    Some(s)
}

/// Monitors came, went or changed.
pub fn screens() {
    close(false);
}

fn chosen(part: Rect) {
    if let Some(s) = state().as_mut().filter(|_| !is_nothing(&part)) {
        s.held = Some(part);
    }
    let edits = state().as_ref().is_some_and(|s| matches!(s.what, For::Editor(_))) && !is_nothing(&part);
    let Some(s) = close(edits) else { return };
    if !is_nothing(&part) {
        let p = cut(s.panes.into_iter().map(|p| (p.at, p.clear)), &part);
        match s.what {
            For::Me => take(p, "region"),
            For::Editor(front) => {
                sound::play(Sound::Capture);
                annotate::begin(p, front);
            }
            For::Agent => {
                sound::play(Sound::Capture);
                later::run(
                    move || pic::pack(&p).and_then(|png| agent::show(&png)),
                    |asked| match asked {
                        Some(a) => agent::open("new", &a),
                        None => failed("Failed to write the screenshot"),
                    },
                );
            }
        }
    }
}

// ---- what becomes of it ----

/// What is chosen about captures, for a slow thread.
struct Chosen {
    folder: String,
    pattern: String,
    save: bool,
    copy: bool,
    /// Its quality, for a file that is a jpeg.
    jpeg: Option<f32>,
    /// The name says what was taken.
    kind: bool,
}

/// A name that is not taken in the folder: its path, and itself.
fn name(kind: &str, c: &Chosen) -> (String, String) {
    let stem: String = keep::written(&c.pattern, &keep::now()).chars().map(|c| if c < ' ' || "\\/:*?\"<>|".contains(c) { '-' } else { c }).collect();
    let folder = if c.folder.is_empty() { wall::pictures() } else { c.folder.trim_end_matches('\\').into() };
    unsafe { windows_sys::Win32::Storage::FileSystem::CreateDirectoryW(sys::wide(&folder).as_ptr(), null()) };
    for n in 0.. {
        let mut name = stem.clone();
        if n > 0 {
            name += &format!("-{n}");
        }
        if c.kind {
            name += &format!("-{kind}");
        }
        name += if c.jpeg.is_some() { ".jpg" } else { ".png" };
        let path = format!("{folder}\\{name}");
        if n == 1000 || pic::written(&sys::wide(&path)).is_none() {
            return (path, name);
        }
    }
    unreachable!()
}

/// Taken: to the editor first if someone wants that, else where it goes.
fn take(p: Picture, kind: &'static str) {
    if prefs::on(S::Annotate) {
        sound::play(Sound::Capture);
        return annotate::begin(p, unsafe { GetForegroundWindow() } as isize);
    }
    keep(p, kind, None, true);
}

/// To a file, the clipboard and a notification. `around`: the frame to put around it, and its colours.
pub fn keep(p: Picture, kind: &'static str, around: Option<(Backdrop, (u32, u32))>, loud: bool) {
    if loud {
        sound::play(Sound::Capture);
    }
    let k = panel::largest();
    let c = Chosen { folder: prefs::text(S::ShotFolder).into(), pattern: prefs::text(S::ShotName).into(), save: prefs::on(S::ShotSave), copy: prefs::on(S::ShotCopy), jpeg: (prefs::pick(S::ShotFormat) == 1).then(|| prefs::num(S::ShotFine)), kind: prefs::on(S::ShotKind) };
    if !c.save && !c.copy {
        return;
    }
    later::run(
        move || {
            let start = micros();
            let p = match around {
                Some((b, colours)) => mark::framed(Some(&p), p.w, p.h, &b, colours, 1.0),
                None => p,
            };
            let (path, name) = if c.save { name(kind, &c) } else { Default::default() };
            let file = sys::wide(&path);
            if c.save && c.jpeg.is_some_and(|q| !pic::jpeg(&p, &file, q)) {
                return Err("Failed to write the screenshot");
            }
            // What is copied is always a png.
            let png = if c.copy || c.jpeg.is_none() { pic::pack(&p).ok_or("Failed to encode the screenshot")? } else { Vec::new() };
            let small = art_size((p.w as f32, p.h as f32)).and_then(|(w, h)| pic::scaled(&p, ((w * k + 0.5) as i32).max(1), ((h * k + 0.5) as i32).max(1)));
            let size = (p.w, p.h, png.len());
            drop(p);
            if c.save && c.jpeg.is_none() && !sys::write_bytes(&file, &png) {
                return Err("Failed to write the screenshot");
            }
            let ready = c.copy.then(|| clip::ready(png));
            note!("screenshot: {} x {}, {}, ready in {} ms\r\n", size.0, size.1, if c.jpeg.is_some() { "jpeg".into() } else { format!("{} KB", size.2 / 1024) }, (micros() - start) / 1000);
            Ok((path, name, small, ready))
        },
        |r| match r {
            Ok((path, name, small, ready)) => {
                let copied = Cell::new(ready.and_then(|r| r.copy()));
                // As Noctalia, which says nothing of what is only copied.
                if path.is_empty() {
                    return;
                }
                let answers = [("Open", icons::PHOTO), ("Show in folder", icons::FOLDER_OPEN), ("Annotate", icons::PENCIL), ("Delete", icons::TRASH)];
                inbox::own("Screenshot saved", &name, icons::SCREENSHOT, &answers, small, move |n| match n {
                    0 => sys::spawn(&format!("\"{path}\"")),
                    1 => sys::spawn(&format!("explorer.exe /select,\"{path}\"")),
                    2 => annotate::file(&path),
                    _ => delete(&path, copied.take().filter(|_| prefs::on(S::ShotForget))),
                });
            }
            Err(why) => failed(why),
        },
    );
}

pub fn failed(why: &str) {
    inbox::own_urgent("Screenshot failed", why);
}

/// To the recycle bin.
fn delete(path: &str, copied: Option<clip::Copied>) {
    // A list of one: it ends with two zeros.
    let mut from = sys::wide(path);
    from.push(0);
    later::run(
        move || unsafe {
            let flags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16;
            let mut o = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: from.as_ptr(), fFlags: flags, ..zeroed() };
            SHFileOperationW(&mut o) == 0 && o.fAnyOperationsAborted == 0
        },
        move |ok| match (ok, copied) {
            (false, _) => failed("Failed to move screenshot to trash"),
            (true, Some(c)) => clip::forget(c),
            _ => {}
        },
    );
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let Some(s) = state() else { return DefWindowProcW(h, m, wp, lp) };
        // Of the desktop, even outside this window.
        let at = || {
            let o = s.panes.iter().find(|p| p.h == h).map_or((0, 0), |p| (p.at.l, p.at.t));
            (o.0 + lp as i16 as i32, o.1 + (lp >> 16) as i16 as i32)
        };
        match m {
            WM_LBUTTONDOWN => {
                let p = at();
                (s.from, s.to, s.dirty, s.held) = (Some(p), p, true, None);
                SetCapture(h);
            }
            WM_MOUSEMOVE => {
                let p = at();
                if s.from.is_some() && p != s.to {
                    (s.to, s.dirty) = (p, true);
                }
            }
            WM_LBUTTONUP => {
                if let Some(f) = s.from {
                    let part = between(f, at(), &s.mons);
                    if prefs::on(S::ShotAsk) {
                        ReleaseCapture();
                        (s.from, s.held, s.dirty) = (None, Some(part).filter(|p| !is_nothing(p)), true);
                    } else {
                        chosen(part);
                    }
                }
            }
            WM_KEYDOWN if wp == VK_ESCAPE as usize => _ = close(false),
            WM_KEYDOWN if wp == VK_RETURN as usize || wp == VK_SPACE as usize => {
                if let Some(part) = s.held {
                    chosen(part);
                }
            }
            WM_KEYDOWN if wp == VK_A as usize && GetKeyState(VK_CONTROL as i32) < 0 => {
                let all = s.mons.iter().fold(s.mons[0], |a, r| Rect::new(a.l.min(r.l), a.t.min(r.t), a.r.max(r.r), a.b.max(r.b)));
                chosen(all);
            }
            WM_ACTIVATE => {
                if wp & 0xFFFF == WA_INACTIVE as usize {
                    PostMessageW(h, LOST, 0, 0);
                }
            }
            LOST => {
                let f = GetForegroundWindow();
                if !s.panes.iter().any(|p| p.h == f) {
                    close(false);
                }
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}
