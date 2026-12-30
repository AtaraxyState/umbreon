//! The system monitor on the bar: processor, memory, graphics card and network, and one process the settings name. Measured
//! once a second, only while the widget is on a bar that shows. No process is opened: one question to the kernel gives them
//! all, as Task Manager does.
use crate::sys;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use umbreon_ui::bar::{Sysmon, short_bytes};
use umbreon_ui::prefs::{self, S};
use umbreon_win::clock::micros;
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{GetActiveProcessorCount, GetSystemTimes};

/// What a process used until the last look.
#[derive(Clone, Copy)]
struct Was {
    pid: usize,
    born: i64,
    cpu: i64,
}

/// A program, all its processes together.
#[derive(Clone)]
pub struct Use {
    pub name: String,
    pub cpu: f32,
    pub ram: u64,
}

struct State {
    ticks: (u64, u64),
    when: i64,
    was: Vec<Was>,
    buf: Vec<u8>,
    gpu: Option<Gpu>,
    net: (u32, u64, u64, i64),
    top: Vec<Use>,
}

static mut STATE: Option<State> = None;

fn state() -> &'static mut State {
    unsafe {
        (*(&raw mut STATE)).get_or_insert_with(|| State { ticks: (0, 0), when: 0, was: Vec::new(), buf: Vec::new(), gpu: if prefs::on(S::MonGpu) { Gpu::new() } else { None }, net: (0, 0, 0, 0), top: Vec::new() })
    }
}

/// Nothing is watched any more: what was kept goes.
pub fn rest() {
    unsafe { *(&raw mut STATE) = None };
}

/// The programs that use the processor most, from the last look.
pub fn top() -> Vec<Use> {
    unsafe { (*(&raw const STATE)).as_ref().map_or(Vec::new(), |s| s.top.clone()) }
}

/// The busiest programs now, for the control centre: name, share, memory.
pub fn programs() -> Vec<(String, f32, u64)> {
    let s = state();
    processes(s, "");
    s.top.iter().map(|p| (p.name.clone(), p.cpu, p.ram)).collect()
}

/// "valorant" for "VALORANT.exe", "Valorant", "valorant.EXE".
fn plain(name: &str) -> String {
    let n = name.trim().to_lowercase();
    n.strip_suffix(".exe").map(String::from).unwrap_or(n)
}

/// One more look. `link`: the network interface in use.
pub fn look(link: u32) -> Sysmon {
    let s = state();
    let mut m = Sysmon::default();
    unsafe {
        let (mut idle, mut kernel, mut user): (FILETIME, FILETIME, FILETIME) = zeroed();
        GetSystemTimes(&mut idle, &mut kernel, &mut user);
        let n = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        let now = (n(idle), n(kernel) + n(user));
        let was = core::mem::replace(&mut s.ticks, now);
        let all = now.1.saturating_sub(was.1);
        if was.1 > 0 && all > 0 {
            m.cpu = (1.0 - now.0.saturating_sub(was.0) as f32 / all as f32).clamp(0.0, 1.0);
        }
        let mut r = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..zeroed() };
        GlobalMemoryStatusEx(&mut r);
        m.ram = (r.ullTotalPhys - r.ullAvailPhys) as f32 / r.ullTotalPhys.max(1) as f32;

        let mut row: MIB_IF_ROW2 = zeroed();
        row.InterfaceIndex = link;
        if link != 0 && GetIfEntry2(&mut row) == 0 {
            let (t, was) = (micros(), s.net);
            s.net = (link, row.InOctets, row.OutOctets, t);
            let secs = (t - was.3) as f64 / 1e6;
            if was.0 == link && (0.2..5.0).contains(&secs) {
                m.net = Some((row.InOctets.saturating_sub(was.1) as f64 / secs, row.OutOctets.saturating_sub(was.2) as f64 / secs));
            }
        }
    }
    let watched = plain(&prefs::text(S::MonProcess));
    let gpus = s.gpu.as_mut().map(Gpu::look);
    if let Some((all, _)) = &gpus {
        m.gpu = Some(*all);
    }
    let pids = processes(s, &watched);
    if !watched.is_empty()
        && let Some((cpu, ram, own)) = pids
    {
        let gpu = gpus.as_ref().map(|(_, per)| per.iter().filter(|(p, _)| own.contains(p)).map(|g| g.1).fold(0.0, f32::max));
        m.watched = Some((prefs::text(S::MonProcess).trim().trim_end_matches(".exe").into(), cpu, gpu, ram));
    }
    m
}

