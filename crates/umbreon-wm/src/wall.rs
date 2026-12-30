//! The wallpaper of each monitor, and the colours of everything: what the wallpaper panel asks for is done here.
//!
//! Folders are read, pictures made and files fetched aside. Nothing runs while the panel is closed.
use crate::later::Lock;
use crate::{bar, keep, later, lights, options, over, panel, pic, sys, web};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::zeroed;
use core::ptr::{null, null_mut};
use umbreon_ui::canvas::Picture;
use umbreon_ui::prefs::{self, S};
use umbreon_ui::search::{hash, lower};
use umbreon_ui::style::Palette;
use umbreon_ui::theme::taken::Shrink;
use umbreon_ui::theme::{self, Mode, Source, Theme};
use umbreon_ui::ui::Pic;
use umbreon_ui::wall::{Ask, Entry, Kept, Wall, same, shape};
use umbreon_win::{clock, screen};
use strip_core::Rect;
use windows::Win32::Foundation::COLORREF;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::{DESKTOP_WALLPAPER_POSITION, DesktopWallpaper, IDesktopWallpaper};
use windows::core::PCWSTR;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree as free, CoUninitialize};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath, SHQueryUserNotificationState};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const KEPT: &str = "wall.txt";
/// The colours of last time: there from the first picture on. After them, what they were taken from.
const LOOK: &str = "look.txt";
const SITE: &str = "api.noctalia.dev";
/// How the panel's ways to fill a screen are called in Windows.
const FILLS: [i32; 6] = [0, 4, 3, 2, 1, 5];

/// The list and the palettes shared by people, on this computer.
fn catalogue_at() -> Vec<u16> {
    sys::local_in("palettes", "all.json")
}

// ---- the colours ----

/// Counts what was asked, so that only the last answer counts.
static mut TURN: u32 = 0;
/// Whether Windows was last told light.
static mut LIGHT: bool = false;

/// What was kept, and the colours to begin with.
pub fn start(w: &mut Wall) -> Option<Palette> {
    if let Some(t) = sys::read(&sys::local(KEPT)) {
        w.kept = Kept::restore(&t);
    }
    w.day = crate::day::is();
    unsafe { LIGHT = w.kept.now().mode.light(w.day) };
    let t = sys::read(&sys::local(LOOK))?;
    let v: Vec<u32> = t.split_whitespace().filter_map(|c| u32::from_str_radix(c, 16).ok()).collect();
    Some(Palette::from_all(v.try_into().ok()?))
}

/// The colours last kept, for a process of its own such as the explorer.
pub fn kept_look() -> Option<Palette> {
    let t = sys::read(&sys::local(LOOK))?;
    let v: Vec<u32> = t.split_whitespace().filter_map(|c| u32::from_str_radix(c, 16).ok()).collect();
    Some(Palette::from_all(v.try_into().ok()?))
}

/// Once the rest has started: the wallpaper may have changed while this program was not there.
pub fn settle() {
    if panel::wall().kept.now().source == Source::Wallpaper {
        colours(false);
    }
}

/// Another theme, from the settings window.
pub fn retheme(by_hand: bool, f: impl FnOnce(&mut Theme)) {
    let w = panel::wall();
    f(&mut w.kept.theme);
    w.changed = true;
    save(w);
    colours(by_hand);
    panel::redraw();
}

/// Another way to fill the screens, by number.
pub fn fill(how: usize) {
    let w = panel::wall();
    (w.kept.fill, w.changed) = (how, true);
    ask(Ask::Fill);
}

/// Day became night, or the other way round.
pub fn turned() {
    colours(false);
    panel::redraw();
}

/// Whether the apps of Windows are light.
pub fn is_light() -> bool {
    unsafe { LIGHT }
}

/// What is chosen about colours besides the theme is something else. `apps`: Windows' own follow from now on.
pub fn settled(apps: bool) {
    colours(false);
    if apps {
        let light = unsafe { LIGHT };
        later::run(move || windows_too(light), |_| {});
    }
}

fn save(w: &mut Wall) {
    if core::mem::take(&mut w.changed) {
        sys::write(&sys::local(KEPT), &w.kept.save());
    }
}

