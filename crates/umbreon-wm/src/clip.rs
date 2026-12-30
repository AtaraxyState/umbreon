//! What is copied: noticed, kept where only this user can read it, shown in its panel and put back.
use crate::later::{self, Lock};
use crate::{bar, crypt, panel, pic, sys, wall};
use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};
use core::ptr::null_mut;
use umbreon_ui::canvas::Picture;
use umbreon_ui::clip::{Ask, Clip, Entry, Kind, body, title};
use umbreon_ui::prefs::{self, S};
use umbreon_ui::ui::Pic;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::{DeleteFileW, FileTimeToLocalFileTime};
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_INSERT, VK_SHIFT, VK_V};
use windows_sys::Win32::UI::Shell::DragQueryFileW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const TEXT: u32 = 13;
const BITMAP: u32 = 8;
const FILES: u32 = 15;

const MOST_TEXT: usize = 4 << 20;
const MOST_IMAGE: usize = 32 << 20;
/// Before it is a png.
const MOST_BITMAP: usize = 512 << 20;

const FOLDER: &str = "clipboard";
const INDEX: &str = "index";

/// Whether a thread looks at the clipboard, and whether it changed since it began.
static LOOK: Lock<(bool, bool)> = Lock::new((false, false));
/// The clipboard's number after we put something there ourselves.
static mut OWN: u32 = 0;
/// The png we put there. Its bitmap, many times larger, is made only for a program that asks for it.
static mut OFFER: Vec<u8> = Vec::new();
/// The text on its way to the panel.
static mut ASKED: u32 = 0;

fn name(id: u32) -> String {
    format!("{id}")
}

fn own() -> &'static mut u32 {
    unsafe { &mut *(&raw mut OWN) }
}

/// Seconds since 1970, and how many more it is here.
fn now() -> (u64, i64) {
    unsafe {
        let mut t: FILETIME = core::mem::zeroed();
        let mut l = t;
        GetSystemTimeAsFileTime(&mut t);
        FileTimeToLocalFileTime(&t, &mut l);
        let s = |t: FILETIME| ((t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64) / 10_000_000;
        ((s(t) - 11_644_473_600) as u64, s(l) - s(t))
    }
}

// ---- noticing ----

/// Whether what is copied is followed.
static mut FOLLOWS: bool = false;

/// What is chosen about it may be something else: whether it is followed, and how much of it is kept.
pub fn settled() {
    let on = prefs::on(S::ClipOn);
    if on != unsafe { FOLLOWS } {
        if on {
            return start();
        }
        unsafe {
            FOLLOWS = false;
            RemoveClipboardFormatListener(bar::me());
        }
    }
    let gone = panel::clip().trimmed();
    if !gone.is_empty() {
        store(None, gone);
    }
}

/// Finds what was there last time, then follows what is copied from now on.
pub fn start() {
    if !prefs::on(S::ClipOn) {
        return;
    }
    unsafe { FOLLOWS = true };
    wall::aside(|| {
        let list = crypt::get(FOLDER, INDEX).and_then(|b| String::from_utf8(b).ok());
        later::here(move || {
            panel::clip().restore(&list.unwrap_or_default());
            unsafe { AddClipboardFormatListener(bar::me()) };
            changed();
        });
    });
}

/// The clipboard holds something else. Whoever filled it may still be at it, or have to be asked for it: looked at aside.
pub fn changed() {
    if unsafe { GetClipboardSequenceNumber() } == *own() {
        return;
    }
    let start = LOOK.with(|l| {
        l.1 = true;
        !core::mem::replace(&mut l.0, true)
    });
    if start {
        wall::aside(|| {
            loop {
                unsafe { Sleep(40) };
                LOOK.with(|l| l.1 = false);
                if let Some(c) = look() {
                    later::here(move || caught(c));
                }
                let more = LOOK.with(|l| {
                    l.0 = l.1;
                    l.1
                });
                if !more {
                    break;
                }
            }
        });
    }
}

struct Caught {
    entry: Entry,
    data: Vec<u8>,
}

/// Opens the clipboard, even if another program has it for a moment, and closes it.
struct Opened;

impl Opened {
    fn new(h: HWND) -> Option<Opened> {
        for _ in 0..20 {
            if unsafe { OpenClipboard(h) } != 0 {
                return Some(Opened);
            }
            unsafe { Sleep(5) };
        }
        None
    }

    /// Valid until it closes.
    fn get(&self, format: u32) -> Option<&[u8]> {
        unsafe {
            let g = GetClipboardData(format);
            let p = if g.is_null() { null_mut() } else { GlobalLock(g) };
            if p.is_null() {
                return None;
            }
            // Its address stays the same once unlocked: the clipboard's is not moved.
            let b = core::slice::from_raw_parts(p.cast(), GlobalSize(g));
            GlobalUnlock(g);
            Some(b)
        }
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

/// Windows' own history reads it first.
fn history() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")) }
}

fn png() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("PNG")) }
}