/// Reads every process, keeps the busiest programs, and adds up the one watched: its processor share, its memory and its
/// process ids. None when it does not run.
fn processes(s: &mut State, watched: &str) -> Option<(f32, u64, Vec<usize>)> {
    let ask = sys::late!("ntdll.dll", "NtQuerySystemInformation", unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32)?;
    const PROCESSES: u32 = 5;
    const TOO_SMALL: i32 = 0xC000_0004_u32 as i32;
    if s.buf.is_empty() {
        s.buf.resize(256 << 10, 0);
    }
    loop {
        let mut need = 0u32;
        let r = unsafe { ask(PROCESSES, s.buf.as_mut_ptr().cast(), s.buf.len() as u32, &mut need) };
        if r == TOO_SMALL && s.buf.len() < 16 << 20 {
            let more = (need as usize + (64 << 10)).max(s.buf.len() * 2);
            s.buf.resize(more, 0);
            continue;
        }
        if r < 0 {
            return None;
        }
        break;
    }
    let now = micros() * 10;
    let span = now - s.when;
    let cores = unsafe { GetActiveProcessorCount(0xFFFF) }.max(1) as f64;
    let fresh = s.when > 0 && span > 0;
    s.when = now;

    let b = &s.buf;
    let at = |o: usize, n: usize| -> u64 {
        let mut v = [0u8; 8];
        v[..n].copy_from_slice(&b[o..o + n]);
        u64::from_le_bytes(v)
    };
    let mut was = Vec::new();
    // Name, processor share, memory.
    let mut each: Vec<(String, f32, u64, usize)> = Vec::new();
    let mut o = 0usize;
    loop {
        if o + 0xD0 > b.len() {
            break;
        }
        let next = at(o, 4) as usize;
        let private = at(o + 0x08, 8);
        let born = at(o + 0x20, 8) as i64;
        let cpu = (at(o + 0x28, 8) + at(o + 0x30, 8)) as i64;
        let (len, text) = (at(o + 0x38, 2) as usize, at(o + 0x40, 8) as usize);
        let pid = at(o + 0x50, 8) as usize;
        if pid != 0 {
            let name = if text == 0 || len == 0 {
                String::from("System")
            } else {
                let w = unsafe { core::slice::from_raw_parts(text as *const u16, len / 2) };
                String::from_utf16_lossy(w)
            };
            let before = s.was.binary_search_by_key(&pid, |w| w.pid).ok().map(|n| s.was[n]).filter(|w| w.born == born);
            let share = match before {
                Some(w) if fresh => ((cpu - w.cpu).max(0) as f64 / (span as f64 * cores)) as f32,
                _ => 0.0,
            };
            was.push(Was { pid, born, cpu });
            each.push((name, share.min(1.0), private, pid));
        }
        if next == 0 {
            break;
        }
        o += next;
    }
    was.sort_unstable_by_key(|w| w.pid);
    s.was = was;

    // Programs, by their name.
    each.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let mut programs: Vec<Use> = Vec::new();
    let mut mine: Option<(f32, u64, Vec<usize>)> = None;
    for (name, cpu, ram, pid) in each {
        if !watched.is_empty() && plain(&name) == watched {
            let m = mine.get_or_insert((0.0, 0, Vec::new()));
            (m.0, m.1) = (m.0 + cpu, m.1 + ram);
            m.2.push(pid);
        }
        match programs.last_mut() {
            Some(p) if p.name == name => (p.cpu, p.ram) = (p.cpu + cpu, p.ram + ram),
            _ => programs.push(Use { name, cpu, ram }),
        }
    }
    programs.sort_unstable_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.ram.cmp(&a.ram)));
    programs.truncate(16);
    s.top = programs;
    mine.map(|(c, r, p)| (c.min(1.0), r, p))
}

/// What the tooltip says.
pub fn rows(m: &Sysmon) -> Vec<(String, String)> {
    let pc = |v: f32| format!("{:.0}%", v * 100.0);
    let mut v: Vec<(String, String)> = Vec::new();
    v.push(("CPU".into(), pc(m.cpu)));
    v.push(("Memory".into(), pc(m.ram)));
    if let Some(g) = m.gpu {
        v.push(("GPU".into(), pc(g)));
    }
    if let Some((d, u)) = m.net {
        v.push(("Download".into(), crate::net::per_second(d)));
        v.push(("Upload".into(), crate::net::per_second(u)));
    }
    if let Some((name, cpu, gpu, ram)) = &m.watched {
        let gpu = gpu.map_or(String::new(), |g| format!(" · GPU {}", pc(g)));
        v.push((name.clone(), format!("CPU {}{gpu} · {}", pc(*cpu), short_bytes(*ram))));
    }
    for p in top().into_iter().take(5) {
        v.push((p.name.trim_end_matches(".exe").into(), format!("{} · {}", pc(p.cpu), short_bytes(p.ram))));
    }
    v
}

