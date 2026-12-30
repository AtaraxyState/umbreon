//! The little that a program without a C runtime has to bring itself, plus console output.
use core::arch::{asm, naked_asm};
use core::ffi::c_void;
use core::fmt;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::*;
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows_sys::Win32::System::Threading::*;

/// Prints to the console, or to the log once `rt::log_to` was called.
#[macro_export]
macro_rules! say {
    ($($a:tt)*) => {{ use core::fmt::Write; let _ = write!($crate::rt::Out, $($a)*); }};
}

/// The same with the time in front, for a log read later.
#[macro_export]
macro_rules! note {
    ($($a:tt)*) => {{ let t = $crate::rt::now(); $crate::say!("{:02}:{:02}:{:02}  ", t.0, t.1, t.2); $crate::say!($($a)*); }};
}

/// Local time: hour, minute, second.
pub fn now() -> (u16, u16, u16) {
    unsafe {
        let mut t = core::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        (t.wHour, t.wMinute, t.wSecond)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn memcpy(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    unsafe { asm!("rep movsb", inout("rcx") n => _, inout("rdi") d => _, inout("rsi") s => _, options(nostack, preserves_flags)) };
    d
}
#[unsafe(no_mangle)]
unsafe extern "C" fn memmove(d: *mut c_void, s: *const c_void, n: usize) -> *mut c_void {
    if (d as usize).wrapping_sub(s as usize) >= n {
        return unsafe { memcpy(d, s, n) };
    }
    unsafe {
        asm!("std", "rep movsb", "cld", inout("rcx") n => _, inout("rdi") d.wrapping_byte_add(n).wrapping_byte_sub(1) => _,
            inout("rsi") s.wrapping_byte_add(n).wrapping_byte_sub(1) => _, options(nostack))
    };
    d
}
#[unsafe(no_mangle)]
unsafe extern "C" fn memset(d: *mut c_void, c: i32, n: usize) -> *mut c_void {
    unsafe { asm!("rep stosb", inout("rcx") n => _, inout("rdi") d => _, in("al") c as u8, options(nostack, preserves_flags)) };
    d
}
#[unsafe(no_mangle)]
unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    let (a, b) = (a.cast::<u8>(), b.cast::<u8>());
    for i in 0..n {
        let (x, y) = unsafe { (a.add(i).read_volatile(), b.add(i).read_volatile()) };
        if x != y {
            return x as i32 - y as i32;
        }
    }
    0
}
/// Volatile, or the compiler would recognise the loop and call `wcslen` from itself.
#[unsafe(no_mangle)]
unsafe extern "C" fn wcslen(s: *const u16) -> usize {
    let mut n = 0;
    while unsafe { s.add(n).read_volatile() } != 0 {
        n += 1;
    }
    n
}
/// Touches each stack page of a large frame. Size in rax, all registers preserved.
#[unsafe(no_mangle)]
#[unsafe(naked)]
unsafe extern "C" fn __chkstk() {
    naked_asm!(
        "push rcx", "push rax", "cmp rax, 0x1000", "lea rcx, [rsp + 24]", "jb 3f",
        "2:", "sub rcx, 0x1000", "test [rcx], rcx", "sub rax, 0x1000", "cmp rax, 0x1000", "ja 2b",
        "3:", "sub rcx, rax", "test [rcx], rcx", "pop rax", "pop rcx", "ret"
    )
}
#[unsafe(no_mangle)]
static _fltused: i32 = 0;
/// Named by precompiled `core`; never called because panics abort.
#[unsafe(no_mangle)]
extern "C" fn __CxxFrameHandler3() -> i32 {
    1
}

#[panic_handler]
fn panic(p: &core::panic::PanicInfo) -> ! {
    say!("\r\nERREUR : {p}\r\n");
    unsafe { ExitProcess(101) }
}

pub struct Out;
impl fmt::Write for Out {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut n = 0;
        unsafe { WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), s.as_ptr(), s.len() as u32, &mut n, null_mut()) };
        Ok(())
    }
}