fn units(b: &[u8]) -> &[u16] {
    let b = &b[..b.len() & !1];
    unsafe { core::slice::from_raw_parts(b.as_ptr().cast(), b.len() / 2) }
}

fn look() -> Option<Caught> {
    let c = Opened::new(null_mut())?;
    let has = |f: u32| unsafe { IsClipboardFormatAvailable(f) } != 0;
    // Password managers say so.
    let secret = [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("Clipboard Viewer Ignore")];
    if secret.iter().any(|n| has(unsafe { RegisterClipboardFormatW(*n) })) {
        return None;
    }
    if c.get(history()).is_some_and(|b| b.len() >= 4 && b[..4] == [0; 4]) {
        return None;
    }
    let (kind, data) = if has(FILES) {
        (Kind::Files, files().into_bytes())
    } else if has(TEXT) {
        (Kind::Text, sys::narrow(units(c.get(TEXT)?)).into_bytes())
    } else if let Some(b) = c.get(png()).filter(|b| pic::shape(b).is_some()) {
        (Kind::Image, b.to_vec())
    } else {
        let b = c.get(BITMAP).filter(|b| b.len() <= MOST_BITMAP)?.to_vec();
        drop(c);
        (Kind::Image, pic::png(&b)?)
    };
    if data.len() > if kind == Kind::Image { MOST_IMAGE } else { MOST_TEXT } {
        return None;
    }
    let (title, shape) = match kind {
        Kind::Image => ("Image".into(), pic::shape(&data)?),
        _ => {
            let t = core::str::from_utf8(&data).ok()?;
            if t.trim().is_empty() {
                return None;
            }
            (title(t), (0, 0))
        }
    };
    Some(Caught::new(kind, title, shape, data))
}

impl Caught {
    fn new(kind: Kind, title: String, shape: (u32, u32), data: Vec<u8>) -> Caught {
        let hash = data.iter().fold(0xCBF2_9CE4_8422_2325, |h: u64, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01B3));
        Caught { entry: Entry { kind, title, size: data.len() as u64, hash, shape, when: now().0, ..Entry::default() }, data }
    }
}

/// The files that were copied, one per line.
fn files() -> String {
    unsafe {
        let d = GetClipboardData(FILES).cast();
        let mut out = String::new();
        for n in 0..if d as usize == 0 { 0 } else { DragQueryFileW(d, u32::MAX, null_mut(), 0) } {
            let mut b: Vec<u16> = vec![0; DragQueryFileW(d, n, null_mut(), 0) as usize + 1];
            DragQueryFileW(d, n, b.as_mut_ptr(), b.len() as u32);
            if n > 0 {
                out.push('\n');
            }
            out.push_str(&sys::narrow(&b));
        }
        out
    }
}

fn caught(c: Caught) {
    let p = panel::clip();
    let Some(gone) = p.add(c.entry) else { return };
    let Some(id) = p.latest().map(|e| e.id) else { return };
    store(Some((id, c.data)), gone);
    panel::redraw();
}

/// Writes the list, after what is new in it.
fn store(new: Option<(u32, Vec<u8>)>, gone: Vec<u32>) {
    for id in &gone {
        panel::forget(Pic::Clip(*id));
        panel::forget(Pic::Clipped(*id));
    }
    let list = panel::clip().save();
    later::run(
        move || {
            if let Some((id, data)) = &new
                && !crypt::keep(FOLDER, &name(*id), data)
            {
                note!("copie {id} : pas écrite\r\n");
            }
            crypt::keep(FOLDER, INDEX, list.as_bytes());
            gone.iter().for_each(|id| _ = unsafe { DeleteFileW(sys::local_in(FOLDER, &name(*id)).as_ptr()) });
        },
        |_| {},
    );
}

// ---- its panel ----

/// About to be drawn.
pub fn tick(c: &mut Clip) {
    (c.time, c.shift) = now();
}

/// Just drawn: what was missing is looked for.
pub fn want(c: &Clip) {
    wall::copied(&c.wanted);
    let asked = unsafe { &mut *(&raw mut ASKED) };
    if let Some(id) = c.missing().filter(|id| id != asked) {
        *asked = id;
        later::run(
            move || crypt::get(FOLDER, &name(id)).map(|b| body(&String::from_utf8_lossy(&b))),
            move |t| {
                unsafe { ASKED = 0 };
                let (t, cut) = t.unwrap_or_default();
                let c = panel::clip();
                // Another one may have been chosen since.
                if c.missing() == Some(id) {
                    c.body = Some((id, t, cut));
                }
                panel::redraw();
            },
        );
    }
}

/// From any thread.
pub fn picture(id: u32, w: i32, h: i32) -> Option<Picture> {
    pic::cover(pic::From::Bytes(&crypt::get(FOLDER, &name(id))?), w, h)
}

