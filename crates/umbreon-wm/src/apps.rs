//! The programs of this computer: every entry of the Start menu, with its icon.
//!
//! Only Windows' shell knows them all, those of the Store included, and it takes tens of megabytes to ask. So a second
//! process asks (`--apps SIZE`), writes a list and its icons in %LOCALAPPDATA%\Umbreon, and ends. The bar maps the icons from
//! the disk: only those on screen take memory.
use crate::audio::{Obj, release, slot};
use crate::{bar, known, sys};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::mem::{size_of, transmute, zeroed};
use core::ptr::{null, null_mut};
use umbreon_ui::canvas::Picture;
use umbreon_ui::launcher::App;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Globalization::lstrcmpiW;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::GUID;
use windows_sys::w;

const LIST: &str = "apps.txt";
const ICONS: &str = "apps.bin";

const ISHELLITEM: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);
const ISHELLITEM2: GUID = GUID::from_u128(0x7e9fb0d3_919f_4307_ab2e_9b1860310c93);
const IENUMSHELLITEMS: GUID = GUID::from_u128(0x70629033_e363_4a28_a567_0db78006e6d7);
const ENUM_ITEMS: GUID = GUID::from_u128(0x94f60519_2850_4924_aa5a_d15e84868039);
const IIMAGEFACTORY: GUID = GUID::from_u128(0xbcc18b79_ba16_442f_80c4_8a59c30c463b);

#[repr(C)]
struct PropKey {
    set: GUID,
    id: u32,
}
const TARGET: PropKey = PropKey { set: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), id: 2 };

type Query = unsafe extern "system" fn(Obj, *const GUID, *mut Obj) -> i32;

/// A string Windows allocated, freed once copied.
unsafe fn taken(p: *mut u16) -> String {
    unsafe {
        if p.is_null() {
            return String::new();
        }
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        let s = sys::narrow(core::slice::from_raw_parts(p, n));
        CoTaskMemFree(p.cast());
        s
    }
}

unsafe fn name_of(item: Obj, how: i32) -> String {
    unsafe {
        let f: unsafe extern "system" fn(Obj, i32, *mut *mut u16) -> i32 = transmute(slot(item, 5));
        let mut p = null_mut();
        f(item, how, &mut p);
        taken(p)
    }
}

unsafe fn target_of(item: Obj) -> String {
    unsafe {
        let q: Query = transmute(slot(item, 0));
        let mut i2 = null_mut();
        if q(item, &ISHELLITEM2, &mut i2) < 0 {
            return String::new();
        }
        let f: unsafe extern "system" fn(Obj, *const PropKey, *mut *mut u16) -> i32 = transmute(slot(i2, 17));
        let mut p = null_mut();
        f(i2, &TARGET, &mut p);
        release(i2);
        taken(p)
    }
}

/// `size` × `size` pixels, empty when there is no icon.
unsafe fn icon_of(item: Obj, size: i32) -> Vec<u32> {
    unsafe {
        let mut out = alloc::vec![0u32; (size * size) as usize];
        let q: Query = transmute(slot(item, 0));
        let mut f = null_mut();
        if q(item, &IIMAGEFACTORY, &mut f) < 0 {
            return out;
        }
        let get: unsafe extern "system" fn(Obj, SIZE, i32, *mut HBITMAP) -> i32 = transmute(slot(f, 3));
        let mut b = null_mut();
        let ok = get(f, SIZE { cx: size, cy: size }, SIIGBF_ICONONLY, &mut b) >= 0;
        release(f);
        if !ok {
            return out;
        }
        let mut m: BITMAP = zeroed();
        GetObjectW(b, size_of::<BITMAP>() as i32, (&raw mut m).cast());
        let (w, h) = (m.bmWidth, m.bmHeight.abs());
        let mut px = alloc::vec![0u32; (w * h) as usize];
        let mut i: BITMAPINFO = zeroed();
        i.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..zeroed() };
        let dc = CreateCompatibleDC(null_mut());
        GetDIBits(dc, b, 0, h as u32, px.as_mut_ptr().cast(), &mut i, DIB_RGB_COLORS);
        DeleteDC(dc);
        DeleteObject(b);
        // Some icons come without transparency, some with colours not yet multiplied by it.
        if px.iter().all(|p| p >> 24 == 0) {
            px.iter_mut().for_each(|p| *p |= 0xFF00_0000);
        }
        if px.iter().any(|p| (p & 0xFF).max(p >> 8 & 0xFF).max(p >> 16 & 0xFF) > p >> 24) {
            for p in &mut px {
                let a = *p >> 24;
                let k = |s: u32| ((*p >> s & 0xFF) * a + 127) / 255 << s;
                *p = a << 24 | k(16) | k(8) | k(0);
            }
        }
        let (dx, dy) = ((size - w) / 2, (size - h) / 2);
        for y in 0..h.min(size) {
            for x in 0..w.min(size) {
                let (tx, ty) = (x + dx.max(0), y + dy.max(0));
                out[(ty * size + tx) as usize] = px[(y * w + x) as usize];
            }
        }
        out
    }
}

