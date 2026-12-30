//! Screens: their names, and how bright they are. Outside screens obey through their own cable, which is slow.
use crate::{bar, later, sys};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::{size_of, transmute, zeroed};
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use umbreon_ui::control::Screen;
use umbreon_ui::osd::Note;
use umbreon_ui::prefs::{self, S};
use umbreon_win::{clock::micros, screen};
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::{s, w};

/// A handle, then a name.
#[repr(C, packed)]
#[derive(Clone, Copy)]
struct Physical(HANDLE, [u16; 128]);

struct Ddc {
    count: unsafe extern "system" fn(HMONITOR, *mut u32) -> i32,
    open: unsafe extern "system" fn(HMONITOR, u32, *mut Physical) -> i32,
    close: unsafe extern "system" fn(u32, *const Physical) -> i32,
    get: unsafe extern "system" fn(HANDLE, *mut u32, *mut u32, *mut u32) -> i32,
    set: unsafe extern "system" fn(HANDLE, u32) -> i32,
}

fn ddc() -> Option<Ddc> {
    unsafe {
        let d = LoadLibraryExW(w!("dxva2.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        Some(Ddc {
            count: transmute(GetProcAddress(d, s!("GetNumberOfPhysicalMonitorsFromHMONITOR"))?),
            open: transmute(GetProcAddress(d, s!("GetPhysicalMonitorsFromHMONITOR"))?),
            close: transmute(GetProcAddress(d, s!("DestroyPhysicalMonitors"))?),
            get: transmute(GetProcAddress(d, s!("GetMonitorBrightness"))?),
            set: transmute(GetProcAddress(d, s!("SetMonitorBrightness"))?),
        })
    }
}

fn with<R>(m: HMONITOR, f: impl FnOnce(&Ddc, HANDLE) -> Option<R>) -> Option<R> {
    unsafe {
        let d = ddc()?;
        let mut n = 0;
        if (d.count)(m, &mut n) == 0 || n == 0 {
            return None;
        }
        let mut all: Vec<Physical> = alloc::vec![zeroed(); n as usize];
        if (d.open)(m, n, all.as_mut_ptr()) == 0 {
            return None;
        }
        let r = f(&d, all[0].0);
        (d.close)(n, all.as_ptr());
        r
    }
}

/// Screens in Windows' order: which, "\\.\DISPLAY1", where.
fn all() -> Vec<(HMONITOR, [u16; 32], RECT)> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> i32 {
        unsafe {
            let mut i: MONITORINFOEXW = zeroed();
            i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(m, (&raw mut i).cast()) != 0 {
                (*(p as *mut Vec<_>)).push((m, i.szDevice, i.monitorInfo.rcMonitor));
            }
        }
        1
    }
    let mut v = Vec::new();
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(each), &raw mut v as LPARAM) };
    v
}

/// The maker's name for the screen on this output: "DELL U2720Q".
fn name(device: &[u16; 32]) -> Option<String> {
    unsafe {
        let (mut np, mut nm) = (0, 0);
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm);
        let (mut paths, mut modes): (Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>) = (alloc::vec![zeroed(); np as usize], alloc::vec![zeroed(); nm as usize]);
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), null_mut()) != 0 {
            return None;
        }
        for p in &paths[..np as usize] {
            let mut s: DISPLAYCONFIG_SOURCE_DEVICE_NAME = zeroed();
            s.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32, adapterId: p.sourceInfo.adapterId, id: p.sourceInfo.id };
            if DisplayConfigGetDeviceInfo(&mut s.header) != 0 || s.viewGdiDeviceName != *device {
                continue;
            }
            let mut t: DISPLAYCONFIG_TARGET_DEVICE_NAME = zeroed();
            t.header = DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32, adapterId: p.targetInfo.adapterId, id: p.targetInfo.id };
            if DisplayConfigGetDeviceInfo(&mut t.header) == 0 {
                return Some(sys::narrow(&t.monitorFriendlyDeviceName)).filter(|n| !n.is_empty());
            }
        }
        None
    }
}

/// What people call them. Two alike get a number.
pub fn names(devices: &[[u16; 32]]) -> Vec<String> {
    let v: Vec<String> = devices.iter().map(|d| name(d).unwrap_or_else(|| sys::narrow(d).trim_start_matches("\\\\.\\").into())).collect();
    let count = |t: &[String], n: &String| t.iter().filter(|o| *o == n).count();
    v.iter().enumerate().map(|(i, n)| if count(&v, n) > 1 { format!("{n} {}", count(&v[..=i], n)) } else { n.clone() }).collect()
}