/// Finds the colours chosen, and dresses everything with them. `by_hand`: light or dark was just chosen.
fn colours(by_hand: bool) {
    let w = panel::wall();
    let t = w.kept.now();
    w.day = crate::day::is();
    let light = t.mode.light(w.day);
    let (turn, told) = unsafe {
        TURN += 1;
        let was = core::mem::replace(&mut *(&raw mut LIGHT), light);
        (TURN, was == light && !by_hand)
    };
    let md5 = w.community.iter().find(|l| l.name == t.name()).map(|l| l.md5.clone());
    let kept = (t.source == Source::Wallpaper).then(|| w.kept.clone());
    let (asked, last) = (t.clone(), w.kept.last.clone());
    // Ours may have been told to stay as they are.
    let apps = light;
    let light = [light, false, true][prefs::pick(S::ShellMode).min(2)];
    let stark = prefs::on(S::Contrast);
    let pure = !light && (stark || prefs::on(S::PureBlack));
    bar::more();
    later::run(
        move || {
            let (p, from) = match kept {
                Some(k) => taken(&t, light, pure as u64 | (stark as u64) << 1, &k),
                None => look(&t, light, md5).map(|p| (p, String::new())),
            }?;
            let p = if pure { theme::black(&p) } else { p };
            Some((if stark { p.stark(light) } else { p }, from))
        },
        move |p| {
            // Windows says that the wallpaper changed after we changed it: that asks for the same colours again.
            let k = &panel::wall().kept;
            if turn != unsafe { TURN } && (k.now() != asked || k.last != last) {
                return;
            }
            let Some((p, from)) = p else { return };
            panel::dress(&p);
            let v: Vec<String> = p.all().iter().map(|c| format!("{c:06x}")).collect();
            sys::write(&sys::local(LOOK), &format!("{}{from}", v.join(" ")));
            crate::explore::recolour();
            ground();
        },
    );
    if !told && prefs::on(S::SyncApps) {
        // Last: it waits for programs that may be slow to answer.
        later::run(move || windows_too(apps), |_| {});
    }
}

/// What is around a wallpaper that does not fill the screen, if someone chose it.
pub fn ground() {
    if let Some(c) = panel::colours().chosen(S::WallInk) {
        let c = COLORREF((c >> 16 & 0xFF) | c & 0xFF00 | (c & 0xFF) << 16);
        later::run(
            move || {
                with(|d| unsafe {
                    if d.GetBackgroundColor()? != c {
                        d.SetBackgroundColor(c)?;
                    }
                    Ok(())
                })
            },
            |_| {},
        );
    }
}

/// The colours of the wallpaper, and what they were taken from. Slow. None: those of now are these.
fn taken(t: &Theme, light: bool, more: u64, kept: &Kept) -> Option<(Palette, String)> {
    let v = shown();
    // The one chosen last, if it is still there; else that of the main screen.
    let last = v.iter().find(|s| same(&chosen(&s.1, kept), &kept.last)).or(v.iter().find(|s| (s.0.l, s.0.t) == (0, 0))).or(v.first());
    let file = last.map(|s| sys::wide(&s.1));
    let made = file.and_then(|f| {
        let n = f.iter().map(|c| *c as u64).chain([pic::written(&f)?, hash(t.name()) as u64, light as u64 | more << 1]).fold(0xCBF2_9CE4_8422_2325, |h: u64, c| (h ^ c).wrapping_mul(0x100_0000_01B3));
        let from = format!(" ={n:x}");
        if sys::read(&sys::local(LOOK)).is_some_and(|l| l.ends_with(&from)) {
            return Some(None);
        }
        let small = pic::rows(&f, |w, h| Shrink::new(w, h, t.name()), Shrink::row)?;
        Some(Some((theme::taken::palette(&small.done(), t.name(), light), from)))
    });
    // Without a picture there are still Noctalia's own.
    made.unwrap_or_else(|| Some((theme::builtin(&t.names[0], light), String::new())))
}

/// Slow. None: they could not be had, and those of now stay.
fn look(t: &Theme, light: bool, md5: Option<String>) -> Option<Palette> {
    match t.source {
        Source::Builtin => Some(theme::builtin(t.name(), light)),
        Source::Community => {
            // A palette that was corrected has another sum, and another file.
            let sum: String = md5.unwrap_or_default().chars().filter(char::is_ascii_hexdigit).take(32).collect();
            let file = sys::local_in("palettes", &format!("{:08x}-{sum}.json", hash(t.name())));
            if let Some(p) = sys::read(&file).and_then(|f| theme::palette(&f, light)) {
                return Some(p);
            }
            if let Some(b) = web::get(SITE, &format!("/palette/{}?version=2", web::escaped(t.name()))) {
                let f = String::from_utf8_lossy(&b);
                if let Some(p) = theme::palette(&f, light) {
                    sys::write(&file, &f);
                    return Some(p);
                }
                note!("unreadable palette {}\r\n", t.name());
            }
            (t.name() == theme::FIRST).then(|| umbreon_ui::style::TOKYO_NIGHT_MOON.derive())
        }
        // See `taken`.
        Source::Wallpaper => None,
    }
}