/// What the program's file says of itself, else who made it.
pub fn described(path: &str, name: &str) -> String {
    unsafe {
        let p = sys::wide(path);
        let mut zero = 0;
        let n = GetFileVersionInfoSizeW(p.as_ptr(), &mut zero);
        if n == 0 {
            return String::new();
        }
        let mut b = alloc::vec![0u8; n as usize];
        if GetFileVersionInfoW(p.as_ptr(), 0, n, b.as_mut_ptr().cast()) == 0 {
            return String::new();
        }
        let (mut at, mut len) = (null_mut::<c_void>(), 0);
        if VerQueryValueW(b.as_ptr().cast(), w!("\\VarFileInfo\\Translation"), &mut at, &mut len) == 0 || len < 4 {
            return String::new();
        }
        let (lang, page) = (*at.cast::<u16>(), *at.cast::<u16>().add(1));
        let mut read = |what: &str| -> String {
            let k = sys::wide(&format!("\\StringFileInfo\\{lang:04x}{page:04x}\\{what}"));
            match VerQueryValueW(b.as_ptr().cast(), k.as_ptr(), &mut at, &mut len) {
                0 => String::new(),
                _ => sys::narrow(core::slice::from_raw_parts(at.cast(), len as usize)).trim().into(),
            }
        };
        let d = read("FileDescription");
        if d.is_empty() || d.eq_ignore_ascii_case(name) { read("CompanyName") } else { d }
    }
}