/// Names and sizes. How bright: later, each screen takes its time to answer.
pub fn screens() -> Vec<Screen> {
    let all = all();
    let devices: Vec<[u16; 32]> = all.iter().map(|a| a.1).collect();
    all.iter()
        .zip(names(&devices))
        .map(|((m, _, r), name)| {
            let (mut dx, mut dy) = (96, 96);
            unsafe { GetDpiForMonitor(*m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
            Screen {
                name,
                detail: format!("{}x{} @ {}%", r.right - r.left, r.bottom - r.top, (dx * 100 + 48) / 96),
                light: None,
            }
        })
        .collect()
}

/// Asks each screen. Slow.
pub fn read() -> Vec<Option<f32>> {
    all().iter().map(|a| ask(a.0)).collect()
}

fn ask(m: HMONITOR) -> Option<f32> {
    with(m, |d, h| {
        let (mut low, mut now, mut high) = (0, 0, 0);
        (unsafe { (d.get)(h, &mut low, &mut now, &mut high) } != 0 && high > low).then(|| (now - low) as f32 / (high - low) as f32)
    })
}

/// What the keys last made of a screen, where it is and when. It has its own buttons too: after a while, it is asked again.
struct Made {
    at: (i32, i32),
    light: f32,
    when: i64,
}

const TRUST: i64 = 10_000_000;

static mut MADE: Option<Made> = None;
/// What was asked for while a screen takes its time to say how bright it is.
static mut MORE: Option<f32> = None;

/// The one the bar shows, and the others if they follow: all of them take this.
fn all_take(n: usize, v: f32) {
    bar::light(Some(v));
    if prefs::on(S::LightAll) {
        (0..all().len()).for_each(|i| one(i, v));
    } else {
        one(n, v);
    }
}

/// Brighter or darker by this much, on the monitor of that number for the window manager.
pub fn step(out: usize, by: f32) {
    let m = screen::read();
    let Some(at) = m.rect[..m.n].get(out).map(|r| (r.l, r.t)) else { return };
    let all = all();
    let Some(n) = all.iter().position(|a| (a.2.left, a.2.top) == at) else { return };
    let (made, more) = unsafe { (&mut *(&raw mut MADE), &mut *(&raw mut MORE)) };
    if let Some(m) = made.as_mut().filter(|m| m.at == at && micros() - m.when < TRUST) {
        m.light = whole(m.light + by);
        m.when = micros();
        set(n, m.light);
        return bar::note(Note::light(m.light));
    }
    if let Some(more) = more {
        *more += by;
        return;
    }
    *more = Some(by);
    let m = all[n].0 as isize;
    later::run(
        move || ask(m as HMONITOR),
        move |light| {
            let (made, by) = unsafe { (&mut *(&raw mut MADE), (*(&raw mut MORE)).take().unwrap_or(0.0)) };
            let Some(light) = light else { return note!("brightness: this monitor cannot be set through its cable\r\n") };
            let light = whole(light + by);
            *made = Some(Made { at, light, when: micros() });
            set(n, light);
            bar::note(Note::light(light));
        },
    );
}

/// On whole percents, and not darker than someone wants.
fn whole(v: f32) -> f32 {
    (v.clamp(prefs::num(S::LightLeast), 1.0) * 100.0 + 0.5) as i32 as f32 / 100.0
}

/// Wanted brightness of each screen, in thousandths. A slider moves faster than screens answer: only the last value counts.
static WANTED: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];
static SETTING: [AtomicBool; 8] = [const { AtomicBool::new(false) }; 8];

pub fn set(n: usize, v: f32) {
    all_take(n, v.clamp(prefs::num(S::LightLeast), 1.0));
}

/// All of them take this: the hour wants it.
pub fn every(v: f32) {
    let v = whole(v);
    bar::light(Some(v));
    (0..all().len()).for_each(|i| one(i, v));
}

fn one(n: usize, v: f32) {
    let Some(w) = WANTED.get(n) else { return };
    w.store((v.clamp(0.0, 1.0) * 1000.0) as u32, Release);
    if SETTING[n].swap(true, AcqRel) {
        return;
    }
    later::run(
        move || {
            SETTING[n].store(false, Release);
            let Some((m, ..)) = all().get(n).copied() else { return };
            with(m, |d, h| unsafe {
                let (mut low, mut now, mut high) = (0, 0, 0);
                if (d.get)(h, &mut low, &mut now, &mut high) != 0 {
                    (d.set)(h, low + (high - low) * WANTED[n].load(Acquire) / 1000);
                }
                Some(())
            });
        },
        |_| {},
    );
}

