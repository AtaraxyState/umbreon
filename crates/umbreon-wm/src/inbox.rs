//! Notifications of every program. Windows keeps them in a small database and says when their number changes: we read what is
//! new, show it our way, and Windows stays quiet meanwhile.
use crate::sys::late;
use crate::sound::{self, Sound};
use crate::{apps, bar, center, later, panel, pic, quick, sys, toasts};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, Ordering::*};
use umbreon_ui::canvas::Picture;
use umbreon_ui::control::Note;
use umbreon_ui::prefs::{self, S};
use umbreon_ui::ui::Pic;
use umbreon_ui::xml::{self, Letter, Press};
use windows::UI::Notifications::Management::UserNotificationListener as Listener;
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;

/// How many notifications there are. Windows signals it each time one comes or goes.
const COUNT: u64 = 0x0D83_063E_A3B8_D035;
/// More would be of no use.
const MOST: usize = 200;

/// One as Windows keeps it.
struct Row {
    id: u32,
    app: String,
    /// A new one with the same takes its place.
    tag: String,
    when: u64,
    letter: Letter,
    small: Option<Picture>,
}

struct Got {
    row: Row,
    name: String,
    logo: Option<Picture>,
    seen: bool,
}

/// Ours have numbers from here on, which Windows never reaches.
const OURS: u32 = 1 << 31;
/// What our own do when answered: by number, the place of the button, 0 when clicked itself.
type Does = Box<dyn Fn(usize)>;
static mut DOES: Vec<(u32, Does)> = Vec::new();

/// The latest first.
static mut BOX: Vec<Got> = Vec::new();
/// Those of before we started were read.
static mut STARTED: bool = false;
/// Someone will look soon.
static WAITS: AtomicBool = AtomicBool::new(false);

fn all() -> &'static mut Vec<Got> {
    unsafe { &mut *(&raw mut BOX) }
}

// ---- Windows' side ----

unsafe extern "system" fn signalled(_: u64, _: u32, _: *const c_void, _: *const c_void, _: *const c_void, _: u32) -> i32 {
    if !WAITS.swap(true, AcqRel) {
        later::here(look);
    }
    0
}

pub fn start() {
    type Subscribe = unsafe extern "system" fn(*mut *mut c_void, u64, u32, unsafe extern "system" fn(u64, u32, *const c_void, *const c_void, *const c_void, u32) -> i32, *const c_void, *const c_void, u32, u32) -> i32;
    let mut s = null_mut();
    let e = late!("ntdll.dll", "RtlSubscribeWnfStateChangeNotification", Subscribe).map_or(-1, |f| unsafe { f(&mut s, COUNT, 0, signalled, null_mut(), null_mut(), 0, 0) });
    if e < 0 {
        note!("notifications: no signal, code {e:#x}\r\n");
        look();
    }
}

/// Reads what is new.
fn look() {
    let known: Vec<u32> = all().iter().map(|g| g.row.id).collect();
    let k = panel::largest();
    later::run(
        move || {
            WAITS.store(false, Release);
            read(&known, k)
        },
        |r| {
            if let Some((ids, rows)) = r {
                arrived(&ids, rows);
            }
        },
    );
}

