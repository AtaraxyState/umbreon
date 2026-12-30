//! The file explorer, `umbreon --explorer [FOLDER]`: a process of its own, as each Explorer window would be one, so that what
//! Windows loads for files never stays with the bar. `umbreon-ui` draws it and decides what a click means; here are the window,
//! the folders read aside and the watch on the one shown.
//!
//! Nothing runs while nothing changes: the folder shown is watched by a thread asleep until Windows says it changed.
use crate::panel::{self, Sheet};
use crate::{fileops, keep, later, sys};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use umbreon_ui::canvas::*;
use umbreon_ui::num::{ceil, floor};
use umbreon_ui::explorer::{self, Ask, Entry, Explorer, Place, TALL, TOP, WIDE};
use umbreon_ui::font::Fonts;
use umbreon_ui::icons;
use umbreon_ui::prefs::{self, S};
use umbreon_ui::style::*;
use umbreon_ui::ui::*;
use umbreon_win::clock::micros;
use umbreon_win::screen;
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmFlush};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::WindowsProgramming::{DRIVE_CDROM, DRIVE_REMOTE, DRIVE_REMOVABLE};
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::GUID;
use windows_sys::w;

const CLASS: *const u16 = w!("UmbreonFiles");
const T_CARET: usize = 1;
const T_TIP: usize = 2;
const T_HELD: usize = 3;
/// A folder that changes often is read again at most this often.
const T_CHANGED: usize = 4;
/// What `later` hands back, and what the watch says.
const HEARD: u32 = WM_APP + 1;
const CHANGED: u32 = WM_APP + 2;
/// From the bar: the colours changed.
const RECOLOUR: u32 = WM_APP + 3;
const EDGE: f32 = 6.0;
const LEAST: (f32, f32) = (640.0, 420.0);

struct Win {
    h: HWND,
    body: Explorer,
    fonts: Fonts,
    look: Palette,
    sheet: Option<Sheet>,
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
    /// The folder watched, and what stops its thread.
    watched: String,
    stop: HANDLE,
    /// Where the pointer changed what it is on, to be drawn again alone.
    spot: Option<R>,
    /// The last whole picture still moved by itself.
    rolls: bool,
}

static mut WIN: Option<Win> = None;

fn win() -> Option<&'static mut Win> {
    unsafe { (*(&raw mut WIN)).as_mut() }
}

/// The colours the bar uses, as it last kept them.
fn look() -> Palette {
    crate::wall::kept_look().unwrap_or_else(|| TOKYO_NIGHT_MOON.derive())
}

/// Tells every explorer window that the colours were kept anew, so that they take them at once.
pub fn recolour() {
    let mut h = null_mut();
    loop {
        h = unsafe { FindWindowExW(null_mut(), h, CLASS, null()) };
        if h.is_null() {
            return;
        }
        unsafe { PostMessageW(h, RECOLOUR, 0, 0) };
    }
}