/// Windows and its programs go light or dark with the rest.
fn windows_too(light: bool) {
    let key = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
    let v = light as u32;
    let mut told = true;
    for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
        if sys::registry_number(HKEY_CURRENT_USER, key, name) != Some(v) {
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, sys::wide(key).as_ptr(), sys::wide(name).as_ptr(), REG_DWORD, (&raw const v).cast(), 4) };
            told = false;
        }
    }
    if !told {
        let what = sys::wide("ImmersiveColorSet");
        unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, what.as_ptr() as LPARAM, SMTO_ABORTIFHUNG, 200, null_mut()) };
    }
}

/// Fetched more than a day ago, or never.
fn old(file: &[u16]) -> bool {
    pic::written(file).is_none_or(|t| unsafe {
        let mut now = zeroed();
        windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime(&mut now);
        ((now.dwHighDateTime as u64) << 32 | now.dwLowDateTime as u64).saturating_sub(t) > 86_400 * 10_000_000
    })
}

/// What people share: what is known of it, then what is new.
pub fn catalogue() {
    fn take(t: Option<String>) -> bool {
        let l = t.map(|t| theme::catalogue(&t)).unwrap_or_default();
        let any = !l.is_empty();
        if any && (panel::choosing() || options::is_open()) {
            panel::wall().community = l;
            panel::redraw();
            options::known();
        }
        any
    }
    later::run(
        || {
            (sys::read(&catalogue_at()), old(&catalogue_at()))
        },
        |(t, old)| {
            if !take(t) || old {
                fetch();
            }
        },
    );
    fn fetch() {
        aside(|| {
            let Some(b) = web::get(SITE, "/palettes?version=2") else { return };
            let t = String::from_utf8_lossy(&b).into_owned();
            if theme::catalogue(&t).is_empty() {
                return;
            }
            sys::write(&catalogue_at(), &t);
            later::here(move || _ = take(Some(t)));
        });
    }
}

/// The settings window is closed: the list goes unless the panel shows it.
pub fn uncatalogue() {
    if !panel::choosing() {
        panel::wall().community = Vec::new();
    }
}

// ---- threads of their own ----

/// For what may take seconds, and must not hold up the other slow things.
pub fn aside(f: fn()) {
    unsafe extern "system" fn run(p: *mut core::ffi::c_void) -> u32 {
        unsafe {
            CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
            core::mem::transmute::<*mut core::ffi::c_void, fn()>(p)();
            CoUninitialize();
        }
        0
    }
    unsafe {
        let t = CreateThread(null(), 0, Some(run), f as *mut core::ffi::c_void, 0, null_mut());
        if !t.is_null() {
            SetThreadPriority(t, THREAD_PRIORITY_BELOW_NORMAL);
            CloseHandle(t);
        }
    }
}

/// For whom, from which file, how large. Without a height: the whole picture in a square.
type Job = (Pic, String, i32, i32);

#[derive(Default)]
struct Work {
    /// Pictures to make, the next one first.
    jobs: Vec<Job>,
    /// Asked for since the panel opened: those that could not be made are not asked for again.
    asked: Vec<Pic>,
    threads: usize,
}

static WORK: Lock<Work> = Lock::new(Work { jobs: Vec::new(), asked: Vec::new(), threads: 0 });
const THREADS: usize = 4;

/// After each drawing: the pictures that were missing are made, those no longer in sight are not.
pub fn want(w: &Wall) {
    if w.wanted.is_empty() {
        return;
    }
    WORK.with(|k| {
        let Work { jobs, asked, .. } = k;
        jobs.retain(|j| {
            let near = matches!(j.0, Pic::Tile(n) if w.near.contains(&n));
            if !near {
                asked.retain(|a| *a != j.0);
            }
            near
        });
        for (n, path, wide) in &w.wanted {
            if !asked.contains(&Pic::Tile(*n)) {
                asked.push(Pic::Tile(*n));
                jobs.push((Pic::Tile(*n), path.clone(), *wide, shape(*wide).1));
            }
        }
    });
    work();
}

