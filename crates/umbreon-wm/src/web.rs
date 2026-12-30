//! Asking a site for a file, with what Windows has for that. Slow: never on the thread that draws.
use crate::sys;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

type H = *mut c_void;

/// Someone wants nothing to be asked of anyone.
pub static OFFLINE: AtomicBool = AtomicBool::new(false);

/// https://`host``path`, if it answers "here it is". 16 MB at most.
pub fn get(host: &str, path: &str) -> Option<Vec<u8>> {
    if OFFLINE.load(Relaxed) {
        return None;
    }
    // Windows unpacking some answers fails while it reads them (Open-Meteo's): those are asked again as they are.
    ask(host, path, true).or_else(|| ask(host, path, false))
}

fn ask(host: &str, path: &str, unpack: bool) -> Option<Vec<u8>> {
    let open = sys::late!("winhttp.dll", "WinHttpOpen", unsafe extern "system" fn(*const u16, u32, *const u16, *const u16, u32) -> H)?;
    let close = sys::late!("winhttp.dll", "WinHttpCloseHandle", unsafe extern "system" fn(H) -> i32)?;
    let connect = sys::late!("winhttp.dll", "WinHttpConnect", unsafe extern "system" fn(H, *const u16, u16, u32) -> H)?;
    let request = sys::late!("winhttp.dll", "WinHttpOpenRequest", unsafe extern "system" fn(H, *const u16, *const u16, *const u16, *const u16, *const *const u16, u32) -> H)?;
    let set = sys::late!("winhttp.dll", "WinHttpSetOption", unsafe extern "system" fn(H, u32, *const c_void, u32) -> i32)?;
    let send = sys::late!("winhttp.dll", "WinHttpSendRequest", unsafe extern "system" fn(H, *const u16, u32, *const c_void, u32, u32, usize) -> i32)?;
    let receive = sys::late!("winhttp.dll", "WinHttpReceiveResponse", unsafe extern "system" fn(H, *mut c_void) -> i32)?;
    let headers = sys::late!("winhttp.dll", "WinHttpQueryHeaders", unsafe extern "system" fn(H, u32, *const u16, *mut c_void, *mut u32, *mut u32) -> i32)?;
    let read = sys::late!("winhttp.dll", "WinHttpReadData", unsafe extern "system" fn(H, *mut c_void, u32, *mut u32) -> i32)?;

    struct Held(H, unsafe extern "system" fn(H) -> i32);
    impl Drop for Held {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { (self.1)(self.0) };
            }
        }
    }
    const AS_WINDOWS_DOES: u32 = 4;
    const SECURE: u32 = 0x0080_0000;
    const STATUS: u32 = 19 | 0x2000_0000;
    const UNPACK: u32 = 118;
    unsafe {
        let s = Held(open(windows_sys::w!("Umbreon"), AS_WINDOWS_DOES, null(), null(), 0), close);
        let c = Held(connect(s.0, sys::wide(host).as_ptr(), 443, 0), close);
        let r = Held(request(c.0, windows_sys::w!("GET"), sys::wide(path).as_ptr(), null(), null(), null(), SECURE), close);
        if r.0.is_null() {
            note!("{host}: could not connect ({})\r\n", windows_sys::Win32::Foundation::GetLastError());
            return None;
        }
        let all = 3u32;
        if unpack {
            set(r.0, UNPACK, (&raw const all).cast(), 4);
        }
        if send(r.0, null(), 0, null(), 0, 0, 0) == 0 || receive(r.0, null_mut()) == 0 {
            note!("{host} does not answer: {}\r\n", windows_sys::Win32::Foundation::GetLastError());
            return None;
        }
        let (mut status, mut n) = (0u32, 4u32);
        headers(r.0, STATUS, null(), (&raw mut status).cast(), &mut n, null_mut());
        if status != 200 {
            note!("{host}{path}: answer {status}\r\n");
            return None;
        }
        let mut out: Vec<u8> = Vec::new();
        loop {
            let at = out.len();
            if at > 16 << 20 {
                return None;
            }
            out.resize(at + 65536, 0);
            let mut n = 0;
            if read(r.0, out[at..].as_mut_ptr().cast(), 65536, &mut n) == 0 {
                note!("{host}: cut short ({})\r\n", windows_sys::Win32::Foundation::GetLastError());
                return None;
            }
            out.truncate(at + n as usize);
            if n == 0 {
                return Some(out);
            }
        }
    }
}

/// For a part of a path.
pub fn escaped(s: &str) -> alloc::string::String {
    use core::fmt::Write;
    let mut o = alloc::string::String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => _ = write!(o, "%{b:02X}"),
        }
    }
    o
}