pub fn main(rest: &str) -> u32 {
    keep::read();
    // Windows' menus and file engine want this thread to be of the kind windows are.
    // Dragging needs OLE, which includes it.
    unsafe { _ = windows::Win32::System::Ole::OleInitialize(None) };
    let start = micros();
    let path = rest.trim().trim_matches('"');
    let path = if path.is_empty() { home() } else { clean(path) };
    let (body, first) = Explorer::new(&path);
    unsafe {
        let c = WNDCLASSW { style: 0, lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: CLASS, ..zeroed() };
        RegisterClassW(&c);
        let m = screen::read();
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        let i = (0..m.n).find(|&i| m.rect[i].has(p.x, p.y)).unwrap_or(m.primary);
        let (k, on) = (m.dpi[i] as f32 / 96.0, m.work[i]);
        let px = |v: f32| (v * k + 0.5) as i32;
        let (w, h) = (px(WIDE).min(on.w()), px(TALL).min(on.h()));
        let h = CreateWindowExW(0, CLASS, w!("Files"), WS_OVERLAPPEDWINDOW, on.l + (on.w() - w) / 2, on.t + (on.h() - h) / 2, w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        if h.is_null() {
            note!("explorateur : pas de fenêtre ({})\r\n", GetLastError());
            return 1;
        }
        later::open(h, HEARD);
        // Files dragged from elsewhere come as WM_DROPFILES.
        windows_sys::Win32::UI::Shell::DragAcceptFiles(h, 1);
        WIN = Some(Win {
            h,
            body,
            fonts: Fonts::new(),
            look: look(),
            sheet: None,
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
            watched: String::new(),
            stop: null_mut(),
            spot: None,
            rolls: false,
        });
        let o = win().unwrap();
        o.title();
        o.body.places = places();
        o.act(Go::Files(first));
        drives();
        DwmExtendFrameIntoClientArea(h, &MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 });
        SetWindowPos(h, null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        frame();
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        SetTimer(h, T_CARET, 530, None);
        note!("explorateur : ouvert en {} ms\r\n", (micros() - start) / 1000);
        let mut m: MSG = zeroed();
        'all: loop {
            let moving = win().is_some_and(|o| o.busy && IsIconic(o.h) == 0);
            if !moving {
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
            match win() {
                Some(o) if o.dirty || o.busy || o.spot.is_some() => {
                    frame();
                    if o.busy {
                        DwmFlush();
                    }
                }
                Some(_) => {}
                None => break,
            }
        }
    }
    0
}

/// Draws it, and shows it.
fn frame() {
    let Some(o) = win() else { return };
    let mut c: RECT = unsafe { zeroed() };
    unsafe { GetClientRect(o.h, &mut c) };
    let (w, h) = (c.right, c.bottom);
    if w < 1 || h < 1 {
        (o.busy, o.dirty, o.spot) = (false, false, None);
        return;
    }
    let now = o.now();
    let sheet = match o.sheet.take().filter(|s| (s.w, s.h) == (w, h)) {
        Some(s) => o.sheet.insert(s),
        None => match Sheet::new(w, h) {
            // A new sheet holds nothing yet: all of it is drawn.
            Some(s) => {
                o.dirty = true;
                o.sheet.insert(s)
            }
            None => return,
        },
    };
    let b = r(0.0, 0.0, w as f32, h as f32);
    // Only the pointer moved from one thing to another: only those two are drawn again, the rest of the picture stays. The
    // pointer crosses a long list many times a second, and the whole window takes some milliseconds.
    let part = o.spot.filter(|_| !o.dirty && !o.rolls).map(|s| {
        let (l, t) = (floor(s.x) - 2.0, floor(s.y) - 2.0);
        r(l, t, ceil(s.right()) + 2.0 - l, ceil(s.bottom()) + 2.0 - t).both(&b)
    });
    let k = unsafe { GetDpiForWindow(o.h) } as f32 / 96.0 * prefs::num(S::UiScale);
    // A part drawn alone leaves out what lies outside it: the places known stay those of the whole picture.
    let mut aside = Vec::new();
    let hits = if part.is_some() { &mut aside } else { &mut o.hits };
    hits.clear();
    let turn = way(now - o.turned, FAST);
    let mut u = Ui { c: Canvas::new(sheet.all(), w, h), f: &mut o.fonts, p: &o.look, k, hot: o.hot, was: o.was, turn, held: o.held, hits, now, busy: turn < 1.0, inside: 1.0 };
    if let Some(p) = part {
        u.c.clip = p;
    }
    o.body.zoomed = unsafe { IsZoomed(o.h) } != 0;
    o.body.draw(&mut u, b);
    if let Some(id) = o.tip
        && let Some(t) = o.body.tip(id)
        && let Some(q) = u.hits.iter().find(|h| h.1 == id).map(|h| h.0)
    {
        u.tip(&q, t, &b);
    }
    o.busy = u.busy;
    if part.is_none() {
        // Something other than the pointer's fading moves: a list that rolls. Each picture is then drawn whole.
        o.rolls = u.busy && turn >= 1.0;
    }
    o.dirty = false;
    if turn >= 1.0 {
        o.spot = None;
    }
    unsafe {
        let d = GetDC(o.h);
        match part {
            Some(p) => sheet.blit_part(d, p.x as i32, p.y as i32, p.w as i32, p.h as i32),
            None => sheet.blit(d),
        }
        ReleaseDC(o.h, d);
    }
}

impl Win {
    fn now(&self) -> f32 {
        (micros() - self.base) as f32 / 1000.0
    }

    /// The window's name is the folder's, as the Explorer's.
    fn title(&self) {
        let p = self.body.path().trim_end_matches('\\');
        let name = p.rsplit('\\').next().filter(|n| !n.is_empty()).unwrap_or(p);
        unsafe { SetWindowTextW(self.h, sys::wide(name).as_ptr()) };
    }

    fn act(&mut self, g: Go) {
        match g {
            Go::Stay => return,
            Go::Close => return unsafe { _ = PostMessageW(self.h, WM_CLOSE, 0, 0) },
            Go::Copy(s) => _ = crate::clip::copy(&s),
            Go::Paste => {
                if let Some(t) = crate::clip::text() {
                    self.body.paste(&t);
                }
            }
            Go::Files(Ask::List(id, path)) => list(id, path),
            Go::Files(Ask::Open(path)) => open(&path),
            Go::Files(Ask::Minimize) => unsafe { _ = ShowWindow(self.h, SW_MINIMIZE) },
            Go::Files(Ask::Maximize) => unsafe { _ = ShowWindow(self.h, if IsZoomed(self.h) != 0 { SW_RESTORE } else { SW_MAXIMIZE }) },
            Go::Files(Ask::Copy(all, cut)) => _ = fileops::copy(self.h, &all, cut),
            Go::Files(Ask::Paste(to)) => fileops::paste(self.h, &to),
            Go::Files(Ask::Delete(all, forever)) => fileops::delete(self.h, all, forever),
            Go::Files(Ask::Rename(path, to)) => fileops::rename(self.h, path, to),
            Go::Files(Ask::NewFolder(dir)) => {
                if let Some(name) = fileops::new_folder(&dir) {
                    self.body.made(&name);
                }
            }
            Go::Files(Ask::Drag(all)) => {
                // Windows follows the button from here on, and keeps the message that lets it go.
                unsafe { ReleaseCapture() };
                (self.held, self.dirty) = (None, true);
                frame();
                fileops::drag(self.h, &all);
            }
            Go::Files(Ask::Menu(all, dir, x, y)) => {
                let mut p = POINT { x, y };
                unsafe { ClientToScreen(self.h, &mut p) };
                let more = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
                if let fileops::Chosen::Rename = fileops::menu(self.h, &all, &dir, p.x, p.y, more) {
                    let g = self.body.rename();
                    self.dirty = true;
                    return self.act(g);
                }
            }
            _ => {}
        }
        self.title();
        self.watch();
        self.dirty = true;
    }

    /// Follows the folder shown, and only that one.
    fn watch(&mut self) {
        let path = self.body.path();
        if path == self.watched {
            return;
        }
        self.watched = path.into();
        unsafe {
            if !self.stop.is_null() {
                SetEvent(self.stop);
                CloseHandle(self.stop);
                self.stop = null_mut();
            }
            let change = FindFirstChangeNotificationW(sys::wide(path).as_ptr(), 0, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_ATTRIBUTES);
            if change == INVALID_HANDLE_VALUE {
                return;
            }
            let stop = CreateEventW(null(), 1, 0, null());
            let mut theirs = null_mut();
            DuplicateHandle(GetCurrentProcess(), stop, GetCurrentProcess(), &mut theirs, 0, 0, DUPLICATE_SAME_ACCESS);
            self.stop = stop;
            let job = alloc::boxed::Box::into_raw(alloc::boxed::Box::new((change as usize, theirs as usize, self.h as usize)));
            CloseHandle(CreateThread(null(), 64 << 10, Some(watching), job.cast(), STACK_SIZE_PARAM_IS_A_RESERVATION, null_mut()));
        }
    }

    fn mouse(&mut self, m: u32, wp: WPARAM, x: i32, y: i32, up: f32) {
        let now = self.now();
        let (x, y) = (x as f32, y as f32);
        let id = if m == WM_MOUSELEAVE { None } else { self.hits.iter().rev().find(|h| h.0.has(x, y)).map(|h| h.1) };
        if id != self.hot {
            let turned = if Explorer::fades(id) || Explorer::fades(self.hot) { now } else { -1e3 };
            // What changes is where the two are; a tip shown goes, and it may be anywhere.
            let near = |i: Option<Id>| self.hits.iter().rev().find(|h| Some(h.1) == i).map(|h| h.0);
            for q in [near(self.hot), near(id)].into_iter().flatten() {
                self.spot = Some(self.spot.map_or(q, |s| s.or(&q)));
            }
            self.dirty |= self.tip.is_some();
            (self.was, self.turned, self.hot, self.tip) = (self.hot, turned, id, None);
            unsafe { SetTimer(self.h, T_TIP, 500, None) };
        }
        self.inside = m != WM_MOUSELEAVE;
        explorer::held_keys(wp & 4 != 0, wp & 8 != 0);
        let fonts: &Fonts = unsafe { &*(&raw const self.fonts) };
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
            // The mouse's side buttons go back and ahead, as in the Explorer.
            WM_XBUTTONUP => {
                let ahead = (wp >> 16) as u16 == 2;
                self.body.key(if ahead { umbreon_ui::edit::Key::Right } else { umbreon_ui::edit::Key::Left }, umbreon_ui::edit::Mods { alt: true, ..Default::default() }, now)
            }
            WM_MOUSEWHEEL => self.body.wheel(&a, up),
            _ => Go::Stay,
        };
        self.act(g);
    }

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

/// Asleep until the folder changes, then says so; ends when told to, or when the folder is gone.
unsafe extern "system" fn watching(job: *mut c_void) -> u32 {
    unsafe {
        let (change, stop, h) = *alloc::boxed::Box::from_raw(job.cast::<(usize, usize, usize)>());
        let both = [change as HANDLE, stop as HANDLE];
        while WaitForMultipleObjects(2, both.as_ptr(), 0, INFINITE) == WAIT_OBJECT_0 {
            PostMessageW(h as HWND, CHANGED, 0, 0);
            if FindNextChangeNotification(both[0]) == 0 {
                break;
            }
        }
        FindCloseChangeNotification(both[0]);
        CloseHandle(both[1]);
    }
    0
}

/// What is in a folder, read aside: a slow disk never holds up the window.
fn list(id: u32, path: String) {
    later::run(
        {
            let path = path.clone();
            move || read(&path)
        },
        move |r| {
            if let Some(o) = win() {
                o.body.listed(id, &path, r);
                o.dirty = true;
            }
        },
    );
}

fn read(path: &str) -> Result<Vec<Entry>, String> {
    let pattern = sys::wide(&explorer::join(path, "*"));
    let mut v = Vec::new();
    unsafe {
        let mut d: WIN32_FIND_DATAW = zeroed();
        let f = FindFirstFileExW(pattern.as_ptr(), FindExInfoBasic, (&raw mut d).cast(), FindExSearchNameMatch, null(), FIND_FIRST_EX_LARGE_FETCH);
        if f == INVALID_HANDLE_VALUE {
            return match GetLastError() {
                ERROR_FILE_NOT_FOUND => Ok(v),
                ERROR_ACCESS_DENIED => Err("Access denied".into()),
                ERROR_PATH_NOT_FOUND | ERROR_INVALID_NAME | ERROR_DIRECTORY | ERROR_BAD_NETPATH => Err("This folder does not exist".into()),
                ERROR_NOT_READY => Err("The drive is not ready".into()),
                e => Err(format!("Cannot read this folder (error {e})")),
            };
        }
        loop {
            let name = sys::narrow(&d.cFileName);
            if name != "." && name != ".." {
                let a = d.dwFileAttributes;
                let stamp = (d.ftLastWriteTime.dwHighDateTime as u64) << 32 | d.ftLastWriteTime.dwLowDateTime as u64;
                v.push(Entry {
                    name,
                    folder: a & FILE_ATTRIBUTE_DIRECTORY != 0,
                    size: (d.nFileSizeHigh as u64) << 32 | d.nFileSizeLow as u64,
                    stamp,
                    when: when(&d.ftLastWriteTime),
                    hidden: a & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0,
                });
            }
            if FindNextFileW(f, &mut d) == 0 {
                break;
            }
        }
        FindClose(f);
    }
    Ok(v)
}

/// "2026-12-27 14:03", in the time of this place.
fn when(t: &FILETIME) -> String {
    let mut l: FILETIME = unsafe { zeroed() };
    if unsafe { FileTimeToLocalFileTime(t, &mut l) } == 0 {
        return String::new();
    }
    let v = (l.dwHighDateTime as u64) << 32 | l.dwLowDateTime as u64;
    if v == 0 {
        return String::new();
    }
    let minutes = v / 600_000_000;
    let (day, minute) = ((minutes / 1440) as i64, minutes % 1440);
    // Days since 1601-01-01 to a date, as Howard Hinnant counts them from 1970.
    let z = day - 134_774 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y}-{m:02}-{d:02} {:02}:{:02}", minute / 60, minute % 60)
}