/// `--apps SIZE`
pub fn main(size: i32) -> u32 {
    let size = size.clamp(16, 256);
    let mut all: Vec<(App, Vec<u32>, Vec<u16>)> = Vec::new();
    unsafe {
        SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let (mut folder, mut list) = (null_mut(), null_mut());
        if SHCreateItemFromParsingName(w!("shell:AppsFolder"), null_mut(), &ISHELLITEM, &mut folder) < 0 {
            return 1;
        }
        let bind: unsafe extern "system" fn(Obj, Obj, *const GUID, *const GUID, *mut Obj) -> i32 = transmute(slot(folder.cast(), 3));
        if bind(folder.cast(), null_mut(), &ENUM_ITEMS, &IENUMSHELLITEMS, &mut list) < 0 {
            return 1;
        }
        let next: unsafe extern "system" fn(Obj, u32, *mut Obj, *mut u32) -> i32 = transmute(slot(list, 3));
        loop {
            let (mut i, mut n) = (null_mut(), 0);
            if next(list, 1, &mut i, &mut n) != 0 || n == 0 {
                break;
            }
            let clean = |s: String| -> String { s.chars().map(|c| if c < ' ' { ' ' } else { c }).collect() };
            let (name, id, path) = (clean(name_of(i, SIGDN_NORMALDISPLAY)), clean(name_of(i, SIGDN_PARENTRELATIVEPARSING)), target_of(i));
            let low = path.to_lowercase();
            let file = low.rsplit('\\').next().unwrap_or("");
            let paper = [".txt", ".chm", ".htm", ".html", ".pdf", ".rtf", ".url", ".hlp"].iter().any(|e| low.ends_with(e));
            let undo = ["uninst", "désinst", "unins0"].iter().any(|u| name.to_lowercase().starts_with(u) || file.starts_with(u));
            if !name.is_empty() && !id.is_empty() && !paper && !undo {
                // A Store program's file is not told; its name is often the same.
                let exe = file.strip_suffix(".exe").map_or_else(|| if path.is_empty() { name.to_lowercase() } else { file.into() }, String::from);
                let (kind, words) = known::about(&id, &name.to_lowercase(), &exe, &low);
                let about = if words.is_empty() { described(&path, &name) } else { words.into() };
                let about = if about.eq_ignore_ascii_case(&name) { String::new() } else { about };
                let sort = sys::wide(&name);
                all.push((App { id, name, about: clean(about), exe, kind }, icon_of(i, size), sort));
            }
            release(i);
        }
    }
    all.sort_by(|a, b| unsafe { lstrcmpiW(a.2.as_ptr(), b.2.as_ptr()) }.cmp(&0));
    let mut text = format!("{size}\r\n");
    let mut px: Vec<u8> = Vec::with_capacity(all.len() * (size * size) as usize * 4);
    for (a, icon, _) in &all {
        text += &format!("{}\t{}\t{}\t{}\t{}\r\n", a.id, a.name, a.about, a.exe, a.kind);
        icon.iter().for_each(|p| px.extend(p.to_le_bytes()));
    }
    sys::write_bytes(&sys::local("apps-new.bin"), &px);
    sys::write(&sys::local("apps-new.txt"), &text);
    unsafe { PostMessageW(FindWindowW(bar::CLASS, null()), bar::APPS, 0, 0) };
    0
}

/// Asks for a new list. `bar::APPS` tells when it is there.
pub fn look(size: i32) {
    unsafe {
        let mut p = [0u16; 600];
        let n = umbreon_win::rt::exe(&mut p);
        let mut line = sys::wide(&format!("\"{}\" --apps {size}", sys::narrow(&p[..n])));
        let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..zeroed() };
        let mut pi: PROCESS_INFORMATION = zeroed();
        if CreateProcessW(p.as_ptr(), line.as_mut_ptr(), null(), null(), 0, BELOW_NORMAL_PRIORITY_CLASS, null(), null(), &si, &mut pi) != 0 {
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
    }
}

/// The icons of the list last read, one under the other.
pub struct Icons {
    size: i32,
    px: &'static [u8],
}

impl Drop for Icons {
    fn drop(&mut self) {
        sys::unmap(self.px);
    }
}

impl Icons {
    pub fn get(&self, n: u32) -> Option<Picture> {
        let len = (self.size * self.size * 4) as usize;
        let b = self.px.get(n as usize * len..(n as usize + 1) * len)?;
        let px: Vec<u32> = b.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        px.iter().any(|p| *p != 0).then_some(Picture { w: self.size, h: self.size, px })
    }
}

/// Puts a finished new list in place. The old one must not be in use any more.
pub fn adopt() {
    for (from, to) in [("apps-new.bin", ICONS), ("apps-new.txt", LIST)] {
        unsafe { MoveFileExW(sys::local(from).as_ptr(), sys::local(to).as_ptr(), MOVEFILE_REPLACE_EXISTING) };
    }
}

pub fn load() -> Option<(Vec<App>, Icons)> {
    let text = sys::read(&sys::local(LIST))?;
    let mut lines = text.lines();
    let size = lines.next()?.trim().parse().ok()?;
    let apps = lines
        .filter_map(|l| {
            let mut p = l.split('\t');
            let mut next = || p.next().map(String::from);
            Some(App { id: next()?, name: next()?, about: next()?, exe: next()?, kind: next()?.parse().ok()? })
        })
        .collect();
    Some((apps, Icons { size, px: sys::map(&sys::local(ICONS))? }))
}

