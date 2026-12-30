//! The switches: stay awake, warm colours, no notifications, how hard the PC works.
use crate::audio::{Obj, release, slot};
use crate::sys;
use crate::sys::late;
use alloc::vec::Vec;
use core::mem::transmute;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, Ordering::*};
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::Power::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::core::GUID;

static mut AWAKE: bool = false;

pub fn awake() -> bool {
    unsafe { AWAKE }
}

/// The screen and the PC do not go to sleep. Ends with the thread that asked for it.
pub fn stay_awake(on: bool) {
    unsafe {
        AWAKE = on;
        SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS });
    }
}

const NIGHT: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\CloudStore\\Store\\DefaultAccount\\Current\\default$windows.data.bluelightreduction.bluelightreductionstate\\windows.data.bluelightreduction.bluelightreductionstate";

/// Windows keeps night light's state as bytes, and has no other way to change it.
fn night_bytes() -> Option<Vec<u8>> {
    unsafe {
        let (mut b, mut n) = (alloc::vec![0u8; 200], 200);
        let e = RegGetValueW(HKEY_CURRENT_USER, sys::wide(NIGHT).as_ptr(), windows_sys::w!("Data"), RRF_RT_REG_BINARY, null_mut(), b.as_mut_ptr().cast(), &mut n);
        b.truncate(n as usize);
        (e == 0 && n > 24).then_some(b)
    }
}

pub fn night() -> bool {
    night_bytes().is_some_and(|b| b[18] == 0x15)
}

pub fn set_night(on: bool) {
    /// Seven bits a byte, low ones first.
    fn packed(b: &mut Vec<u8>, mut v: u64) {
        while v > 127 {
            b.push(v as u8 | 0x80);
            v >>= 7;
        }
        b.push(v as u8);
    }
    let when = unsafe {
        let mut t = core::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime(&mut t);
        (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
    };
    // The state with its own date, inside a letter with the date it was sent. "On" is two more bytes.
    let mut state = alloc::vec![0x43, 0x42, 0x01, 0x00];
    if on {
        state.extend([0x10, 0x00]);
    }
    state.extend([0xD0, 0x0A, 0x02, 0xC6, 0x14]);
    packed(&mut state, when);
    state.push(0);
    let mut b = alloc::vec![0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x06];
    packed(&mut b, when / 10_000_000 - 11_644_473_600);
    b.extend([0x2A, 0x2B, 0x0E, state.len() as u8]);
    b.extend(state);
    b.extend([0, 0, 0]);
    unsafe {
        let mut k = null_mut();
        if RegCreateKeyExW(HKEY_CURRENT_USER, sys::wide(NIGHT).as_ptr(), 0, null_mut(), 0, KEY_SET_VALUE, null_mut(), &mut k, null_mut()) == 0 {
            RegSetValueExW(k, windows_sys::w!("Data"), 0, REG_BINARY, b.as_ptr(), b.len() as u32);
            RegCloseKey(k);
        }
    }
}

/// Saver, balanced, performance: Windows' "power mode".
const MODES: [GUID; 3] =
    [GUID::from_u128(0x961CC777_2547_4F9D_8174_7D86181B8A7A), GUID::from_u128(0), GUID::from_u128(0xDED574B5_45A0_4F42_8737_46345C09C238)];

pub fn power() -> Option<u8> {
    let f = late!("powrprof.dll", "PowerGetEffectiveOverlayScheme", unsafe extern "system" fn(*mut GUID) -> u32)?;
    let mut g = GUID::from_u128(0);
    if unsafe { f(&mut g) } != 0 {
        return None;
    }
    let same = |a: &GUID| a.data1 == g.data1 && a.data2 == g.data2;
    Some(MODES.iter().position(same).unwrap_or(1) as u8)
}

pub fn set_power(n: u8) {
    if let Some(f) = late!("powrprof.dll", "PowerSetActiveOverlayScheme", unsafe extern "system" fn(GUID) -> u32) {
        let e = unsafe { f(MODES[n.min(2) as usize]) };
        if e != 0 {
            note!("mode d'alimentation refusé, code {e}\r\n");
        }
    }
}

/// Windows' own "do not disturb". There is no official way: this is the object its settings use.
fn hours<R>(f: impl FnOnce(Obj) -> Option<R>) -> Option<R> {
    const HOURS: GUID = GUID::from_u128(0xF53321FA_34F8_4B7F_B9A3_361877CB94CF);
    const IHOURS: GUID = GUID::from_u128(0x6BFF4732_81EC_4FFB_AE67_B6C1BC29631F);
    unsafe {
        let mut o = null_mut();
        let e = CoCreateInstance(&HOURS, null_mut(), CLSCTX_ALL, &IHOURS, &mut o);
        if e < 0 {
            note!("ne pas déranger inaccessible, code {e:#x}\r\n");
            return None;
        }
        let r = f(o);
        release(o);
        r
    }
}

fn quiet() -> Option<bool> {
    hours(|o| unsafe {
        let get: unsafe extern "system" fn(Obj, *mut *mut u16) -> i32 = transmute(slot(o, 3));
        let mut p = null_mut();
        if get(o, &mut p) < 0 || p.is_null() {
            return None;
        }
        let n = (0..200).take_while(|i| *p.add(*i) != 0).count();
        let s = sys::narrow(core::slice::from_raw_parts(p, n));
        CoTaskMemFree(p.cast());
        Some(!s.ends_with("Unrestricted"))
    })
}

/// How much Windows shows by itself.
#[derive(Clone, Copy, PartialEq)]
enum Lets {
    All,
    /// What the user calls "do not disturb".
    Some,
    Alarms,
}

fn let_through(l: Lets) -> bool {
    hours(|o| unsafe {
        let set: unsafe extern "system" fn(Obj, *const u16) -> i32 = transmute(slot(o, 4));
        let name = match l {
            Lets::All => windows_sys::w!("Microsoft.QuietHoursProfile.Unrestricted"),
            Lets::Some => windows_sys::w!("Microsoft.QuietHoursProfile.PriorityOnly"),
            Lets::Alarms => windows_sys::w!("Microsoft.QuietHoursProfile.AlarmsOnly"),
        };
        (set(o, name) >= 0).then_some(())
    })
    .is_some()
}

/// What the user wants once Windows shows notifications again: "1" for quiet. It is there only while we show them.
const WISH: &str = "quiet.txt";
static HUSHED: AtomicBool = AtomicBool::new(false);

/// Windows shows no notification any more, we do. Returns whether the user wants none at all.
pub fn hush() -> bool {
    let at = sys::local(WISH);
    // Still there: the last time ended badly, and what Windows says now is our doing.
    let want = sys::read(&at).map_or_else(|| quiet() == Some(true), |s| s.trim() == "1");
    wish(want);
    HUSHED.store(let_through(Lets::Alarms), Release);
    want
}

pub fn hushed() -> bool {
    HUSHED.load(Acquire)
}

pub fn wish(on: bool) {
    sys::write(&sys::local(WISH), if on { "1" } else { "0" });
}

/// As the user wants it, without us.
pub fn unhush() {
    let at = sys::local(WISH);
    if let Some(s) = sys::read(&at) {
        unsafe {
            CoInitializeEx(core::ptr::null(), COINIT_MULTITHREADED as u32);
            let_through(if s.trim() == "1" { Lets::Some } else { Lets::All });
            windows_sys::Win32::Storage::FileSystem::DeleteFileW(at.as_ptr());
        }
    }
}