/// Opened as a double click in the Explorer does.
fn open(path: &str) {
    let p = sys::wide(path);
    let r = unsafe { ShellExecuteW(null_mut(), null(), p.as_ptr(), null(), null(), SW_SHOWNORMAL) } as isize;
    if r <= 32 {
        note!("explorateur : ouverture impossible (code {r})\r\n");
    }
}

/// "c:" -> "C:\", and no slash at the end otherwise.
fn clean(p: &str) -> String {
    let p = p.replace('/', "\\");
    let p = p.trim_end_matches('\\');
    if p.len() == 2 && p.ends_with(':') { format!("{}\\", p.to_uppercase()) } else if p.is_empty() { "C:\\".into() } else { p.into() }
}

fn known(id: &GUID) -> Option<String> {
    unsafe {
        let mut p = null_mut();
        if SHGetKnownFolderPath(id, 0, null_mut(), &mut p) < 0 || p.is_null() {
            return None;
        }
        let n = (0..).take_while(|&i| *p.add(i) != 0).count();
        let s = String::from_utf16_lossy(core::slice::from_raw_parts(p, n));
        CoTaskMemFree(p.cast());
        Some(s)
    }
}

fn home() -> String {
    known(&FOLDERID_Profile).unwrap_or_else(|| "C:\\".into())
}