// ---- the graphics card, by Windows' own counters ----

type Pdh = isize;

struct Gpu {
    query: Pdh,
    counter: Pdh,
    collect: unsafe extern "system" fn(Pdh) -> u32,
    array: unsafe extern "system" fn(Pdh, u32, *mut u32, *mut u32, *mut c_void) -> u32,
    close: unsafe extern "system" fn(Pdh) -> u32,
    buf: Vec<u8>,
}

/// One engine of one process, as PDH gives it.
#[repr(C)]
struct Item {
    name: *const u16,
    status: u32,
    value: f64,
}

impl Gpu {
    fn new() -> Option<Gpu> {
        let open = sys::late!("pdh.dll", "PdhOpenQueryW", unsafe extern "system" fn(*const u16, usize, *mut Pdh) -> u32)?;
        let add = sys::late!("pdh.dll", "PdhAddEnglishCounterW", unsafe extern "system" fn(Pdh, *const u16, usize, *mut Pdh) -> u32)?;
        let collect = sys::late!("pdh.dll", "PdhCollectQueryData", unsafe extern "system" fn(Pdh) -> u32)?;
        let array = sys::late!("pdh.dll", "PdhGetFormattedCounterArrayW", unsafe extern "system" fn(Pdh, u32, *mut u32, *mut u32, *mut c_void) -> u32)?;
        let close = sys::late!("pdh.dll", "PdhCloseQuery", unsafe extern "system" fn(Pdh) -> u32)?;
        let (mut query, mut counter) = (0, 0);
        unsafe {
            if open(null(), 0, &mut query) != 0 {
                return None;
            }
            if add(query, sys::wide("\\GPU Engine(*)\\Utilization Percentage").as_ptr(), 0, &mut counter) != 0 {
                close(query);
                return None;
            }
            collect(query);
        }
        Some(Gpu { query, counter, collect, array, close, buf: Vec::new() })
    }

    /// The whole card, and each process: the busiest kind of engine, as Task Manager counts.
    fn look(&mut self) -> (f32, Vec<(usize, f32)>) {
        const DOUBLE: u32 = 0x200;
        const MORE: u32 = 0x8000_07D2;
        unsafe {
            if (self.collect)(self.query) != 0 {
                return (0.0, Vec::new());
            }
            let (mut size, mut count) = (self.buf.len() as u32, 0u32);
            let mut r = (self.array)(self.counter, DOUBLE, &mut size, &mut count, if self.buf.is_empty() { null_mut() } else { self.buf.as_mut_ptr().cast() });
            if r == MORE {
                self.buf.resize(size as usize + 4096, 0);
                size = self.buf.len() as u32;
                r = (self.array)(self.counter, DOUBLE, &mut size, &mut count, self.buf.as_mut_ptr().cast());
            }
            if r != 0 {
                return (0.0, Vec::new());
            }
            let items = core::slice::from_raw_parts(self.buf.as_ptr().cast::<Item>(), count as usize);
            // (process, kind of engine) -> use.
            let mut sums: Vec<(usize, u64, f32)> = Vec::new();
            for i in items.iter().filter(|i| i.status == 0 && i.value > 0.0) {
                let mut n = 0;
                while *i.name.add(n) != 0 {
                    n += 1;
                }
                let name = String::from_utf16_lossy(core::slice::from_raw_parts(i.name, n));
                let pid = name.strip_prefix("pid_").and_then(|r| r.split('_').next()).and_then(|p| p.parse::<usize>().ok()).unwrap_or(0);
                let kind = name.rsplit("engtype_").next().unwrap_or("").bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, c| (h ^ c as u64).wrapping_mul(0x100_0000_01B3));
                match sums.iter_mut().find(|s| s.0 == pid && s.1 == kind) {
                    Some(s) => s.2 += i.value as f32,
                    None => sums.push((pid, kind, i.value as f32)),
                }
            }
            let mut kinds: Vec<(u64, f32)> = Vec::new();
            let mut per: Vec<(usize, f32)> = Vec::new();
            for (pid, kind, v) in sums {
                match kinds.iter_mut().find(|k| k.0 == kind) {
                    Some(k) => k.1 += v,
                    None => kinds.push((kind, v)),
                }
                match per.iter_mut().find(|p| p.0 == pid) {
                    Some(p) => p.1 = p.1.max(v),
                    None => per.push((pid, v)),
                }
            }
            let all = kinds.iter().map(|k| k.1).fold(0.0, f32::max);
            ((all / 100.0).min(1.0), per.into_iter().map(|(p, v)| (p, (v / 100.0).min(1.0))).collect())
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe { (self.close)(self.query) };
    }
}