/// The same for the copied pictures that are missing: which, how wide, how high.
pub fn copied(wanted: &[(Pic, i32, i32)]) {
    if wanted.is_empty() {
        return;
    }
    WORK.with(|k| {
        let Work { jobs, asked, .. } = k;
        jobs.retain(|j| {
            let near = wanted.iter().any(|w| w.0 == j.0);
            if !near {
                asked.retain(|a| *a != j.0);
            }
            near
        });
        for (p, w, h) in wanted {
            if !asked.contains(p) {
                asked.push(*p);
                // The large one is what one looks at.
                let at = if matches!(p, Pic::Clipped(_)) { 0 } else { jobs.len() };
                jobs.insert(at, (*p, String::new(), *w, *h));
            }
        }
    });
    work();
}

fn work() {
    let more = WORK.with(|k| {
        let more = k.jobs.len().min(THREADS).saturating_sub(k.threads);
        k.threads += more;
        more
    });
    (0..more).for_each(|_| aside(tiles));
}

/// Whatever was still to be made is not wanted any more.
pub fn forget() {
    WORK.with(|k| (k.jobs, k.asked) = Default::default());
    unsafe { FILES = Vec::new() };
}

fn tiles() {
    loop {
        let job = WORK.with(|k| {
            if k.jobs.is_empty() {
                k.threads -= 1;
                return None;
            }
            Some(k.jobs.remove(0))
        });
        let Some((id, path, w, h)) = job else { return };
        let p = match id {
            Pic::Clip(n) | Pic::Clipped(n) => crate::clip::picture(n, w, h),
            _ => tile(&path, w, h),
        };
        if let Some(p) = p {
            later::here(move || {
                panel::made(id, w, Some(p));
                // It may have to be made again, if it is forgotten once out of sight.
                WORK.with(|k| k.asked.retain(|a| *a != id));
            });
        }
    }
}

/// A picture as small as it is shown, from the last time if there was one.
fn tile(path: &str, w: i32, h: i32) -> Option<Picture> {
    let file = sys::wide(path);
    // Files kept elsewhere come when they are opened: not for this.
    if unsafe { GetFileAttributesW(file.as_ptr()) } & FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS != 0 {
        return None;
    }
    let name = file.iter().map(|c| *c as u64).chain([pic::written(&file)?, w as u64, h as u64]).fold(0xCBF2_9CE4_8422_2325, |h: u64, c| (h ^ c).wrapping_mul(0x100_0000_01B3));
    let small = sys::local_in("thumbs", &format!("{name:016x}.png"));
    let make = |f: &[u16]| if h > 0 { pic::cover(pic::From::File(f), w, h) } else { pic::within(f, w, w) };
    if let Some(p) = make(&small) {
        return Some(p);
    }
    let p = make(&file)?;
    pic::save(&small, &p);
    Some(p)
}

/// Not more than a few hundred of them stay on the disk.
fn tidy() {
    let mut v: Vec<(u64, Vec<u16>)> = Vec::new();
    let dir = sys::narrow(&sys::local_in("thumbs", ""));
    each(&dir, |d, name| v.push((time(&d.ftLastWriteTime), sys::wide(&format!("{dir}{name}")))));
    if v.len() > 600 {
        v.sort_unstable();
        v[..v.len() - 400].iter().for_each(|f| _ = unsafe { DeleteFileW(f.1.as_ptr()) });
    }
}

// ---- folders ----

fn time(t: &FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}

fn each(dir: &str, mut f: impl FnMut(&WIN32_FIND_DATAW, String)) {
    unsafe {
        let mut d: WIN32_FIND_DATAW = zeroed();
        let what = sys::wide(&format!("{}\\*", dir.trim_end_matches('\\')));
        let h = FindFirstFileExW(what.as_ptr(), FindExInfoBasic, (&raw mut d).cast(), FindExSearchNameMatch, null(), FIND_FIRST_EX_LARGE_FETCH);
        if h == INVALID_HANDLE_VALUE {
            return;
        }
        loop {
            let name = sys::narrow(&d.cFileName);
            if name != "." && name != ".." {
                f(&d, name);
            }
            if FindNextFileW(h, &mut d) == 0 {
                break;
            }
        }
        FindClose(h);
    }
}

fn is_picture(name: &str) -> bool {
    let end = name.rsplit_once('.').map_or("", |n| n.1);
    ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff", "jxl", "avif", "heic"].iter().any(|k| end.eq_ignore_ascii_case(k))
}