/// The numbers of all, and those that are not known yet.
fn read(known: &[u32], k: f32) -> Option<(Vec<u32>, Vec<Row>)> {
    type P = *mut c_void;
    macro_rules! f {
        ($n:literal, fn$($t:tt)*) => {
            late!("winsqlite3.dll", $n, unsafe extern "system" fn$($t)*)?
        };
    }
    let open = f!("sqlite3_open_v2", fn(*const u8, *mut P, i32, *const u8) -> i32);
    let close = f!("sqlite3_close", fn(P) -> i32);
    let patience = f!("sqlite3_busy_timeout", fn(P, i32) -> i32);
    let prepare = f!("sqlite3_prepare_v2", fn(P, *const u8, i32, *mut P, *mut *const u8) -> i32);
    let step = f!("sqlite3_step", fn(P) -> i32);
    let done = f!("sqlite3_finalize", fn(P) -> i32);
    let number = f!("sqlite3_column_int64", fn(P, i32) -> i64);
    let text = f!("sqlite3_column_blob", fn(P, i32) -> *const u8);
    let long = f!("sqlite3_column_bytes", fn(P, i32) -> i32);
    const READ_ONLY: i32 = 1;
    const ROW: i32 = 100;
    let mut at = sys::home()?;
    at += "\\Microsoft\\Windows\\Notifications\\wpndatabase.db\0";
    unsafe {
        let mut db = null_mut();
        let e = open(at.as_ptr(), &mut db, READ_ONLY, core::ptr::null());
        if e != 0 {
            note!("notifications: could not read, code {e}\r\n");
            close(db);
            return None;
        }
        patience(db, 500);
        let query = |sql: &str, each: &mut dyn FnMut(P)| {
            let mut q = null_mut();
            if prepare(db, sql.as_ptr(), sql.len() as i32, &mut q, null_mut()) == 0 {
                while step(q) == ROW {
                    each(q);
                }
            }
            done(q);
        };
        let words = |q: P, n: i32| -> String {
            let (p, l) = (text(q, n), long(q, n));
            if p.is_null() { String::new() } else { String::from_utf8_lossy(core::slice::from_raw_parts(p, l as usize)).into_owned() }
        };
        let mut ids = Vec::new();
        query("select Id from Notification where Type='toast' order by ArrivalTime desc, Id desc", &mut |q| ids.push(number(q, 0) as u32));
        ids.truncate(MOST);
        let new: Vec<String> = ids.iter().filter(|i| !known.contains(i)).map(|i| format!("{i}")).collect();
        let mut rows = Vec::new();
        if !new.is_empty() {
            let sql = format!(
                "select n.Id, h.PrimaryId, n.Tag, n.[Group], n.ArrivalTime, n.Payload from Notification n join NotificationHandler h on h.RecordId=n.HandlerId where n.Id in ({})",
                new.join(",")
            );
            query(&sql, &mut |q| {
                let (tag, group) = (words(q, 2), words(q, 3));
                if let Some(letter) = xml::read(&words(q, 5)) {
                    let tag = if tag.is_empty() { tag } else { format!("{tag}\n{group}") };
                    rows.push(Row { id: number(q, 0) as u32, app: words(q, 1), tag, when: number(q, 4) as u64, letter, small: None });
                }
            });
        }
        close(db);
        rows.sort_by_key(|r| (r.when, r.id));
        for r in &mut rows {
            let side = (45.0 * k + 0.5) as i32;
            r.small = file(&r.letter.picture, &r.app).and_then(|p| pic::cover(pic::From::File(&p), side, side));
        }
        Some((ids, rows))
    }
}

/// Where a picture is on the disk. Those on the Internet are not fetched.
fn file(at: &str, app: &str) -> Option<Vec<u16>> {
    let lower = at.to_ascii_lowercase();
    let path = if let Some(rest) = lower.strip_prefix("file:///") {
        let mut b: Vec<u8> = Vec::new();
        let s = at[at.len() - rest.len()..].as_bytes();
        let mut i = 0;
        while i < s.len() {
            let hex = |n: usize| s.get(n).and_then(|c| (*c as char).to_digit(16));
            match (s[i], hex(i + 1), hex(i + 2)) {
                (b'%', Some(a), Some(c)) => {
                    b.push((a * 16 + c) as u8);
                    i += 3;
                }
                (c, ..) => {
                    b.push(if c == b'/' { b'\\' } else { c });
                    i += 1;
                }
            }
        }
        String::from_utf8_lossy(&b).into_owned()
    } else if let Some(rest) = lower.strip_prefix("ms-appdata:///") {
        let family = app.split_once('!')?.0;
        let (place, name) = at[at.len() - rest.len()..].split_once('/')?;
        let place = match place.to_ascii_lowercase().as_str() {
            "local" => "LocalState",
            "roaming" => "RoamingState",
            "temp" => "TempState",
            _ => return None,
        };
        format!("{}\\Packages\\{family}\\{place}\\{}", sys::home()?, name.replace('/', "\\"))
    } else if at.as_bytes().get(1) == Some(&b':') {
        at.into()
    } else {
        return None;
    };
    Some(sys::wide(&path))
}

/// Who it is from, for those that are not in the Start menu.
fn about(id: u32) -> windows::core::Result<(String, Option<Picture>)> {
    let a = Listener::Current()?.GetNotification(id)?.AppInfo()?.DisplayInfo()?;
    let name = a.DisplayName()?.to_string_lossy();
    let logo = a.GetLogo(windows::Foundation::Size { Width: 64.0, Height: 64.0 }).and_then(|r| crate::media::bytes(&windows::core::Interface::cast(&r)?)).ok();
    Ok((name, logo.and_then(|b| pic::cover(pic::From::Bytes(&b), 64, 64))))
}

// ---- ours ----

