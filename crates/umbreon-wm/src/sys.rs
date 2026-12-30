//! Strings, files and programs.
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::size_of;
use core::ptr::{null, null_mut};
use umbreon_win::rt;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::Environment::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn narrow(s: &[u16]) -> String {
    let n = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..n])
}

/// Path of a file next to this program.
pub fn beside(name: &str) -> Vec<u16> {
    let mut p = [0u16; 600];
    let n = rt::exe(&mut p);
    let dir = p[..n].iter().rposition(|&c| c == b'\\' as u16).map_or(0, |i| i + 1);
    p[..dir].iter().copied().chain(wide(name)).collect()
}

pub fn read(path: &[u16]) -> Option<String> {
    let mut v = read_bytes(path)?;
    if v.starts_with(&[0xEF, 0xBB, 0xBF]) {
        v.drain(..3);
    }
    Some(String::from_utf8_lossy(&v).into_owned())
}

/// 64 MB at most.
pub fn read_bytes(path: &[u16]) -> Option<Vec<u8>> {
    unsafe {
        let f = CreateFileW(path.as_ptr(), FILE_GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut());
        if f == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut size = 0;
        GetFileSizeEx(f, &mut size);
        let mut v = Vec::<u8>::with_capacity(size.clamp(0, 64 << 20) as usize);
        let mut n = 0;
        if ReadFile(f, v.as_mut_ptr(), v.capacity() as u32, &mut n, null_mut()) != 0 {
            v.set_len(n as usize);
        }
        CloseHandle(f);
        Some(v)
    }
}

pub fn write(path: &[u16], s: &str) {
    write_bytes(path, s.as_bytes());
}

pub fn write_bytes(path: &[u16], s: &[u8]) -> bool {
    unsafe {
        let f = CreateFileW(path.as_ptr(), FILE_GENERIC_WRITE, FILE_SHARE_READ, null(), CREATE_ALWAYS, 0, null_mut());
        if f == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut n = 0;
        let ok = WriteFile(f, s.as_ptr(), s.len() as u32, &mut n, null_mut()) != 0 && n as usize == s.len();
        CloseHandle(f);
        ok
    }
}

/// %APPDATA%\umbreon\`name` when it exists, else the one next to the program.
pub fn config_path(name: &str) -> Vec<u16> {
    let mut b = [0u16; 400];
    let n = unsafe { GetEnvironmentVariableW(w!("APPDATA"), b.as_mut_ptr(), 400) } as usize;
    let path: Vec<u16> = b[..n.min(400)].iter().copied().chain(wide("\\umbreon\\").into_iter().take(9)).chain(wide(name)).collect();
    if unsafe { GetFileAttributesW(path.as_ptr()) } != INVALID_FILE_ATTRIBUTES { path } else { beside(name) }
}

/// Where such a file is written: over the one in use if it is the user's own, else with their other ones when they have a
/// folder, else next to the program.
pub fn own_path(name: &str) -> Vec<u16> {
    let mut b = [0u16; 400];
    let n = unsafe { GetEnvironmentVariableW(w!("APPDATA"), b.as_mut_ptr(), 400) } as usize;
    let dir: Vec<u16> = b[..n.min(400)].iter().copied().chain(wide("\\umbreon")).collect();
    if unsafe { GetFileAttributesW(dir.as_ptr()) } == INVALID_FILE_ATTRIBUTES {
        return beside(name);
    }
    dir[..dir.len() - 1].iter().copied().chain([b'\\' as u16]).chain(wide(name)).collect()
}

pub fn config(name: &str) -> Option<String> {
    read(&config_path(name))
}

/// %LOCALAPPDATA%\Umbreon\`name`: what can be made again.
pub fn local(name: &str) -> Vec<u16> {
    let mut b = [0u16; 400];
    let n = unsafe { GetEnvironmentVariableW(w!("LOCALAPPDATA"), b.as_mut_ptr(), 400) } as usize;
    let dir: Vec<u16> = b[..n.min(400)].iter().copied().chain(wide("\\Umbreon")).collect();
    unsafe { CreateDirectoryW(dir.as_ptr(), null()) };
    dir[..dir.len() - 1].iter().copied().chain([b'\\' as u16]).chain(wide(name)).collect()
}