/// The user's own folders, as Dolphin lists them.
fn places() -> Vec<Place> {
    let all: [(&str, char, &GUID); 7] = [
        ("Home", icons::HOME, &FOLDERID_Profile),
        ("Desktop", icons::DEVICE_DESKTOP, &FOLDERID_Desktop),
        ("Documents", icons::FILE_TEXT, &FOLDERID_Documents),
        ("Downloads", icons::DOWNLOAD, &FOLDERID_Downloads),
        ("Pictures", icons::PHOTO, &FOLDERID_Pictures),
        ("Music", icons::MUSIC, &FOLDERID_Music),
        ("Videos", icons::MOVIE, &FOLDERID_Videos),
    ];
    all.iter().filter_map(|(name, icon, id)| Some(Place { name: (*name).into(), path: known(id)?, icon: *icon, room: None })).collect()
}

/// The disks, with how full they are: asked aside, a network one can take long to answer.
fn drives() {
    later::run(
        || {
            let mut v = Vec::new();
            let mask = unsafe { GetLogicalDrives() };
            for i in 0..26 {
                if mask & (1 << i) == 0 {
                    continue;
                }
                let root = format!("{}:\\", (b'A' + i) as char);
                let w = sys::wide(&root);
                let kind = unsafe { GetDriveTypeW(w.as_ptr()) };
                let icon = match kind {
                    DRIVE_REMOVABLE => icons::DEVICE_FLOPPY,
                    DRIVE_REMOTE => icons::SERVER,
                    DRIVE_CDROM => icons::DISC,
                    _ => icons::STORAGE,
                };
                let (mut free, mut all) = (0u64, 0u64);
                let room = (unsafe { GetDiskFreeSpaceExW(w.as_ptr(), null_mut(), &mut all, &mut free) } != 0).then_some((free, all));
                let mut label = [0u16; 64];
                unsafe { GetVolumeInformationW(w.as_ptr(), label.as_mut_ptr(), 64, null_mut(), null_mut(), null_mut(), null_mut(), 0) };
                let label = sys::narrow(&label);
                let fallback = match kind {
                    DRIVE_REMOVABLE => "Removable Disk",
                    DRIVE_REMOTE => "Network Drive",
                    DRIVE_CDROM => "CD Drive",
                    _ => "Local Disk",
                };
                let name = format!("{} ({}:)", if label.is_empty() { fallback } else { &label }, (b'A' + i) as char);
                v.push(Place { name, path: root, icon, room });
            }
            v
        },
        |v| {
            if let Some(o) = win() {
                o.body.drives = v;
                o.dirty = true;
            }
        },
    );
}