/// What a folder holds; `flat`: and those in it, but no folders.
fn list(dir: &str, flat: bool, deep: u32, out: &mut Vec<Entry>) {
    let mut inside = Vec::new();
    each(dir, |d, name| {
        // Links may lead back here.
        let link = d.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 && matches!(d.dwReserved0, 0xA000_0003 | 0xA000_000C);
        let folder = d.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
        if name.starts_with('.') || d.dwFileAttributes & FILE_ATTRIBUTE_HIDDEN != 0 || out.len() > 20_000 || (link && folder && flat) {
            return;
        }
        let path = format!("{}\\{name}", dir.trim_end_matches('\\'));
        if folder && flat {
            inside.push(path);
        } else if folder || is_picture(&name) {
            out.push(Entry { path, name, folder, when: time(&d.ftLastWriteTime), missing: false });
        }
    });
    if deep > 0 {
        inside.iter().for_each(|d| list(d, flat, deep - 1, out));
    }
}

/// Where the wallpapers are, if someone said so. The thread that draws asks, the slow one calls `or_pictures`.
fn chosen_folder() -> String {
    // Each half of the day may have its own.
    let own = prefs::text(if is_light() { S::WallLight } else { S::WallDark });
    if own.is_empty() { prefs::text(S::WallFolder) } else { own }.into()
}

fn or_pictures(dir: String) -> String {
    if dir.is_empty() { pictures() } else { dir }
}

/// The user's folder of pictures.
pub fn pictures() -> String {
    unsafe {
        let mut p = null_mut();
        let ok = SHGetKnownFolderPath(&FOLDERID_Pictures, 0, null_mut(), &mut p) >= 0;
        let s = if ok { PCWSTR(p).to_string().unwrap_or_default() } else { String::new() };
        free(p.cast());
        s
    }
}

fn relist() {
    let w = panel::wall();
    let (dir, flat): (String, bool) = (w.folder().into(), w.kept.flat);
    let stars: Vec<String> = w.kept.stars.iter().map(|s| s.path.clone()).collect();
    let (asked, home) = (dir.clone(), chosen_folder());
    later::run(
        move || {
            let mut v = Vec::new();
            list(&if dir.is_empty() { or_pictures(home) } else { dir }, flat, 8, &mut v);
            let gone = |p: &String| !p.starts_with("color:") && unsafe { GetFileAttributesW(sys::wide(p).as_ptr()) } == INVALID_FILE_ATTRIBUTES;
            (v, stars.into_iter().filter(gone).collect::<Vec<_>>())
        },
        move |(v, gone)| {
            let w = panel::wall();
            if panel::choosing() && w.folder() == asked && w.kept.flat == flat {
                w.fill(v, gone);
                panel::redraw();
            }
        },
    );
}

/// Those the launcher shows.
static mut FILES: Vec<String> = Vec::new();

/// Every picture in the folder of pictures and those in it, by name.
pub fn files() {
    static ON: Lock<bool> = Lock::new(false);
    if ON.with(|o| core::mem::replace(o, true)) {
        return;
    }
    let home = chosen_folder();
    later::run(
        move || {
            let mut v = Vec::new();
            list(&or_pictures(home), true, 8, &mut v);
            let mut v: Vec<(String, String)> = v.into_iter().map(|e| (lower(&e.name), e.path)).collect();
            v.sort_unstable();
            v.into_iter().map(|e| e.1).collect::<Vec<_>>()
        },
        |v| {
            // None at all: not asked for again until the next time.
            ON.with(|o| *o = v.is_empty());
            unsafe { FILES = v.clone() };
            panel::files(v);
        },
    );
}

/// The picture of one of them, for a row of the launcher.
pub fn file(n: u32, size: i32) {
    let Some(p) = (unsafe { (&*(&raw const FILES)).get(n as usize) }) else { return };
    WORK.with(|k| k.jobs.insert(0, (Pic::File(n), p.clone(), size, 0)));
    work();
}

// ---- the screens ----

fn with(f: impl FnOnce(&IDesktopWallpaper) -> windows::core::Result<()>) -> bool {
    match unsafe { CoCreateInstance::<_, IDesktopWallpaper>(&DesktopWallpaper, None, CLSCTX_ALL) }.and_then(|d| f(&d)) {
        Ok(()) => true,
        Err(e) => {
            note!("wallpaper: {:08x}\r\n", e.code().0);
            false
        }
    }
}