/// The same for what is in a folder of its own there.
pub fn local_in(folder: &str, name: &str) -> Vec<u16> {
    let mut dir = local(folder);
    unsafe { CreateDirectoryW(dir.as_ptr(), null()) };
    dir.pop();
    dir.push(b'\\' as u16);
    dir.extend(wide(name));
    dir
}

/// The folder where programs keep what concerns only this computer.
pub fn home() -> Option<String> {
    let mut b = [0u16; 400];
    let n = unsafe { GetEnvironmentVariableW(w!("LOCALAPPDATA"), b.as_mut_ptr(), 400) } as usize;
    (1..400).contains(&n).then(|| narrow(&b[..n]))
}

/// A whole file in memory, read from the disk only where it is looked at, for as long as this program runs.
pub fn map(path: &[u16]) -> Option<&'static [u8]> {
    unsafe {
        let f = CreateFileW(path.as_ptr(), FILE_GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, null(), OPEN_EXISTING, 0, null_mut());
        if f == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut size = 0;
        GetFileSizeEx(f, &mut size);
        let m = CreateFileMappingW(f, null(), PAGE_READONLY, 0, 0, null());
        CloseHandle(f);
        if m.is_null() {
            return None;
        }
        let p = MapViewOfFile(m, FILE_MAP_READ, 0, 0, 0).Value;
        CloseHandle(m);
        (!p.is_null()).then(|| core::slice::from_raw_parts(p.cast(), size as usize))
    }
}

pub fn unmap(b: &'static [u8]) {
    unsafe { UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: b.as_ptr() as *mut _ }) };
}

/// What this program was told to do, "--open" for instance, and what follows it, as it is.
pub fn told() -> (String, String) {
    let s = unsafe {
        let p = GetCommandLineW();
        let n = (0..).take_while(|n| *p.add(*n) != 0).count();
        narrow(core::slice::from_raw_parts(p, n))
    };
    // Our own path comes first, between quotes when it has a space.
    let rest = match s.strip_prefix('"') {
        Some(r) => r.split_once('"').map_or("", |r| r.1),
        None => s.split_once(' ').map_or("", |r| r.1),
    };
    let (what, rest) = rest.trim().split_once(' ').unwrap_or((rest.trim(), ""));
    (what.into(), rest.trim().into())
}

pub const CLASS: *const u16 = w!("UmbreonDesk");
/// The whole notches of a wheel that may turn in small parts. `kept`: what is left for the next time.
pub fn notches(kept: &mut i32, by: i32) -> i32 {
    *kept += by;
    let n = *kept / 120;
    *kept -= n * 120;
    n
}

/// What `--do dump` writes, next to the program.
pub const STATE: &str = "umbreon-state.txt";

/// The log: next to the program, or with the user's things for a part of us that may not write there.
pub fn log() -> Vec<u16> {
    if !is_admin() && crate::install::installed() == Some(crate::install::Way::Admin) { local("umbreon.log") } else { beside("umbreon.log") }
}

/// Moves the log of last time to umbreon-1.log, that one to umbreon-2.log, and so on. Keeps five.
pub fn keep_logs() {
    let name = |n: u32| if n == 0 { beside("umbreon.log") } else { beside(&alloc::format!("umbreon-{n}.log")) };
    for n in (0..5).rev() {
        unsafe { MoveFileExW(name(n).as_ptr(), name(n + 1).as_ptr(), MOVEFILE_REPLACE_EXISTING) };
    }
}

/// Raised by the worker when Windows closes the session, and by the guard once everything is back in its place.
pub fn ending() -> [HANDLE; 2] {
    unsafe { [CreateEventW(null(), 1, 0, w!("Local\\UmbreonEnding")), CreateEventW(null(), 1, 0, w!("Local\\UmbreonEnded"))] }
}