/// WM_MOUSELEAVE, which windows-sys keeps with the common controls.
const WM_MOUSELEAVE: u32 = 0x02A3;

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let Some(o) = win().filter(|o| o.h == h) else {
            return if m == WM_NCCALCSIZE && wp != 0 { 0 } else { DefWindowProcW(h, m, wp, lp) };
        };
        let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
        let mut said = 0;
        if fileops::menu_message(m, wp, lp, &mut said) {
            return said;
        }
        match m {
            WM_DROPFILES => {
                let (all, x, y) = fileops::dropped(wp);
                let on = o.hits.iter().rev().find(|h| h.0.has(x as f32, y as f32)).map(|h| h.1);
                fileops::drop_into(h, all, o.body.folder_at(on));
            }
            HEARD => later::heard(lp),
            CHANGED => _ = SetTimer(h, T_CHANGED, 150, None),
            RECOLOUR => {
                o.look = look();
                o.dirty = true;
            }
            WM_NCCALCSIZE if wp != 0 => {
                if IsZoomed(h) != 0 {
                    let p = &mut *(lp as *mut NCCALCSIZE_PARAMS);
                    let mut i: MONITORINFO = zeroed();
                    i.cbSize = size_of::<MONITORINFO>() as u32;
                    GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i);
                    p.rgrc[0] = i.rcWork;
                }
                return 0;
            }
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
                    None => o.dirty = true,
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
            // The colours and the settings may have changed while it was in the back.
            WM_ACTIVATE if wp & 0xFFFF != WA_INACTIVE as usize => {
                keep::read();
                o.look = look();
                o.dirty = true;
            }
            WM_ENTERSIZEMOVE => _ = SetTimer(h, T_HELD, 15, None),
            WM_EXITSIZEMOVE => _ = KillTimer(h, T_HELD),
            WM_KEYDOWN | WM_SYSKEYDOWN | WM_CHAR => {
                let now = o.now();
                let g = if m != WM_CHAR && wp as u16 == VK_F5 {
                    o.body.refresh()
                } else if m != WM_CHAR && wp as u16 == VK_F2 {
                    o.body.rename()
                } else if m != WM_CHAR && (wp as u16 == VK_APPS || wp as u16 == VK_F10 && GetKeyState(VK_SHIFT as i32) < 0) {
                    // The menu key: Windows' menu for what is chosen, at the line the keyboard is on.
                    o.body.menu_here()
                } else if let Some((k, mods)) = panel::typed(m, wp) {
                    o.body.key(k, mods, now)
                } else if m == WM_SYSKEYDOWN {
                    return DefWindowProcW(h, m, wp, lp);
                } else {
                    Go::Stay
                };
                // Alt+arrows are ours; Alt+F4 and the others stay Windows'.
                if m == WM_SYSKEYDOWN && g == Go::Stay {
                    return DefWindowProcW(h, m, wp, lp);
                }
                o.act(g);
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_XBUTTONUP | WM_MOUSELEAVE => {
                if m == WM_MOUSEMOVE && !o.inside {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                }
                o.mouse(m, wp, x, y, 0.0);
                if m == WM_XBUTTONUP {
                    return 1;
                }
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT { x, y };
                ScreenToClient(h, &mut p);
                o.mouse(m, wp, p.x, p.y, (wp >> 16) as i16 as f32 / 120.0);
            }
            WM_SETFOCUS | WM_KILLFOCUS => o.dirty = true,
            WM_TIMER => match wp {
                T_CARET => o.dirty |= o.body.blinks() && GetFocus() == h,
                T_TIP => {
                    KillTimer(h, T_TIP);
                    (o.tip, o.dirty) = (o.hot, true);
                }
                T_CHANGED => {
                    KillTimer(h, T_CHANGED);
                    let path = String::from(o.body.path());
                    for g in o.body.changed(&path) {
                        o.act(Go::Files(g));
                    }
                }
                _ => frame(),
            },
            WM_CLOSE => _ = DestroyWindow(h),
            WM_DESTROY => {
                if !o.stop.is_null() {
                    SetEvent(o.stop);
                }
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}
