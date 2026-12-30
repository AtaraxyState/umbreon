//! Monitors: reading them, and moving them in the desktop without saving the change.
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use strip_core::{Rect, desk::MAX};
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

#[derive(Clone, Copy)]
pub struct Mons {
    pub n: usize,
    pub rect: [Rect; MAX],
    pub work: [Rect; MAX],
    pub dpi: [u32; MAX],
    pub hz: [u32; MAX],
    /// Windows' own name, "\\.\DISPLAY1".
    pub dev: [[u16; 32]; MAX],
    pub primary: usize,
}

pub fn rect(r: &RECT) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, p: LPARAM) -> i32 {
    unsafe {
        let m = &mut *(p as *mut Mons);
        let mut i: MONITORINFOEXW = zeroed();
        i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if m.n == MAX || GetMonitorInfoW(h, (&raw mut i).cast()) == 0 {
            return 1;
        }
        let k = m.n;
        m.rect[k] = rect(&i.monitorInfo.rcMonitor);
        m.work[k] = rect(&i.monitorInfo.rcWork);
        if i.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0 {
            m.primary = k;
        }
        let (mut x, mut y) = (96, 96);
        GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        m.dpi[k] = x;
        let mut d = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..zeroed() };
        EnumDisplaySettingsW(i.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut d);
        m.dev[k] = i.szDevice;
        m.hz[k] = if d.dmDisplayFrequency > 1 { d.dmDisplayFrequency } else { 60 };
        m.n += 1;
        1
    }
}

/// How high one of `Mons::dev` really is, in millimetres. 0 when it does not say.
pub fn high(dev: &[u16; 32], r: &Rect) -> i32 {
    unsafe {
        let dc = CreateDCW(dev.as_ptr(), dev.as_ptr(), null(), null());
        if dc.is_null() {
            return 0;
        }
        let (w, h) = (GetDeviceCaps(dc, HORZSIZE as i32), GetDeviceCaps(dc, VERTSIZE as i32));
        DeleteDC(dc);
        // Turned on its side: it may tell its size as if it were not.
        if (w > h) == (r.w() > r.h()) { h } else { w }
    }
}

pub fn read() -> Mons {
    unsafe {
        let mut m: Mons = zeroed();
        EnumDisplayMonitors(null_mut(), null(), Some(each), &raw mut m as LPARAM);
        m
    }
}

/// The name on the monitor's label ("DELL S2721DS") for one of `Mons::dev`. Length 0 when Windows does not know it.
pub fn label(dev: &[u16; 32]) -> ([u16; 64], usize) {
    let c = Config::read();
    for p in &c.paths[..c.np as usize] {
        unsafe {
            let mut s: DISPLAYCONFIG_SOURCE_DEVICE_NAME = zeroed();
            s.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                adapterId: p.sourceInfo.adapterId,
                id: p.sourceInfo.id,
            };
            let mut t: DISPLAYCONFIG_TARGET_DEVICE_NAME = zeroed();
            t.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                adapterId: p.targetInfo.adapterId,
                id: p.targetInfo.id,
            };
            if DisplayConfigGetDeviceInfo(&mut s.header) == 0 && s.viewGdiDeviceName == *dev && DisplayConfigGetDeviceInfo(&mut t.header) == 0 {
                let name = t.monitorFriendlyDeviceName;
                return (name, name.iter().position(|&c| c == 0).unwrap_or(64));
            }
        }
    }
    ([0; 64], 0)
}

pub struct Config {
    np: u32,
    nm: u32,
    paths: [DISPLAYCONFIG_PATH_INFO; MAX],
    modes: [DISPLAYCONFIG_MODE_INFO; MAX * 3],
}

impl Config {
    pub const EMPTY: Config = unsafe { zeroed() };

    pub fn read() -> Config {
        let mut c = Config::EMPTY;
        (c.np, c.nm) = (c.paths.len() as u32, c.modes.len() as u32);
        let r = unsafe {
            QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut c.np, c.paths.as_mut_ptr(), &mut c.nm, c.modes.as_mut_ptr(), null_mut())
        };
        if r != ERROR_SUCCESS {
            c.np = 0;
        }
        c
    }

    /// To keep in a file, for whoever has to put it back.
    pub fn bytes(&self) -> &[u8] {
        unsafe { core::slice::from_raw_parts((&raw const *self).cast(), size_of::<Config>()) }
    }

    /// What such a file says, if it is about the monitors there are now: Windows numbers them anew at each start.
    pub fn kept(b: &[u8]) -> Option<Config> {
        if b.len() != size_of::<Config>() {
            return None;
        }
        let (mut c, now) = (Config::EMPTY, Config::read());
        unsafe { core::ptr::copy_nonoverlapping(b.as_ptr(), (&raw mut c).cast(), b.len()) };
        let id = |c: &Config, i: usize| {
            let t = &c.paths[i].targetInfo;
            (t.adapterId.LowPart, t.adapterId.HighPart, t.id)
        };
        let n = now.np as usize;
        (n != 0 && c.np == now.np && c.nm as usize <= MAX * 3 && (0..n).all(|i| (0..n).any(|j| id(&c, i) == id(&now, j)))).then_some(c)
    }

    /// Without SDC_SAVE_TO_DATABASE: signing out or restarting brings the saved layout back.
    fn apply(&self) -> i32 {
        if self.np == 0 {
            return -1;
        }
        unsafe {
            SetDisplayConfig(self.np, self.paths.as_ptr(), self.nm, self.modes.as_ptr(), SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG)
        }
    }
}

/// Moves each monitor from `from[i]` to `to[i]`. Returns the Windows error code, 0 when it worked.
pub fn arrange(from: &[Rect], to: &[Rect]) -> i32 {
    let mut c = Config::read();
    for m in c.modes.iter_mut().take(c.nm as usize) {
        if m.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
            continue;
        }
        let p = unsafe { &mut m.Anonymous.sourceMode.position };
        if let Some(i) = from.iter().position(|r| (r.l, r.t) == (p.x, p.y)) {
            (p.x, p.y) = (to[i].l, to[i].t);
        }
    }
    c.apply()
}

/// Back to `before`; if Windows refuses it, back to the layout Windows itself has saved.
pub fn restore(before: &Config) {
    if before.np != 0 && before.apply() != 0 {
        unsafe { SetDisplayConfig(0, null(), 0, null(), SDC_APPLY | SDC_USE_DATABASE_CURRENT) };
    }
}