/// Hands a line to the window of this class. 0 when it understood, 2 without such a window.
pub fn ask(class: *const u16, cmd: &str) -> u32 {
    unsafe {
        let h = FindWindowW(class, null());
        if h.is_null() {
            return 2;
        }
        let d = COPYDATASTRUCT { dwData: 1, cbData: cmd.len() as u32, lpData: cmd.as_ptr() as *mut _ };
        let mut r = 0;
        SendMessageTimeoutW(h, WM_COPYDATA, 0, &raw const d as LPARAM, SMTO_ABORTIFHUNG, 5000, &mut r);
        (r != 1) as u32
    }
}

/// The other end of `ask`.
pub fn asked(lp: LPARAM) -> Option<String> {
    unsafe {
        let d = &*(lp as *const COPYDATASTRUCT);
        (d.dwData == 1 && d.cbData <= 1 << 16).then(|| String::from_utf8_lossy(core::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize)).into_owned())
    }
}

/// Hands an action to the running window manager.
pub fn send(cmd: &str) -> u32 {
    unsafe {
        let dump = cmd.trim() == "dump";
        if dump {
            DeleteFileW(beside(STATE).as_ptr());
        }
        let r = ask(CLASS, cmd);
        // Answered before it is done. Whoever asks for a dump wants to read it next.
        for _ in 0..if dump { 100 } else { 0 } {
            if GetFileAttributesW(beside(STATE).as_ptr()) != INVALID_FILE_ATTRIBUTES {
                break;
            }
            Sleep(20);
        }
        r
    }
}

/// Started with the session, we may come before Windows' own desktop. It must finish first: a window named like its taskbar, or
/// its taskbar hidden, and it never starts the programs of the session.
pub fn wait_for_shell() {
    let from = umbreon_win::clock::micros();
    let mut seen = 0;
    loop {
        let now = umbreon_win::clock::micros() - from;
        let shell = unsafe { !GetShellWindow().is_null() };
        // A taskbar left hidden by an Umbreon that was ended counts: Explorer is there.
        let (there, done) = (shell && !crate::taskbar::all().is_empty(), shell && unsafe { started() });
        if there && seen == 0 {
            seen = now + 1;
        }
        // The mark is Explorer's own business and may go one day: then a while after its taskbar must do.
        if done || there && now - seen > 20_000_000 || now > 60_000_000 {
            if now > 1_000_000 {
                note!("Windows' desktop ready after {} ms, its programs after {} ms\r\n", seen / 1000, now / 1000);
            }
            return;
        }
        unsafe { Sleep(50) };
    }
}

/// True once Explorer has started the programs of this session. Its mark changed name: Windows 11 build 26300 leaves
/// "LogonTasksReported" and no longer "StartupHasBeenRun".
unsafe fn started() -> bool {
    unsafe {
        let mut n = 0;
        ProcessIdToSessionId(GetCurrentProcessId(), &mut n);
        ["StartupHasBeenRun", "LogonTasksReported"].iter().any(|mark| {
            let mut k = null_mut();
            let path = wide(&alloc::format!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\SessionInfo\\{n}\\{mark}"));
            let ok = RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut k) == 0;
            if ok {
                RegCloseKey(k);
            }
            ok
        })
    }
}

/// True when this program runs with administrator rights.
pub fn is_admin() -> bool {
    unsafe {
        let mut t = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t) == 0 {
            return false;
        }
        let (mut on, mut n) = (0u32, 0);
        GetTokenInformation(t, TokenElevation, (&raw mut on).cast(), 4, &mut n);
        CloseHandle(t);
        on != 0
    }
}

/// To call just before Windows asks for administrator rights. It asks on the main monitor and on a desktop of its own, where nobody
/// else may move the mouse: with the monitors corner to corner, one left on another monitor could only come over by the corner.
pub fn mouse_to_main() {
    let m = umbreon_win::screen::read();
    let (mons, mut p) = (&m.rect[..m.n], POINT { x: 0, y: 0 });
    if m.n > 1 && strip_core::desk::is_clear(mons) && unsafe { GetCursorPos(&mut p) } != 0 && !mons[m.primary].has(p.x, p.y) {
        let r = mons[m.primary];
        unsafe { SetCursorPos(r.l + r.w() / 2, r.t + r.h() / 2) };
    }
}