/// Calls `f` with each monitor there is: the name Windows gives it here, and its place.
fn monitors(d: &IDesktopWallpaper, mut f: impl FnMut(PCWSTR, Rect)) {
    unsafe {
        for i in 0..d.GetMonitorDevicePathCount().unwrap_or(0) {
            let Ok(id) = d.GetMonitorDevicePathAt(i) else { continue };
            if let Ok(r) = d.GetMonitorRECT(PCWSTR(id.0)) {
                f(PCWSTR(id.0), Rect::new(r.left, r.top, r.right, r.bottom));
            }
            CoTaskMemFree(Some(id.0.cast()));
        }
    }
}

/// What was just put, where (None: everywhere) and when: Windows only does it half a second after it was asked, and goes on
/// naming the one before until then.
static JUST: Lock<Vec<(Option<Rect>, String, i64)>> = Lock::new(Vec::new());

/// The file each monitor shows. Slow.
pub fn shown() -> Vec<(Rect, String)> {
    let mut v = Vec::new();
    with(|d| {
        monitors(d, |id, r| unsafe {
            if let Ok(f) = d.GetWallpaper(id) {
                v.push((r, f.to_string().unwrap_or_default()));
                CoTaskMemFree(Some(f.0.cast()));
            }
        });
        Ok(())
    });
    JUST.with(|j| {
        j.retain(|j| clock::micros() - j.2 < 3_000_000);
        for (place, file, _) in j.iter() {
            v.iter_mut().filter(|s| place.is_none_or(|p| (p.l, p.t) == (s.0.l, s.0.t))).for_each(|s| s.1 = file.clone());
        }
    });
    v.retain(|s| !s.1.is_empty());
    v
}

/// A colour is a small picture, and so is what Windows cannot show by itself.
fn file_of(path: &str) -> Option<String> {
    if let Some(c) = path.strip_prefix("color:").and_then(theme::hex) {
        let f = sys::local_in("walls", &format!("colour-{c:06X}.png"));
        let p = Picture { w: 64, h: 64, px: alloc::vec![0xFF00_0000 | c; 64 * 64] };
        return pic::save(&f, &p).then(|| sys::narrow(&f));
    }
    let end = path.rsplit_once('.').map_or("", |n| n.1);
    if ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff"].iter().any(|k| end.eq_ignore_ascii_case(k)) {
        return Some(path.into());
    }
    let (from, to) = (sys::wide(path), sys::local_in("walls", &format!("{:08x}.png", hash(path))));
    if pic::written(&to) < pic::written(&from) {
        let (w, h) = pic::size(&from).ok()?;
        let p = pic::cover(pic::From::File(&from), w as i32, h as i32)?;
        if !pic::save(&to, &p) {
            return None;
        }
    }
    Some(sys::narrow(&to))
}

/// The other way round: what was chosen, from what Windows shows.
fn chosen(file: &str, kept: &Kept) -> String {
    let name = file.rsplit('\\').next().unwrap_or(file);
    if let Some(c) = name.strip_prefix("colour-").and_then(|n| n.strip_suffix(".png")) {
        return format!("color:#{c}");
    }
    let from = [&kept.all, &kept.last].into_iter().chain(kept.stars.iter().map(|s| &s.path)).find(|p| name == format!("{:08x}.png", hash(p)));
    from.cloned().unwrap_or(file.into())
}

/// The panel opens.
pub fn open() {
    let m = screen::read();
    let w = panel::wall();
    w.monitors = lights::names(&m.dev[..m.n]);
    w.current.resize(m.n, String::new());
    w.ready = false;
    crate::later::stuck();
    current();
    relist();
    catalogue();
}

/// What the screens show now, put by this program or not.
fn current() {
    let m = screen::read();
    let places: Vec<Rect> = m.rect[..m.n].to_vec();
    later::run(shown, move |v| {
        let w = panel::wall();
        w.current = places.iter().map(|p| v.iter().find(|s| (s.0.l, s.0.t) == (p.l, p.t)).map_or(String::new(), |s| chosen(&s.1, &w.kept))).collect();
        let first = w.current.first().cloned().unwrap_or_default();
        if !first.is_empty() && !same(&first, &w.kept.all) && w.current.iter().all(|c| same(c, &first)) {
            w.kept.all = first.clone();
            w.changed = true;
        }
        // Put by someone else: what was put last from here is nowhere any more.
        if !first.is_empty() && !w.kept.last.is_empty() && !w.current.iter().any(|c| same(c, &w.kept.last)) {
            w.kept.last = first;
            w.changed = true;
            // A favourite may bring its own colours.
            colours(false);
        }
        save(w);
        panel::redraw();
    });
}

