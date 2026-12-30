//! How busy the computer is, once a second while the panel is open. What was seen stays for the next time.
use crate::{net, sys};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_void};
use core::mem::{size_of, transmute, zeroed};
use core::ptr::null_mut;
use umbreon_ui::control::Machine;
use umbreon_ui::icons;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::ProcessStatus::*;
use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows_sys::Win32::System::SystemInformation::*;
use windows_sys::Win32::System::Threading::GetSystemTimes;
use windows_sys::{s, w};

/// What the graphs show: this many seconds.
const LONG: usize = 120;
const CPU: usize = 0;
const MEMORY: usize = 2;
const GPU: usize = 3;
const VIDEO: usize = 4;
const HEAT: usize = 5;
const DOWN: usize = 6;
const UP: usize = 7;

type Card = *mut c_void;

/// NVIDIA's own library, which comes with the driver. Loaded only while the panel is open: it keeps the card awake.
struct Nvidia {
    dll: HMODULE,
    card: Card,
    used: unsafe extern "C" fn(Card, *mut [u32; 2]) -> i32,
    memory: unsafe extern "C" fn(Card, *mut [u64; 3]) -> i32,
    heat: unsafe extern "C" fn(Card, i32, *mut u32) -> i32,
    name: String,
    end: unsafe extern "C" fn() -> i32,
}

impl Nvidia {
    fn new() -> Option<Nvidia> {
        unsafe {
            let dll = LoadLibraryExW(w!("nvml.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if dll.is_null() {
                return None;
            }
            let get = |n| GetProcAddress(dll, n);
            let all = (|| {
                let start: unsafe extern "C" fn() -> i32 = transmute(get(s!("nvmlInit_v2"))?);
                let find: unsafe extern "C" fn(u32, *mut Card) -> i32 = transmute(get(s!("nvmlDeviceGetHandleByIndex_v2"))?);
                let named: unsafe extern "C" fn(Card, *mut c_char, u32) -> i32 = transmute(get(s!("nvmlDeviceGetName"))?);
                let mut card = null_mut();
                if start() != 0 || find(0, &mut card) != 0 {
                    return None;
                }
                let mut b = [0u8; 96];
                named(card, b.as_mut_ptr().cast(), 96);
                let n = b.iter().position(|c| *c == 0).unwrap_or(0);
                Some(Nvidia {
                    dll,
                    card,
                    used: transmute(get(s!("nvmlDeviceGetUtilizationRates"))?),
                    memory: transmute(get(s!("nvmlDeviceGetMemoryInfo"))?),
                    heat: transmute(get(s!("nvmlDeviceGetTemperature"))?),
                    name: String::from_utf8_lossy(&b[..n]).into_owned(),
                    end: transmute(get(s!("nvmlShutdown"))?),
                })
            })();
            if all.is_none() {
                FreeLibrary(dll);
            }
            all
        }
    }
}

impl Drop for Nvidia {
    fn drop(&mut self) {
        unsafe {
            (self.end)();
            FreeLibrary(self.dll);
        }
    }
}

#[derive(Default)]
pub struct Watch {
    seen: [Vec<f32>; 8],
    what: Option<[String; 6]>,
    ticks: (u64, u64),
    card: Option<Nvidia>,
    asked: bool,
}

fn gib(b: u64) -> f64 {
    b as f64 / (1u64 << 30) as f64
}

pub fn uptime() -> u64 {
    unsafe { GetTickCount64() / 1000 }
}

/// "3 minutes", "2 hours 5 minutes".
pub fn long(s: u64) -> String {
    let unit = |n: u64, name: &str| (n > 0).then(|| format!("{n} {name}{}", if n == 1 { "" } else { "s" }));
    let v: Vec<String> = [unit(s / 86400, "day"), unit(s / 3600 % 24, "hour"), unit(s / 60 % 60, "minute")].into_iter().flatten().collect();
    if v.is_empty() { "<1m".into() } else { v.join(" ") }
}

const VERSION: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";

/// "Windows 11 25H2", "10.0.26200".
pub fn windows() -> (String, String) {
    let build = sys::registry(HKEY_LOCAL_MACHINE, VERSION, "CurrentBuild").unwrap_or_default();
    // Windows 11 still says 10 in its own name.
    let n = if build.parse::<u32>().unwrap_or(0) >= 22000 { 11 } else { 10 };
    let which = sys::registry(HKEY_LOCAL_MACHINE, VERSION, "DisplayVersion").unwrap_or_default();
    (format!("Windows {n} {which}").trim().into(), format!("10.0.{build}"))
}

impl Watch {
    /// The panel closed: nothing is asked for any more.
    pub fn rest(&mut self) {
        (self.card, self.asked, self.ticks) = (None, false, (0, 0));
    }