/// Starts this program again with administrator rights. False when the user says no.
pub fn restart_as_admin() -> bool {
    let mut p = [0u16; 600];
    rt::exe(&mut p);
    mouse_to_main();
    unsafe { ShellExecuteW(null_mut(), w!("runas"), p.as_ptr(), null(), null(), SW_SHOWNORMAL) as isize > 32 }
}

/// Starts this program again with these arguments and the rights of the desktop, that is without ours: what a shortcut starts
/// must not be an administrator because we are. None when it could not be, else its exit code if it is waited for.
pub fn as_user(args: &str, wait: bool) -> Option<u32> {
    unsafe {
        let (mut pid, mut own, mut token, mut code) = (0, null_mut(), null_mut(), 0);
        // The session has just begun: Windows' desktop, whose rights we borrow, may not be there yet.
        for _ in 0..150 {
            if !GetShellWindow().is_null() {
                break;
            }
            Sleep(200);
        }
        GetWindowThreadProcessId(GetShellWindow(), &mut pid);
        let shell = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if shell.is_null() {
            return None;
        }
        let mut ok = OpenProcessToken(shell, TOKEN_DUPLICATE, &mut own) != 0;
        CloseHandle(shell);
        if ok {
            let need = TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY | TOKEN_DUPLICATE | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID;
            ok = DuplicateTokenEx(own, need, null(), SecurityImpersonation, TokenPrimary, &mut token) != 0;
            CloseHandle(own);
        }
        if ok {
            let mut p = [0u16; 600];
            let n = rt::exe(&mut p);
            let mut line = wide(&alloc::format!("\"{}\" {args}", narrow(&p[..n])));
            let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..core::mem::zeroed() };
            let mut pi: PROCESS_INFORMATION = core::mem::zeroed();
            ok = CreateProcessWithTokenW(token, LOGON_WITH_PROFILE, null(), line.as_mut_ptr(), 0, null(), null(), &si, &mut pi) != 0;
            CloseHandle(token);
            if ok {
                // It takes the keyboard from whoever started it, which Windows only allows when told.
                AllowSetForegroundWindow(pi.dwProcessId);
                if wait {
                    WaitForSingleObject(pi.hProcess, 10_000);
                    GetExitCodeProcess(pi.hProcess, &mut code);
                }
                CloseHandle(pi.hThread);
                CloseHandle(pi.hProcess);
            }
        }
        ok.then_some(code)
    }
}

/// Starts a program or opens a file. On its own thread: Windows may take a while to look it up.
pub fn spawn(cmd: &str) {
    unsafe extern "system" fn run(p: *mut core::ffi::c_void) -> u32 {
        let cmd = unsafe { alloc::boxed::Box::from_raw(p.cast::<String>()) };
        if !is_admin() {
            open(&cmd);
        } else if as_user(&alloc::format!("--open {cmd}"), false).is_none() {
            note!("could not start without administrator rights (code {}): {cmd}\r\n", unsafe { GetLastError() });
        }
        0
    }
    let p = alloc::boxed::Box::into_raw(alloc::boxed::Box::new(String::from(cmd)));
    unsafe {
        let t = CreateThread(null(), 0, Some(run), p.cast(), 0, null_mut());
        if !t.is_null() {
            CloseHandle(t);
        }
    }
}

/// The same from this thread, with the rights this process has.
pub fn open(cmd: &str) -> u32 {
    let s = cmd.trim();
    // A program known to the Start menu: its name may hold spaces.
    let (file, args) = if s.starts_with("shell:") { (s, "") } else { match s.strip_prefix('"').and_then(|r| r.split_once('"')) {
        Some((f, a)) => (f, a),
        None => s.split_once(' ').unwrap_or((s, "")),
    } };
    // "umbreon.exe" is this program, wherever it is: "dolphin" = "umbreon.exe --explorer".
    let own = if file.eq_ignore_ascii_case("umbreon") || file.eq_ignore_ascii_case("umbreon.exe") {
        let mut p = [0u16; 600];
        let n = rt::exe(&mut p);
        Some(p[..n].iter().copied().chain([0]).collect::<Vec<u16>>())
    } else {
        None
    };
    let (f, a) = (own.unwrap_or_else(|| wide(file)), wide(args.trim()));
    let r = unsafe { ShellExecuteW(null_mut(), null(), f.as_ptr(), a.as_ptr(), null(), SW_SHOWNORMAL) } as isize;
    if r <= 32 {
        note!("could not start (code {r}): {s}\r\n");
    }
    (r <= 32) as u32
}