const SHELLITEM_CLSID: usize = 14;
const TOAST_ACTIVATOR: PropKey = PropKey { set: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), id: 26 };
const INOTIFICATIONACTIVATIONCALLBACK: GUID = GUID::from_u128(0x53e31837_6600_4a81_9395_75cffe746f94);
const ACTIVATION_MANAGER: GUID = GUID::from_u128(0x45ba127d_10a8_46ea_8ab7_56ea9078943c);
const IAPPLICATIONACTIVATIONMANAGER: GUID = GUID::from_u128(0x2e941141_7f97_4756_ba1d_9decde894a3d);

/// Whom a program wants told about its notifications.
unsafe fn listener_of(app: &str) -> Option<GUID> {
    use windows_sys::Win32::System::Registry::*;
    let key = format!("Software\\Classes\\AppUserModelId\\{app}");
    let mut c = GUID::from_u128(0);
    unsafe {
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            if let Some(s) = sys::registry(root, &key, "CustomActivator") && CLSIDFromString(sys::wide(&s).as_ptr(), &mut c) >= 0 {
                return Some(c);
            }
        }
        let mut item = null_mut();
        if SHCreateItemFromParsingName(sys::wide(&format!("shell:AppsFolder\\{app}")).as_ptr(), null_mut(), &ISHELLITEM2, &mut item) < 0 {
            return None;
        }
        let get: unsafe extern "system" fn(Obj, *const PropKey, *mut GUID) -> i32 = transmute(slot(item, SHELLITEM_CLSID));
        let ok = get(item, &TOAST_ACTIVATOR, &mut c) >= 0;
        release(item);
        ok.then_some(c)
    }
}

/// Its notification was clicked: `with` is what the program had put in it, `fields` what was typed or chosen.
pub fn told(app: &str, with: &str, fields: &[(&str, &str)]) -> u32 {
    #[repr(C)]
    struct Said {
        key: *const u16,
        value: *const u16,
    }
    unsafe {
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        AllowSetForegroundWindow(ASFW_ANY);
        let (a, w) = (sys::wide(app), sys::wide(with));
        let words: Vec<(Vec<u16>, Vec<u16>)> = fields.iter().map(|f| (sys::wide(f.0), sys::wide(f.1))).collect();
        let said: Vec<Said> = words.iter().map(|w| Said { key: w.0.as_ptr(), value: w.1.as_ptr() }).collect();
        if let Some(c) = listener_of(app) {
            let mut o = null_mut();
            let mut e = CoCreateInstance(&c, null_mut(), CLSCTX_LOCAL_SERVER, &INOTIFICATIONACTIVATIONCALLBACK, &mut o);
            if e >= 0 {
                let tell: unsafe extern "system" fn(Obj, *const u16, *const u16, *const Said, u32) -> i32 = transmute(slot(o, 3));
                e = tell(o, a.as_ptr(), w.as_ptr(), said.as_ptr(), said.len() as u32);
                release(o);
            }
            if e >= 0 {
                return 0;
            }
            note!("notification: {app} does not answer, code {e:#x}\r\n");
        }
        if app.contains('!') {
            let (mut o, mut pid) = (null_mut(), 0);
            if CoCreateInstance(&ACTIVATION_MANAGER, null_mut(), CLSCTX_LOCAL_SERVER, &IAPPLICATIONACTIVATIONMANAGER, &mut o) >= 0 {
                let start: unsafe extern "system" fn(Obj, *const u16, *const u16, i32, *mut u32) -> i32 = transmute(slot(o, 3));
                let e = start(o, a.as_ptr(), w.as_ptr(), 0, &mut pid);
                release(o);
                if e >= 0 {
                    return 0;
                }
            }
        }
        // It cannot be told which notification: at least it opens.
        sys::open(&format!("shell:AppsFolder\\{app}"))
    }
}