pub fn ask(a: Ask) {
    match a {
        Ask::Keep(gone, _) => store(None, gone),
        Ask::Put(id, paste) => {
            store(None, Vec::new());
            let Some(kind) = panel::clip().find(id).map(|e| e.kind) else { return };
            later::run(
                move || Some(formats(kind, crypt::get(FOLDER, &name(id))?)),
                move |v| match v {
                    Some(v) if put(&v) => {
                        if paste {
                            later::run(elsewhere, |ok| {
                                if ok {
                                    match prefs::pick(S::ClipPaste) {
                                        0 => {}
                                        3 => bar::press(&[VK_CONTROL, VK_SHIFT, VK_V]),
                                        4 => bar::press(&[VK_SHIFT, VK_INSERT]),
                                        _ => bar::press(&[VK_CONTROL, VK_V]),
                                    }
                                }
                            });
                        }
                    }
                    _ => note!("copie {id} : pas remise\r\n"),
                },
            );
        }
    }
}

fn wide_bytes(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn formats(kind: Kind, data: Vec<u8>) -> Vec<(u32, Vec<u8>)> {
    let text = || String::from_utf8_lossy(&data);
    match kind {
        Kind::Text => vec![(TEXT, wide_bytes(&text()))],
        Kind::Files => {
            // DROPFILES: where the names begin, no place, in UTF-16. Then the names, and nothing after the last one.
            let mut b: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
            text().lines().for_each(|l| b.extend(wide_bytes(l)));
            b.extend([0, 0]);
            vec![(FILES, b)]
        }
        // The bitmap has nothing in it: made later. Windows' history would ask for it at once, and ours has the picture already.
        Kind::Image => vec![(png(), data), (history(), vec![0; 4]), (BITMAP, Vec::new())],
    }
}

/// On the clipboard, in several forms. Our own list has it already.
fn put(v: &[(u32, Vec<u8>)]) -> bool {
    let ok = place(v);
    *own() = unsafe { GetClipboardSequenceNumber() };
    ok
}

fn place(v: &[(u32, Vec<u8>)]) -> bool {
    let Some(_open) = Opened::new(bar::me()) else { return false };
    unsafe {
        EmptyClipboard();
        v.iter().all(|(format, b)| {
            if b.is_empty() {
                OFFER = v[0].1.clone();
                SetClipboardData(*format, null_mut());
                return true;
            }
            give(*format, b)
        })
    }
}

/// The clipboard is open, or waits for this.
fn give(format: u32, b: &[u8]) -> bool {
    unsafe {
        let g = GlobalAlloc(GMEM_MOVEABLE, b.len());
        if g.is_null() {
            return false;
        }
        core::ptr::copy_nonoverlapping(b.as_ptr(), GlobalLock(g).cast(), b.len());
        GlobalUnlock(g);
        !SetClipboardData(format, g).is_null()
    }
}

/// A program asks for what was promised.
pub fn asked(format: u32) {
    let offer = unsafe { &*(&raw const OFFER) };
    if format == BITMAP && let Some(b) = pic::dib(offer) {
        give(format, &b);
    }
}

/// Something else was copied.
pub fn emptied() {
    unsafe { OFFER = Vec::new() };
}

/// Whether it could be: another program may hold the clipboard.
pub fn copy(s: &str) -> bool {
    place(&[(TEXT, wide_bytes(s))])
}

/// A picture ready to be copied, and what recognises it later.
pub struct Ready {
    forms: Vec<(u32, Vec<u8>)>,
    seen: Caught,
}

/// From any thread.
pub fn ready(png: Vec<u8>) -> Ready {
    let seen = Caught::new(Kind::Image, "Image".into(), pic::shape(&png).unwrap_or_default(), png.clone());
    Ready { seen, forms: formats(Kind::Image, png) }
}

/// A picture on the clipboard: its hash, its size, and the clipboard's number just after.
#[derive(Clone, Copy)]
pub struct Copied(u64, u64, u32);

impl Ready {
    /// On the clipboard and in the list.
    pub fn copy(self) -> Option<Copied> {
        let (hash, size) = (self.seen.entry.hash, self.seen.entry.size);
        let ok = put(&self.forms);
        if size <= MOST_IMAGE as u64 {
            caught(self.seen);
        }
        ok.then(|| Copied(hash, size, *own()))
    }
}

/// Off the list, and off the clipboard if it is still there.
pub fn forget(c: Copied) {
    if unsafe { GetClipboardSequenceNumber() } == c.2 && let Some(_open) = Opened::new(bar::me()) {
        unsafe { EmptyClipboard() };
    }
    let gone = panel::clip().forget(c.0, c.1);
    if !gone.is_empty() {
        store(None, gone);
        panel::redraw();
    }
}

pub fn text() -> Option<String> {
    let c = Opened::new(null_mut())?;
    Some(sys::narrow(units(c.get(TEXT)?)))
}

/// Waits until the keyboard is with another program.
fn elsewhere() -> bool {
    for _ in 0..50 {
        unsafe {
            Sleep(10);
            let (h, mut pid) = (GetForegroundWindow(), 0);
            GetWindowThreadProcessId(h, &mut pid);
            if !h.is_null() && pid != GetCurrentProcessId() {
                Sleep(40);
                return true;
            }
        }
    }
    false
}