/// Program behind a window, without its path, in lower case.
pub fn exe_of(h: HWND) -> String {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    path_of(pid).rsplit('\\').next().unwrap_or("").to_ascii_lowercase()
}

/// Where the program of a process is.
pub fn path_of(pid: u32) -> String {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if p.is_null() {
            return String::new();
        }
        let (mut b, mut n) = ([0u16; 600], 600);
        let ok = QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut n);
        CloseHandle(p);
        if ok != 0 { narrow(&b[..n as usize]) } else { String::new() }
    }
}

/// A text in the registry.
pub fn registry(root: windows_sys::Win32::System::Registry::HKEY, key: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::*;
    unsafe {
        let (mut b, mut n) = ([0u16; 600], 1200);
        let e = RegGetValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, core::ptr::null_mut(), b.as_mut_ptr().cast(), &mut n);
        (e == 0 && n > 2).then(|| narrow(&b[..n as usize / 2]))
    }
}

/// And a number.
pub fn registry_number(root: windows_sys::Win32::System::Registry::HKEY, key: &str, name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::*;
    unsafe {
        let (mut v, mut n) = (0u32, 4);
        let e = RegGetValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD, core::ptr::null_mut(), (&raw mut v).cast(), &mut n);
        (e == 0).then_some(v)
    }
}

/// A function of a library of Windows, loaded only now: `late!("wlanapi.dll", "WlanScan", unsafe extern "system" fn(…) -> u32)`.
macro_rules! late {
    ($dll:literal, $name:literal, $t:ty) => {{
        use windows_sys::Win32::System::LibraryLoader::*;
        #[allow(unused_unsafe)]
        let d = unsafe { LoadLibraryExW(windows_sys::w!($dll), core::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        #[allow(unused_unsafe)]
        let f = unsafe { GetProcAddress(d, windows_sys::s!($name)).map(|f| core::mem::transmute::<_, $t>(f)) };
        f
    }};
}
pub(crate) use late;

/// Runs a command without a window and waits for its end, half a minute at most. Not on the thread that draws.
pub fn wait_for(cmd: &str) {
    unsafe {
        let mut c = wide(cmd);
        let mut s: STARTUPINFOW = core::mem::zeroed();
        s.cb = core::mem::size_of::<STARTUPINFOW>() as u32;
        let mut p = core::mem::zeroed();
        if CreateProcessW(core::ptr::null(), c.as_mut_ptr(), core::ptr::null(), core::ptr::null(), 0, CREATE_NO_WINDOW, core::ptr::null(), core::ptr::null(), &s, &mut p) == 0 {
            note!("command failed, code {}: {cmd}\r\n", GetLastError());
            return;
        }
        WaitForSingleObject(p.hProcess, 30_000);
        CloseHandle(p.hThread);
        CloseHandle(p.hProcess);
    }
}

/// The user, as Windows numbers them: "S-1-5-21-…".
pub fn sid() -> Option<String> {
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::*;
    unsafe {
        let mut t = core::ptr::null_mut();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t);
        let (mut b, mut n) = ([0u64; 32], 0);
        let ok = GetTokenInformation(t, TokenUser, b.as_mut_ptr().cast(), 256, &mut n);
        CloseHandle(t);
        let mut p = core::ptr::null_mut();
        if ok == 0 || ConvertSidToStringSidW((*b.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut p) == 0 {
            return None;
        }
        let n = (0..200).take_while(|i| *p.add(*i) != 0).count();
        let s = narrow(core::slice::from_raw_parts(p, n));
        LocalFree(p.cast());
        Some(s)
    }
}

/// A path in the room old functions want.
pub fn wide260(s: &str) -> [u16; 260] {
    let mut b = [0u16; 260];
    s.encode_utf16().take(259).zip(&mut b).for_each(|(c, b)| *b = c);
    b
}