/// It is gone.
pub fn closed(w: &mut Wall) {
    save(w);
    (w.listed, w.near, w.wanted) = Default::default();
    if !options::is_open() {
        w.community = Vec::new();
    }
    w.refresh();
    aside(tidy);
}

pub fn ask(a: Ask) {
    let w = panel::wall();
    save(w);
    match a {
        Ask::List => {
            WORK.with(|k| k.asked.retain(|a| k.jobs.iter().any(|j| j.0 == *a)));
            relist();
        }
        Ask::Put(path) => put(path, w.monitor()),
        Ask::Fill => {
            let how = FILLS[w.kept.fill];
            later::run(move || with(|d| unsafe { d.SetPosition(DESKTOP_WALLPAPER_POSITION(how)) }), |_| over::prepare());
        }
        Ask::Look(by_hand) => colours(by_hand),
    }
    keep::follow();
}

/// Noctalia's commands: `color-scheme-set wallpaper m3-content`, `theme-mode-set light`, `theme-mode-toggle`,
/// `wallpaper-set FILE`, `wallpaper-random`, `wallpaper-next`, `wallpaper-previous`.
pub fn command(what: &str, rest: &str) {
    let w = panel::wall();
    let last = if w.kept.last.is_empty() { &w.kept.all } else { &w.kept.last }.clone();
    match what {
        "wallpaper-set" if !rest.is_empty() => return everywhere(rest.into()),
        "wallpaper-random" | "wallpaper-next" | "wallpaper-previous" => return another(what, last),
        "color-scheme-set" => {
            let (source, name) = rest.split_once(' ').unwrap_or((rest, ""));
            let Some(s) = Source::named(source).filter(|_| !name.is_empty()) else { return };
            (w.kept.theme.source, w.kept.theme.names[s as usize]) = (s, name.trim().into());
        }
        _ => {
            let light = unsafe { LIGHT };
            let Some(m) = (if what == "theme-mode-toggle" { Some(if light { Mode::Dark } else { Mode::Light }) } else { Mode::named(rest) }) else { return };
            // A favourite that brings its own keeps the last word.
            match w.kept.stars.iter_mut().find(|s| s.mode.is_some() && same(&s.path, &last)) {
                Some(s) => s.mode = Some(m),
                None => w.kept.theme.mode = m,
            }
        }
    }
    w.changed = true;
    save(w);
    colours(what != "color-scheme-set");
    keep::follow();
    panel::redraw();
}

/// Another picture of the folder of pictures, by name or by chance.
fn another(what: &str, last: String) {
    let by = match what {
        "wallpaper-next" => 1,
        "wallpaper-previous" => -1,
        _ => 0,
    };
    let (home, deep) = (chosen_folder(), prefs::on(S::RotateDeep));
    later::run(
        move || {
            let mut v = Vec::new();
            list(&or_pictures(home), deep, 8, &mut v);
            v.retain(|e| !e.folder);
            v.sort_by_cached_key(|e| lower(&e.name));
            let here = v.iter().position(|e| same(&e.path, &last));
            let n = v.len() as i64;
            if n < 2 {
                return None;
            }
            let to = if by == 0 { by_chance(&v, here) } else { here.map_or(0, |h| (h as i64 + by).rem_euclid(n)) as usize };
            Some(v.swap_remove(to).path)
        },
        |p| {
            if let Some(p) = p {
                everywhere(p);
            }
        },
    );
}

/// Any of those that were not shown since all of them were.
fn by_chance(v: &[Entry], here: Option<usize>) -> usize {
    let file = sys::local("seen.txt");
    let mut seen: Vec<u32> = sys::read(&file).unwrap_or_default().split_whitespace().filter_map(|n| u32::from_str_radix(n, 16).ok()).collect();
    let names: Vec<u32> = v.iter().map(|e| hash(&e.path)).collect();
    seen.retain(|s| names.contains(s));
    let left = |seen: &[u32]| (0..v.len()).filter(|i| Some(*i) != here && !seen.contains(&names[*i])).collect::<Vec<_>>();
    let mut free = left(&seen);
    if free.is_empty() {
        seen.clear();
        free = left(&seen);
    }
    let to = free[(clock::micros() / 7) as usize % free.len()];
    seen.extend(here.map(|h| names[h]).filter(|n| !seen.contains(n)));
    seen.push(names[to]);
    let t: Vec<String> = seen.iter().map(|s| format!("{s:x}")).collect();
    sys::write(&file, &t.join(" "));
    to
}