fn arrived(ids: &[u32], rows: Vec<Row>) {
    let first = !unsafe { core::mem::replace(&mut *(&raw mut STARTED), true) };
    let mut gone: Vec<(u32, String, String)> = Vec::new();
    all().retain(|g| {
        let stays = g.row.id >= OURS || ids.contains(&g.row.id);
        if !stays {
            gone.push((g.row.id, g.row.app.clone(), g.row.tag.clone()));
        }
        stays
    });
    for row in rows {
        // In place of one that is still on screen.
        let old = gone.iter().position(|g| !g.2.is_empty() && g.1 == row.app && g.2 == row.tag).map(|n| gone.swap_remove(n).0);
        match panel::app(&row.app) {
            Some((_, name)) => came(Got { name, row, logo: None, seen: first }, old, first),
            None => {
                let id = row.id;
                later::run(
                    move || about(id).ok(),
                    move |a| {
                        let (name, logo) = a.unwrap_or_default();
                        let name = if name.is_empty() { last_part(&row.app) } else { name };
                        came(Got { row, name, logo, seen: first }, old, first);
                    },
                );
            }
        }
    }
    gone.iter().for_each(|g| toasts::close(g.0));
    changed();
}

/// "Some.Program" out of "C:\…\Some.Program.exe" or "Family_hash!App".
fn last_part(app: &str) -> String {
    let s = app.rsplit(['\\', '!']).next().unwrap_or(app);
    s.strip_suffix(".exe").unwrap_or(s).into()
}

/// The large picture, no larger than it is shown.
fn large(app: &str, l: &Letter) -> Option<Picture> {
    let k = panel::largest();
    pic::within(&file(&l.large, app)?, (umbreon_ui::toast::room() * k + 0.5) as i32, (140.0 * k + 0.5) as i32)
}

fn came(g: Got, old: Option<u32>, silent: bool) {
    let r = &g.row;
    // Windows shows alarms itself whatever happens.
    let shows = !silent && !bar::is_quiet() && banner(&r.app) && !(r.letter.alarm && quick::hushed());
    let toast = shows.then(|| (r.letter.toast(r.id, &g.name), large(&r.app, &r.letter)));
    let silent_one = r.letter.silent;
    let at = all().iter().position(|o| (o.row.when, o.row.id) < (r.when, r.id)).unwrap_or(all().len());
    all().insert(at, g);
    if let Some((t, art)) = toast {
        if !silent_one {
            sound::play(Sound::Message);
        }
        toasts::add(t, old, art);
    } else if let Some(o) = old {
        toasts::close(o);
    }
    changed();
}

/// One of ours, with a large picture and buttons that are icons.
pub fn own(title: &str, body: &str, icon: char, answers: &[(&str, char)], art: Option<Picture>, does: impl Fn(usize) + 'static) {
    let presses = answers.iter().map(|a| Press { text: a.0.into(), how: "own".into(), icon: Some(a.1), ..Press::default() }).collect();
    ours(Letter { title: title.into(), body: body.into(), icon: Some(icon), presses, ..Letter::default() }, None, art, Box::new(does));
}

/// One of ours, with a small picture instead of an icon.
pub fn own_small(title: &str, body: &str, small: Picture, urgent: bool) {
    ours(Letter { title: title.into(), body: body.into(), urgent, ..Letter::default() }, Some(small), None, Box::new(|_| {}));
}

/// Something went wrong. It stays until closed.
pub fn own_urgent(title: &str, body: &str) {
    ours(Letter { title: title.into(), body: body.into(), urgent: true, stays: true, ..Letter::default() }, None, None, Box::new(|_| {}));
}

fn ours(mut letter: Letter, small: Option<Picture>, art: Option<Picture>, does: Does) {
    letter.open.how = "own".into();
    let all_ours = unsafe { &mut *(&raw mut DOES) };
    all_ours.retain(|d| all().iter().any(|g| g.row.id == d.0));
    let id = all_ours.last().map_or(OURS, |d| d.0 + 1);
    all_ours.push((id, does));
    if !bar::is_quiet() {
        sound::play(Sound::Message);
        toasts::add(letter.toast(id, "Umbreon"), None, art);
    }
    all().insert(0, Got { row: Row { id, app: String::new(), tag: String::new(), when: moment(), letter, small }, name: "Umbreon".into(), logo: None, seen: false });
    changed();
}

/// Unless the user told Windows not to show those of this program.
fn banner(app: &str) -> bool {
    let key = format!("Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings\\{app}");
    sys::registry_number(HKEY_CURRENT_USER, &key, "ShowBanner") != Some(0)
}

/// The bell and the page of the control centre.
fn changed() {
    let hours = prefs::num(S::NoteHours) as u64;
    if hours > 0 {
        let since = moment().saturating_sub(hours * 36_000_000_000);
        let old: Vec<u32> = all().iter().filter(|g| g.row.when < since).map(|g| g.row.id).collect();
        if !old.is_empty() {
            return drop(old);
        }
    }
    if center::reads_notes() {
        all().iter_mut().for_each(|g| g.seen = true);
    }
    bar::unread(all().iter().any(|g| !g.seen));
    center::notes();
}

/// The page is on screen now.
pub fn seen() {
    changed();
}

