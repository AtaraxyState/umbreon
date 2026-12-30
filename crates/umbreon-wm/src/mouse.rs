//! How full a wireless Logitech mouse or keyboard is, or a SteelSeries Arctis 7+ headset. Windows does not ask them, but they
//! answer anyone, through their receiver: see `strip_core::hidpp` for Logitech, `arctis` below. Only asked, never told anything.
//!
//! Once a minute, when the clock wakes us anyway. Following what they say by themselves would also bring us everything
//! Logitech's own program tells them.
use crate::{later::Lock, sys};
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::zeroed;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use strip_core::hidpp::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::IO::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::core::GUID;

/// Something that takes questions and gives answers: a receiver, or a device on a cable.
#[derive(Clone)]
struct Way {
    ask: Vec<u16>,
    /// It only takes long questions.
    long: bool,
    hear: Vec<u16>,
}

struct Known {
    way: Way,
    who: u8,
    feature: u16,
    at: u8,
    now: Level,
}

#[derive(Clone, PartialEq)]
pub struct Level {
    pub name: String,
    pub percent: u8,
    pub charging: bool,
}

/// What there is to talk to, and who answered; then the headsets. Only touched aside.
static ALL: Lock<(Vec<Way>, Vec<Known>, Vec<Vec<u16>>)> = Lock::new((Vec::new(), Vec::new(), Vec::new()));

/// Whether there is anything to talk to.
static ANY: AtomicBool = AtomicBool::new(false);

pub fn any() -> bool {
    ANY.load(Relaxed)
}

/// Everything known. `look`: devices came or went. Slow.
pub fn levels(look: bool) -> Vec<Level> {
    ALL.with(|(ways, known, heads)| {
        if look {
            let all = hid_paths();
            *ways = find(&all);
            *heads = arctis::find(&all);
            ANY.store(!ways.is_empty() || !heads.is_empty(), Relaxed);
            known.retain(|k| ways.iter().any(|w| w.hear == k.way.hear));
        }
        for k in known.iter_mut() {
            k.again();
        }
        // Asleep the first time, maybe.
        if look || known.is_empty() {
            for w in ways.iter() {
                w.meet(known);
            }
        }
        let mut v: Vec<Level> = known.iter().map(|k| k.now.clone()).collect();
        v.extend(heads.iter().filter_map(|p| arctis::level(p)));
        v
    })
}

impl Known {
    fn again(&mut self) {
        let q = question(self.who, self.at, (self.feature == UNIFIED) as u8, [0; 3], self.way.long);
        if let Some(a) = self.way.one(&q)
            && let Some((percent, charging)) = level(self.feature, &a, Some(self.now.percent).filter(|p| *p > 0))
        {
            (self.now.percent, self.now.charging) = (percent, charging);
        }
    }
}

impl Way {
    /// Whoever is there and tells its level.
    fn meet(&self, known: &mut Vec<Known>) {
        for feature in [UNIFIED, LEVEL] {
            let new = |who: &u8| !known.iter().any(|k| k.who == *who && k.way.hear == self.hear);
            let all: Vec<[u8; 20]> = WHO.iter().filter(|w| new(w)).map(|w| place(*w, feature, self.long)).collect();
            let mut found = Vec::new();
            self.talk(&all, 300, |r| {
                found.extend(all.iter().filter_map(|q| Some((q[1], answer(r, q)?[0]))).filter(|f| f.1 != 0));
                false
            });
            for (who, at) in found {
                let mut k = Known { way: self.clone(), who, feature, at, now: Level { name: self.name(who), percent: 0, charging: false } };
                k.again();
                if k.now.percent > 0 {
                    known.push(k);
                }
            }
        }
    }

    fn name(&self, who: u8) -> String {
        let mut b = Vec::new();
        if let Some(at) = self.one(&place(who, NAME, self.long)).map(|a| a[0]).filter(|a| *a != 0)
            && let Some(n) = self.one(&question(who, at, 0, [0; 3], self.long)).map(|a| a[0] as usize)
        {
            while b.len() < n
                && let Some(a) = self.one(&question(who, at, 1, [b.len() as u8, 0, 0], self.long))
                && a[0] != 0
            {
                b.extend(a.iter().take(n - b.len()));
            }
        }
        let name = String::from_utf8_lossy(&b).trim_matches('\0').trim().into();
        if b.is_empty() { "Mouse".into() } else { name }
    }