    fn cpu(&mut self) -> Option<f32> {
        unsafe {
            let (mut idle, mut kernel, mut user): (FILETIME, FILETIME, FILETIME) = zeroed();
            GetSystemTimes(&mut idle, &mut kernel, &mut user);
            let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
            // The kernel's time counts the idle one.
            let now = (n(idle), n(kernel) + n(user));
            let was = core::mem::replace(&mut self.ticks, now);
            let all = now.1 - was.1;
            (was.1 > 0 && all > 0).then(|| 1.0 - (now.0 - was.0) as f32 / all as f32)
        }
    }

    fn what(&mut self) -> [String; 6] {
        let card = self.card.as_ref().map(|c| c.name.clone());
        self.what
            .get_or_insert_with(|| {
                let cpu = sys::registry(HKEY_LOCAL_MACHINE, "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "ProcessorNameString").unwrap_or_default();
                let class = "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\0000";
                let gpu = card.or_else(|| sys::registry(HKEY_LOCAL_MACHINE, class, "DriverDesc")).unwrap_or_default();
                let (os, kernel) = windows();
                [cpu.trim().into(), gpu, os, format!("NT {kernel}"), format!("Umbreon {}", env!("CARGO_PKG_VERSION")), String::new()]
            })
            .clone()
    }

    /// Everything the page shows, once more.
    pub fn look(&mut self, l: Option<&net::Link>, m: &mut Machine, now: f32) {
        if !core::mem::replace(&mut self.asked, true) {
            self.card = Nvidia::new();
        }
        let add = |s: &mut Self, n: usize, v: Option<f32>| {
            let l = &mut s.seen[n];
            if let Some(v) = v {
                if l.is_empty() {
                    l.resize(LONG, 0.0);
                }
                l.remove(0);
                l.push(v);
            }
        };
        let v = &mut m.values;
        let cpu = self.cpu();
        add(self, CPU, cpu);
        if let Some(c) = cpu {
            v[CPU] = format!("{:.0}%", c * 100.0);
        }
        unsafe {
            let mut s = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..zeroed() };
            GlobalMemoryStatusEx(&mut s);
            let used = s.ullTotalPhys - s.ullAvailPhys;
            let part = used as f32 / s.ullTotalPhys.max(1) as f32;
            add(self, MEMORY, Some(part));
            v[MEMORY] = format!("{:.1} GiB · {:.0}%", gib(used), part * 100.0);

            if let Some(c) = &self.card {
                let (mut use_, mut mem, mut heat) = ([0u32; 2], [0u64; 3], 0u32);
                let ok = ((c.used)(c.card, &mut use_) == 0, (c.memory)(c.card, &mut mem) == 0, (c.heat)(c.card, 0, &mut heat) == 0);
                add(self, GPU, ok.0.then_some(use_[0] as f32 / 100.0));
                // Total, free, used.
                add(self, VIDEO, ok.1.then(|| mem[2] as f32 / mem[0].max(1) as f32));
                add(self, HEAT, ok.2.then_some(heat as f32));
                v[GPU] = if ok.0 { format!("{}%", use_[0]) } else { String::new() };
                v[VIDEO] = if ok.1 { format!("{:.1} GiB", gib(mem[2])) } else { String::new() };
                v[HEAT] = if ok.2 { format!("{heat}°C") } else { String::new() };
            }

            let speed = l.and_then(net::speed);
            add(self, DOWN, speed.map(|s| s.0 as f32));
            add(self, UP, speed.map(|s| s.1 as f32));
            let (down, up) = speed.unwrap_or((0.0, 0.0));
            (v[DOWN], v[UP]) = (net::per_second(down), net::per_second(up));

            m.use_.clear();
            let mut p: PERFORMANCE_INFORMATION = zeroed();
            K32GetPerformanceInfo(&mut p, size_of::<PERFORMANCE_INFORMATION>() as u32);
            m.use_.push((icons::ACTIVITY, "Processes".into(), format!("{} · {} threads", p.ProcessCount, p.ThreadCount)));
            m.use_.push((icons::MEMORY, "RAM".into(), format!("{:.1} / {:.1} GiB", gib(used), gib(s.ullTotalPhys))));
            let mut swap = (0u64, 0u64);
            unsafe extern "system" fn file(c: *mut c_void, i: *mut ENUM_PAGE_FILE_INFORMATION, _: *const u16) -> i32 {
                unsafe {
                    let s = &mut *c.cast::<(u64, u64)>();
                    (s.0, s.1) = (s.0 + (*i).TotalInUse as u64, s.1 + (*i).TotalSize as u64);
                }
                1
            }
            K32EnumPageFilesW(Some(file), (&raw mut swap).cast());
            if swap.1 > 0 {
                let page = p.PageSize as u64;
                m.use_.push((icons::ARROWS_EXCHANGE, "Swap".into(), format!("{:.1} / {:.1} GiB", gib(swap.0 * page), gib(swap.1 * page))));
            }
            let drives = GetLogicalDrives();
            for n in (0..26).filter(|n| drives >> n & 1 != 0) {
                let root = [b'A' as u16 + n, b':' as u16, b'\\' as u16, 0];
                let (mut free, mut all) = (0, 0);
                // 3: a disk that stays. Asking another kind could make it spin or wait for the network.
                if m.use_.len() < 7 && GetDriveTypeW(root.as_ptr()) == 3 && GetDiskFreeSpaceExW(root.as_ptr(), null_mut(), &mut all, &mut free) != 0 {
                    let (used, mut a, mut unit) = (all - free, all as f64 / 1e9, "GB");
                    let mut u = used as f64 / 1e9;
                    if a >= 1000.0 {
                        (a, u, unit) = (a / 1000.0, u / 1000.0, "TB");
                    }
                    let name = format!("{}:", (b'A' + n as u8) as char);
                    m.use_.push((icons::STORAGE, name, format!("{u:.1} / {a:.1} {unit} ({:.0}%)", used as f64 * 100.0 / all.max(1) as f64)));
                }
            }
        }
        m.what = self.what();
        let days = sys::registry_number(HKEY_LOCAL_MACHINE, VERSION, "InstallDate").map(|t| unsafe {
            let mut f = zeroed();
            GetSystemTimeAsFileTime(&mut f);
            // Seconds since 1970, from tenths of microseconds since 1601.
            let now = ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) / 10_000_000 - 11_644_473_600;
            now.saturating_sub(t as u64) / 86400
        });
        m.what[5] = format!("Up {} · {}", long(uptime()), days.map_or(String::new(), |d| if d == 1 { "1 day".into() } else { format!("{d} days") }));

        // Heights: parts of the whole, but for heat and speed, which have their own scale.
        let top = |l: &[f32], least: f32| l.iter().copied().fold(least, f32::max);
        let (hot, fast) = (top(&self.seen[HEAT], 80.0), top(&self.seen[DOWN], 10_000.0).max(top(&self.seen[UP], 10_000.0)));
        for (n, l) in self.seen.iter().enumerate() {
            m.lines[n] = l
                .iter()
                .map(|v| match n {
                    HEAT => ((v - 30.0) / (hot - 30.0)).clamp(0.0, 1.0),
                    DOWN | UP => v / fast,
                    _ => *v,
                })
                .collect();
        }
        m.since = now;
    }
}