#[cfg(feature = "heap")]
mod heap {
    use core::alloc::{GlobalAlloc, Layout};
    use windows_sys::Win32::System::Memory::*;

    struct Heap;

    // The process heap aligns to 16 bytes; nothing here asks for more.
    unsafe impl GlobalAlloc for Heap {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            if l.align() > 16 {
                return core::ptr::null_mut();
            }
            unsafe { HeapAlloc(GetProcessHeap(), 0, l.size()).cast() }
        }
        unsafe fn dealloc(&self, p: *mut u8, _: Layout) {
            unsafe { HeapFree(GetProcessHeap(), 0, p.cast()) };
        }
        unsafe fn realloc(&self, p: *mut u8, _: Layout, size: usize) -> *mut u8 {
            unsafe { HeapReAlloc(GetProcessHeap(), 0, p.cast(), size).cast() }
        }
    }

    #[global_allocator]
    static HEAP: Heap = Heap;
}

/// Gives back the memory that was freed but kept at hand, as Umbriel and Noctalia do with `malloc_trim` after their start.
pub fn trim() {
    use windows_sys::Win32::System::Memory::*;
    // HEAP_OPTIMIZE_RESOURCES_INFORMATION: version 1, no flags. For every heap there is.
    let what = [1u32, 0];
    unsafe {
        HeapSetInformation(null_mut(), HeapOptimizeResources, what.as_ptr().cast(), 8);
        HeapCompact(GetProcessHeap(), 0);
    }
}

/// Sends everything printed from now on to this file.
pub fn log_to(path: *const u16, append: bool) {
    use windows_sys::Win32::Storage::FileSystem::*;
    unsafe {
        let how = if append { OPEN_ALWAYS } else { CREATE_ALWAYS };
        let f = CreateFileW(path, FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), how, 0, null_mut());
        if f != INVALID_HANDLE_VALUE {
            SetStdHandle(STD_OUTPUT_HANDLE, f);
        }
    }
}

/// First character of the line typed.
pub fn read_line() -> u8 {
    let (mut buf, mut n) = ([0u8; 64], 0);
    unsafe { ReadFile(GetStdHandle(STD_INPUT_HANDLE), buf.as_mut_ptr(), 64, &mut n, null_mut()) };
    buf[0]
}

/// The number after `name` on the command line, 0 when there is none.
pub fn arg(name: &str) -> Option<u32> {
    let p = unsafe { GetCommandLineW() };
    let at = |i: usize| unsafe { *p.add(i) };
    let mut i = 0;
    while at(i) != 0 {
        if name.bytes().enumerate().all(|(k, b)| at(i + k) == b as u16) {
            let d = at(i + name.len());
            let v = if d == 0 { 0 } else { at(i + name.len() + 1) };
            return Some(if (48..58).contains(&v) { v as u32 - 48 } else { 0 });
        }
        i += 1;
    }
    None
}

/// Full path of this program and its length.
pub fn exe(buf: &mut [u16]) -> usize {
    unsafe { GetModuleFileNameW(null_mut(), buf.as_mut_ptr(), buf.len() as u32) as usize }
}

/// Starts this same program with other arguments.
pub fn spawn(args: &str, flags: u32) -> HANDLE {
    let mut cmd = [0u16; 700];
    let mut path = [0u16; 600];
    let n = exe(&mut path);
    cmd[0] = b'"' as u16;
    cmd[1..=n].copy_from_slice(&path[..n]);
    cmd[n + 1] = b'"' as u16;
    cmd[n + 2] = b' ' as u16;
    for (i, b) in args.bytes().enumerate() {
        cmd[n + 3 + i] = b as u16;
    }
    unsafe {
        let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..core::mem::zeroed() };
        let mut pi: PROCESS_INFORMATION = core::mem::zeroed();
        if CreateProcessW(null(), cmd.as_mut_ptr(), null(), null(), FALSE, flags, null(), null(), &si, &mut pi) == 0 {
            return null_mut();
        }
        CloseHandle(pi.hThread);
        pi.hProcess
    }
}