    fn one(&self, q: &[u8; 20]) -> Option<[u8; 16]> {
        let mut out = None;
        self.talk(&[*q], 300, |r| {
            out = answer(r, q).map(|a| core::array::from_fn(|i| a.get(i).copied().unwrap_or(0)));
            out.is_some()
        });
        out
    }

    /// Asks all that, then gives what is heard to `enough` until it is, for so many ms at most.
    fn talk(&self, all: &[[u8; 20]], ms: u64, mut enough: impl FnMut(&[u8]) -> bool) {
        unsafe {
            let open = |p: &[u16], access, flags| CreateFileW(p.as_ptr(), access, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, flags, null_mut());
            let hear = open(&self.hear, GENERIC_READ, FILE_FLAG_OVERLAPPED);
            let ask = open(&self.ask, GENERIC_WRITE, 0);
            if hear != INVALID_HANDLE_VALUE && ask != INVALID_HANDLE_VALUE {
                let mut o: OVERLAPPED = zeroed();
                o.hEvent = CreateEventW(null(), 1, 0, null());
                let (mut b, mut n) = ([0u8; 64], 0);
                let read = |b: &mut [u8; 64], o: &mut OVERLAPPED| ReadFile(hear, b.as_mut_ptr(), 64, null_mut(), o) != 0 || GetLastError() == ERROR_IO_PENDING;
                // Listening before asking: nothing said before is kept for us.
                let mut on = read(&mut b, &mut o);
                for q in all {
                    WriteFile(ask, q.as_ptr(), if self.long { 20 } else { 7 }, &mut n, null_mut());
                }
                let end = windows_sys::Win32::System::SystemInformation::GetTickCount64() + ms;
                while on {
                    let left = end.saturating_sub(windows_sys::Win32::System::SystemInformation::GetTickCount64());
                    if left == 0 || WaitForSingleObject(o.hEvent, left as u32) != WAIT_OBJECT_0 {
                        CancelIoEx(hear, &o);
                        GetOverlappedResult(hear, &o, &mut n, 1);
                        break;
                    }
                    if GetOverlappedResult(hear, &o, &mut n, 0) == 0 || enough(&b[..n as usize]) {
                        break;
                    }
                    on = read(&mut b, &mut o);
                }
                CloseHandle(o.hEvent);
            }
            for h in [hear, ask] {
                if h != INVALID_HANDLE_VALUE {
                    CloseHandle(h);
                }
            }
        }
    }
}

/// Every HID device there is, by the path to open it.
fn hid_paths() -> Vec<u16> {
    const HID: GUID = GUID::from_u128(0x4D1E55B2_F16F_11CF_88CB_001111000030);
    let all = (|| unsafe {
        let size = sys::late!("cfgmgr32.dll", "CM_Get_Device_Interface_List_SizeW", unsafe extern "system" fn(*mut u32, *const GUID, *const u16, u32) -> u32)?;
        let list = sys::late!("cfgmgr32.dll", "CM_Get_Device_Interface_ListW", unsafe extern "system" fn(*const GUID, *const u16, *mut u16, u32, u32) -> u32)?;
        let mut n = 0;
        (size(&mut n, &HID, null(), 0) == 0).then_some(())?;
        let mut b = alloc::vec![0u16; n as usize + 64];
        (list(&HID, null(), b.as_mut_ptr(), b.len() as u32, 0) == 0).then_some(b)
    })();
    all.unwrap_or_default()
}

/// The receivers and devices of Logitech that talk this way.
fn find(all: &[u16]) -> Vec<Way> {
    let mut out: Vec<(String, [Vec<u16>; 2])> = Vec::new();
    for p in all.split(|c| *c == 0) {
        let s = String::from_utf16_lossy(p).to_lowercase();
        if !s.contains("vid_046d") && !s.contains("vid&0002046d") {
            continue;
        }
        let p: Vec<u16> = p.iter().copied().chain([0]).collect();
        let Some((0xFF00, kind @ 1..=2)) = usage(&p) else { continue };
        let of = device(&s).map_or(s.clone(), |(a, b)| [a, b].concat());
        let i = out.iter().position(|o| o.0 == of).unwrap_or_else(|| {
            out.push((of, [Vec::new(), Vec::new()]));
            out.len() - 1
        });
        out[i].1[kind as usize - 1] = p;
    }
    // Answers are always long.
    out.into_iter().filter(|o| !o.1[1].is_empty()).map(|(_, [short, long])| Way { long: short.is_empty(), ask: if short.is_empty() { long.clone() } else { short }, hear: long }).collect()
}

