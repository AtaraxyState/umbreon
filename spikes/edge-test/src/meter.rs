//! What the test costs. One system call lists every process with its CPU cycles and private memory, no admin rights needed.
use core::arch::x86_64::_rdtsc;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

#[link(name = "ntdll.dll", kind = "raw-dylib", modifiers = "+verbatim")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: i32, buf: *mut u8, len: u32, ret: *mut u32) -> i32;
}

pub use umbreon_win::clock::micros;

#[derive(Clone, Copy, Default)]
pub struct Snap {
    tsc: u64,
    us: i64,
    times: bool,
    /// Our own cycles so far.
    pub me: u64,
    dwm: u64,
    all: u64,
    /// Private memory in KB.
    pub me_kb: u64,
    pub dwm_kb: u64,
}

const LEN: usize = 2 << 20;
static mut BUF: [u128; LEN / 16] = [0; LEN / 16];

pub fn snap() -> Snap {
    let mut s = Snap::default();
    unsafe {
        let base = (&raw mut BUF).cast::<u8>();
        s.tsc = _rdtsc();
        s.us = micros();
        if NtQuerySystemInformation(5, base, LEN as u32, core::ptr::null_mut()) != 0 {
            return s;
        }
        let me = GetCurrentProcessId() as u64;
        let mut p = base;
        loop {
            // SYSTEM_PROCESS_INFORMATION, 64-bit offsets.
            let get = |o: usize| p.add(o).cast::<u64>().read_unaligned();
            let (private, name_len, name, pid) = (get(8), get(56) as u16, get(64) as *const u16, get(80));
            // Cycles are exact. Where they are missing (Wine), times in 100 ns steps are the same thing at 10 MHz.
            let cycles = if get(24) != 0 { get(24) } else { get(40) + get(48) };
            s.times |= pid == me && get(24) == 0;
            if pid != 0 {
                s.all += cycles;
            }
            if pid == me {
                (s.me, s.me_kb) = (cycles, private / 1024);
            }
            let is_dwm = name_len == 14 && "dwm.exe".bytes().enumerate().all(|(i, b)| *name.add(i) | 32 == b as u16 | 32);
            if is_dwm {
                s.dwm += cycles;
                s.dwm_kb += private / 1024;
            }
            match p.cast::<u32>().read_unaligned() {
                0 => break,
                n => p = p.add(n as usize),
            }
        }
    }
    s
}

/// Share of one core, in percent, between two snapshots: this program (less `own` cycles), dwm.exe, the whole machine.
pub fn cpu(a: &Snap, b: &Snap, own: u64) -> (f64, f64, f64) {
    let t = if b.times { (b.us - a.us).max(1) as f64 * 10.0 } else { b.tsc.saturating_sub(a.tsc).max(1) as f64 };
    let k = |x: u64, y: u64| y.saturating_sub(x) as f64 * 100.0 / t;
    (k(a.me + own, b.me), k(a.dwm, b.dwm), k(a.all, b.all))
}