pub fn list() -> Vec<Note> {
    let (now, today) = local(moment());
    all()
        .iter()
        .map(|g| {
            let (when, day) = local(g.row.when);
            let l = &g.row.letter;
            let minutes = now.saturating_sub(when) / 600_000_000;
            let many = |n: u64, one: &str, more: &str| format!("{n} {} ago", if n == 1 { one } else { more });
            let sends = l.sends();
            Note {
                id: g.row.id,
                app: g.name.clone(),
                title: l.title.clone(),
                body: l.body.clone(),
                when: match minutes {
                    0 => "just now".into(),
                    1..60 => format!("{minutes} min ago"),
                    60..1440 => format!("{} hr ago", minutes / 60),
                    _ => many(minutes / 1440, "day", "days"),
                },
                age: today.saturating_sub(day) as u32,
                icon: l.icon,
                // Those on screen have their own; and one cannot type there.
                answers: l.presses.iter().enumerate().filter(|(n, _)| Some(*n) != sends && !toasts::has(g.row.id)).map(|(n, p)| (format!("{n}"), p.text.clone())).collect(),
            }
        })
        .collect()
}

/// Now, as Windows counts it.
fn moment() -> u64 {
    unsafe {
        let mut t = core::mem::zeroed();
        GetSystemTimeAsFileTime(&mut t);
        (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
    }
}

/// A moment on the clock of this place, and its day.
fn local(t: u64) -> (u64, u64) {
    let f = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let mut l = f;
    unsafe { FileTimeToLocalFileTime(&f, &mut l) };
    let l = (l.dwHighDateTime as u64) << 32 | l.dwLowDateTime as u64;
    (l, l / 864_000_000_000)
}

/// The picture of one: its own, else its program's.
pub fn picture(p: Pic) -> Option<Picture> {
    let Pic::Note(id) = p else { return None };
    let g = all().iter().find(|g| g.row.id == id)?;
    g.row.small.clone().or_else(|| panel::app(&g.row.app).and_then(|(n, _)| panel::app_icon(n))).or_else(|| g.logo.clone())
}

/// Thrown away: Windows forgets them too.
pub fn drop(ids: Vec<u32>) {
    all().retain(|g| !ids.contains(&g.row.id));
    ids.iter().for_each(|i| toasts::close(*i));
    changed();
    later::run(
        move || {
            if let Ok(l) = Listener::Current() {
                ids.iter().filter(|i| **i < OURS).for_each(|i| _ = l.RemoveNotification(*i));
            }
        },
        |_| {},
    );
}

/// Clicked itself, or one of its buttons, maybe with a text.
pub fn answer(id: u32, which: Option<usize>, text: Option<String>) {
    let Some(g) = all().iter_mut().find(|g| g.row.id == id) else { return };
    g.seen = true;
    let l = &g.row.letter;
    let Some(p) = which.map_or(Some(&l.open), |n| l.presses.get(n)) else { return };
    let Press { how, with, .. } = p;
    match how.to_ascii_lowercase().as_str() {
        "system" => {}
        "own" => {
            if let Some(d) = unsafe { (*(&raw const DOES)).iter().find(|d| d.0 == id) } {
                (d.1)(which.unwrap_or(0));
            }
        }
        "protocol" => {
            // Addresses only: "https:", "ms-settings:". One letter would be a disk.
            if with.find(':').is_some_and(|n| n > 1 && with[..n].bytes().all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c))) {
                sys::spawn(&format!("\"{with}\""));
            }
        }
        _ => {
            let mut parts: Vec<&str> = alloc::vec![&g.row.app, with];
            l.chosen.iter().for_each(|c| parts.extend([c.0.as_str(), &c.1]));
            if let (Some(t), Some((name, _))) = (&text, &l.field) {
                parts.extend([name.as_str(), t]);
            }
            let hex: String = parts.join("\0").bytes().flat_map(|b| [b >> 4, b & 15]).map(|n| char::from_digit(n as u32, 16).unwrap()).collect();
            let mut p = [0u16; 600];
            let n = umbreon_win::rt::exe(&mut p);
            sys::spawn(&format!("\"{}\" --answer {hex}", sys::narrow(&p[..n])));
        }
    }
    changed();
}

/// `--answer HEX`: tells a program, with its own rights, that the user answered its notification.
pub fn deliver(hex: &str) -> u32 {
    let d: Vec<u8> = hex.bytes().filter_map(|c| (c as char).to_digit(16)).map(|n| n as u8).collect();
    let all: Vec<u8> = d.chunks_exact(2).map(|p| p[0] << 4 | p[1]).collect();
    let all = String::from_utf8_lossy(&all).into_owned();
    let mut p = all.split('\0');
    let (app, with) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
    let mut fields: Vec<(&str, &str)> = Vec::new();
    while let (Some(k), Some(v)) = (p.next(), p.next()) {
        fields.push((k, v));
    }
    apps::told(app, with, &fields)
}