/// The page and the number that say what such a thing is for.
fn usage(path: &[u16]) -> Option<(u16, u16)> {
    unsafe {
        let data = sys::late!("hid.dll", "HidD_GetPreparsedData", unsafe extern "system" fn(HANDLE, *mut isize) -> bool)?;
        let free = sys::late!("hid.dll", "HidD_FreePreparsedData", unsafe extern "system" fn(isize) -> bool)?;
        let caps = sys::late!("hid.dll", "HidP_GetCaps", unsafe extern "system" fn(isize, *mut [u16; 32]) -> i32)?;
        let h = CreateFileW(path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut());
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        // Usage, usage page, then sizes and counts.
        let (mut d, mut c) = (0, [0u16; 32]);
        let ok = data(h, &mut d) && {
            let ok = caps(d, &mut c) >= 0;
            free(d);
            ok
        };
        CloseHandle(h);
        ok.then_some((c[1], c[0]))
    }
}

/// SteelSeries Arctis 7+ receivers. Asked `b0`, they answer `b0`, whether the headset is there (1: off or away), its battery
/// in quarters (0 to 4) and whether it charges (1). The layout is the one people describe in public, written here anew.
mod arctis {
    use super::{Level, usage};
    use alloc::vec::Vec;
    use core::mem::zeroed;
    use core::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Storage::FileSystem::*;
    use windows_sys::Win32::System::IO::*;
    use windows_sys::Win32::System::Threading::*;

    /// The 7+, and its PS5, Xbox and Destiny receivers.
    const PRODUCTS: [&str; 4] = ["pid_220e", "pid_2212", "pid_2216", "pid_2236"];

    pub fn find(all: &[u16]) -> Vec<Vec<u16>> {
        let mut v = Vec::new();
        for p in all.split(|c| *c == 0) {
            let s = alloc::string::String::from_utf16_lossy(p).to_lowercase();
            if !s.contains("vid_1038") || !PRODUCTS.iter().any(|id| s.contains(id)) {
                continue;
            }
            let p: Vec<u16> = p.iter().copied().chain([0]).collect();
            if matches!(usage(&p), Some((0xFFC0, _))) {
                v.push(p);
            }
        }
        v
    }

    /// None when the headset is off or did not answer.
    pub fn level(path: &[u16]) -> Option<Level> {
        let a = ask(path)?;
        // The report number, then the echo.
        if a[1] != 0xB0 || a[2] == 1 || a[3] > 4 {
            return None;
        }
        Some(Level { name: "Arctis 7+".into(), percent: a[3] * 25, charging: a[4] == 1 })
    }

    fn ask(path: &[u16]) -> Option<[u8; 65]> {
        unsafe {
            let h = CreateFileW(path.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, null_mut());
            if h == INVALID_HANDLE_VALUE {
                return None;
            }
            let (mut q, mut a, mut n) = ([0u8; 65], [0u8; 65], 0);
            q[1] = 0xB0;
            let mut o: OVERLAPPED = zeroed();
            o.hEvent = CreateEventW(null(), 1, 0, null());
            // Listening before asking: nothing said before is kept for us.
            let mut heard = ReadFile(h, a.as_mut_ptr(), 65, null_mut(), &mut o) != 0 || GetLastError() == ERROR_IO_PENDING;
            if heard {
                let mut w: OVERLAPPED = zeroed();
                w.hEvent = CreateEventW(null(), 1, 0, null());
                let sent = WriteFile(h, q.as_ptr(), 65, null_mut(), &mut w) != 0 || GetLastError() == ERROR_IO_PENDING;
                heard = sent && GetOverlappedResult(h, &w, &mut n, 1) != 0;
                CloseHandle(w.hEvent);
                // Something else may talk to it too, SteelSeries' own program: a few answers at most, for 300 ms.
                for _ in 0..4 {
                    if !heard || WaitForSingleObject(o.hEvent, 300) != WAIT_OBJECT_0 || GetOverlappedResult(h, &o, &mut n, 0) == 0 {
                        heard = false;
                        break;
                    }
                    if a[1] == 0xB0 {
                        break;
                    }
                    heard = ReadFile(h, a.as_mut_ptr(), 65, null_mut(), &mut o) != 0 || GetLastError() == ERROR_IO_PENDING;
                }
                if !heard {
                    CancelIoEx(h, &o);
                    GetOverlappedResult(h, &o, &mut n, 1);
                }
            }
            CloseHandle(o.hEvent);
            CloseHandle(h);
            (heard && a[1] == 0xB0).then_some(a)
        }
    }
}