/// How often the wallpaper changes by itself, in seconds; zero: never. What was asked last.
static mut EVERY: u32 = 0;

/// What is chosen about it may be something else. As in Noctalia, there is another one as soon as it is switched on.
pub fn rotation() {
    let every = if prefs::on(S::Rotate) { prefs::num(S::RotateEvery) as u32 } else { 0 };
    let was = unsafe { core::mem::replace(&mut *(&raw mut EVERY), every) };
    if every == was {
        return;
    }
    if every == 0 {
        unsafe { KillTimer(bar::me(), bar::T_ROTATE) };
        return;
    }
    unsafe { SetTimer(bar::me(), bar::T_ROTATE, every.saturating_mul(1000), None) };
    if was == 0 {
        rotate();
    }
}

/// Its time has come. While something fills the screen it may have to wait: asked again soon.
pub fn rotate() {
    let every = unsafe { EVERY };
    let mut state = 0;
    // 2 and 3: a program that fills the screen, a game.
    let full = prefs::on(S::RotatePause) && unsafe { SHQueryUserNotificationState(&mut state) } >= 0 && matches!(state, 2 | 3);
    unsafe { SetTimer(bar::me(), bar::T_ROTATE, if full { 5000 } else { every.saturating_mul(1000) }, None) };
    if !full {
        let k = &panel::wall().kept;
        another(if prefs::pick(S::RotateOrder) == 0 { "wallpaper-random" } else { "wallpaper-next" }, if k.last.is_empty() { k.all.clone() } else { k.last.clone() });
    }
}

// ---- money ----

/// The launcher opens: the rates of the day are fetched if those known are older, unless someone does not want that.
pub fn rates() {
    static mut ASKED: i64 = 0;
    let now = clock::micros();
    if !prefs::on(S::Rates) || unsafe { ASKED != 0 && now - ASKED < 3_600_000_000 } {
        return;
    }
    unsafe { ASKED = now };
    aside(|| {
        let file = sys::local("rates.xml");
        let known = sys::read(&file);
        let fresh = !old(&file);
        let give = |t: String| later::here(move || _ = umbreon_ui::calc::rates(&t));
        if let Some(t) = known {
            give(t);
        }
        if fresh {
            return;
        }
        // The bank that sets them: nothing about who asks goes with it.
        if let Some(b) = web::get("www.ecb.europa.eu", "/stats/eurofxref/eurofxref-daily.xml") {
            let t = String::from_utf8_lossy(&b).into_owned();
            if t.contains("<Cube currency=") {
                sys::write(&file, &t);
                give(t);
            }
        }
    });
}

/// From the launcher.
pub fn everywhere(path: String) {
    let w = panel::wall();
    (w.kept.all, w.kept.last, w.changed) = (path.clone(), path.clone(), true);
    save(w);
    put(path, None);
}

fn put(path: String, monitor: Option<usize>) {
    let m = screen::read();
    let place = monitor.filter(|i| *i < m.n).map(|i| m.rect[i]);
    let how = FILLS[panel::wall().kept.fill];
    later::run(
        move || {
            let Some(file) = file_of(&path) else {
                note!("unreadable picture: {path}\r\n");
                return;
            };
            let name = sys::wide(&file);
            let ok = with(|d| unsafe {
                d.SetPosition(DESKTOP_WALLPAPER_POSITION(how))?;
                let f = PCWSTR(name.as_ptr());
                let Some(p) = place else { return d.SetWallpaper(PCWSTR::null(), f) };
                let mut r = Ok(());
                monitors(d, |id, at| {
                    if (at.l, at.t) == (p.l, p.t) {
                        r = d.SetWallpaper(id, f);
                    }
                });
                r
            });
            if ok {
                JUST.with(|j| j.push((place, file, clock::micros())));
            }
        },
        |_| {
            panel::forget(Pic::Wallpaper);
            over::prepare();
        },
    );
    colours(false);
}

/// Windows says that the wallpaper is another one, whoever changed it.
pub fn changed() {
    settle();
    over::prepare();
    panel::forget(Pic::Wallpaper);
    current();
}
