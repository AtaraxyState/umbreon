//! Notification icons. Programs hand them to the first window of class `Shell_TrayWnd`, so the bar has one in front of
//! Explorer's and passes everything on: Explorer knows the same icons and shows them again as soon as we are gone.
//!
//! The approach and the layout of the message come from WinRust's topbar (MIT or Apache-2.0), see THIRD-PARTY.md.
use crate::{panel, sys, taskbar};
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::zeroed;
use core::ptr::null_mut;
use umbreon_ui::canvas::Picture;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

pub struct Icon {
    /// Who hears about clicks, and under which message.
    pub owner: HWND,
    id: u32,
    guid: [u8; 16],
    message: u32,
    version: u32,
    pub hidden: bool,
    pub image: Option<Picture>,
    /// What the program says about it.
    pub tip: String,
}

static mut ICONS: Vec<Icon> = Vec::new();

pub fn all() -> &'static [Icon] {
    unsafe { &*(&raw const ICONS) }
}

static mut HOST: HWND = null_mut();
/// (window, message) told when the icons changed.
static mut TELL: (HWND, u32) = (null_mut(), 0);

/// Size of the message for one icon. Offsets: action 4, owner 12, id 16, what is set 20, message 24, image 28, text 32, state 288,
/// which states 292, version 808, GUID 944. Handles take 32 bits, whatever the program.
const SIZE: usize = 964;

pub fn open(tell: HWND, message: u32) {
    unsafe {
        TELL = (tell, message);
        let inst = GetModuleHandleW(core::ptr::null());
        let class = w!("Shell_TrayWnd");
        let c = WNDCLASSW { lpfnWndProc: Some(host_proc), hInstance: inst, lpszClassName: class, ..zeroed() };
        RegisterClassW(&c);
        HOST = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, class, core::ptr::null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), inst, core::ptr::null());
        SetPropW(HOST, taskbar::OURS, HOST);
        // We may be an administrator, the programs are not.
        ChangeWindowMessageFilterEx(HOST, WM_COPYDATA, MSGFLT_ALLOW, null_mut());
        // Programs that show progress on their taskbar button look for this.
        if let Some(&real) = taskbar::all().first() {
            SetPropW(HOST, w!("TaskbandHWND"), GetPropW(real, w!("TaskbandHWND")));
        }
        // "The taskbar is new": every program answers by handing over its icon again.
        PostMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), 0, 0);
    }
}

pub fn close() {
    unsafe {
        if !HOST.is_null() {
            RemovePropW(HOST, w!("TaskbandHWND"));
            RemovePropW(HOST, taskbar::OURS);
            DestroyWindow(HOST);
            HOST = null_mut();
        }
    }
}

/// Lets programs, us included, find Explorer's taskbar for a moment. `tidy` ends it.
pub fn step_aside() {
    unsafe {
        if !HOST.is_null() {
            SetWindowPos(HOST, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

/// Back in front of Explorer's, and forgets the icons of programs that ended without saying so.
pub fn tidy() {
    unsafe {
        if !HOST.is_null() && FindWindowW(w!("Shell_TrayWnd"), core::ptr::null()) != HOST {
            SetWindowPos(HOST, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        let n = ICONS.len();
        ICONS.retain(|i| IsWindow(i.owner) != 0);
        if ICONS.len() != n {
            PostMessageW(TELL.0, TELL.1, 0, 0);
        }
    }
}

unsafe extern "system" fn host_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let real = || taskbar::all().first().copied().unwrap_or(null_mut());
        match m {
            WM_COPYDATA => {
                let d = &*(lp as *const COPYDATASTRUCT);
                let mut ours = false;
                if d.dwData == 0 {
                    // Taskbar questions (SHAppBarMessage): the answer goes through memory opened for us, not for Explorer.
                    return 0;
                }
                if d.dwData == 1 && d.cbData as usize >= SIZE && !d.lpData.is_null() {
                    ours = take(core::slice::from_raw_parts(d.lpData.cast(), d.cbData as usize));
                }
                let (to, mut r) = (real(), 0);
                if !to.is_null() {
                    SendMessageTimeoutW(to, m, wp, lp, SMTO_ABORTIFHUNG, 1000, &mut r);
                }
                (ours || r != 0) as LRESULT | if d.dwData == 1 { 0 } else { r as LRESULT }
            }
            // Private messages meant for Explorer.
            _ if m > WM_USER => {
                let (to, mut r) = (real(), 0);
                if !to.is_null() {
                    SendMessageTimeoutW(to, m, wp, lp, SMTO_ABORTIFHUNG, 1000, &mut r);
                }
                r as LRESULT
            }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

/// Volume, network and battery: the bar draws its own.
fn is_system(g: &[u8; 16]) -> bool {
    matches!(g[0], 0x73..=0x75) && g[1..4] == [0xAE, 0x20, 0x78]
}

/// True when the request makes sense for us, which is what the program gets told.
unsafe fn take(d: &[u8]) -> bool {
    let u = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
    let (action, owner, id, set) = (u(4), u(12) as i32 as isize as HWND, u(16), u(20));
    let mut guid = [0u8; 16];
    if set & 0x20 != 0 {
        guid.copy_from_slice(&d[944..960]);
    }
    unsafe {
        let at = ICONS.iter().position(|i| if guid != [0; 16] { i.guid == guid } else { i.owner == owner && i.id == id });
        match (action, at) {
            // Added, changed. Some programs change first and add only when that fails, so an unknown icon is refused.
            (0 | 1, _) => {
                let i = match at {
                    Some(i) => i,
                    None if action == 1 || owner.is_null() || is_system(&guid) => return false,
                    None => {
                        ICONS.push(Icon { owner, id, guid, message: 0, version: 0, hidden: false, image: None, tip: String::new() });
                        ICONS.len() - 1
                    }
                };
                let i = &mut ICONS[i];
                if !owner.is_null() {
                    (i.owner, i.id) = (owner, id);
                }
                if set & 1 != 0 {
                    i.message = u(24);
                }
                if set & 2 != 0 {
                    i.image = panel::icon(u(28) as i32 as isize as HICON, 32);
                }
                if set & 4 != 0 {
                    let t: Vec<u16> = d[32..288].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                    i.tip = sys::narrow(&t).trim().into();
                }
                if set & 8 != 0 && u(292) & 1 != 0 {
                    i.hidden = u(288) & 1 != 0;
                }
            }
            (2, Some(i)) => {
                ICONS.remove(i);
            }
            (4, Some(i)) => {
                ICONS[i].version = u(808);
                return true;
            }
            _ => return false,
        }
        PostMessageW(TELL.0, TELL.1, 0, 0);
    }
    true
}

/// Passes a click on to the icon's program, the way Explorer does.
pub fn click(n: usize, right: bool, double: bool) {
    unsafe {
        let Some(i) = ICONS.get(n) else { return };
        let mut p: POINT = zeroed();
        GetCursorPos(&mut p);
        AllowSetForegroundWindow(taskbar::pid(i.owner));
        let say = |what: u32| {
            let (w, l) = if i.version >= 4 {
                ((p.x as u16 as u32 | (p.y as u16 as u32) << 16) as usize, (what & 0xFFFF | i.id << 16) as isize)
            } else {
                (i.id as usize, what as isize)
            };
            PostMessageW(i.owner, i.message, w, l);
        };
        match (right, double) {
            (true, _) => {
                say(WM_RBUTTONDOWN);
                say(WM_RBUTTONUP);
                if i.version >= 3 {
                    say(WM_CONTEXTMENU);
                }
            }
            (_, true) => {
                say(WM_LBUTTONDBLCLK);
                say(WM_LBUTTONUP);
            }
            _ => {
                say(WM_LBUTTONDOWN);
                say(WM_LBUTTONUP);
                if i.version >= 3 {
                    say(NIN_SELECT);
                }
            }
        }
    }
}

/// NIN_SELECT: chosen with the mouse.
const NIN_SELECT: u32 = WM_USER;

/// For the log.
pub fn names() -> alloc::string::String {
    let v: Vec<_> = unsafe { ICONS.iter().filter(|i| !i.hidden).map(|i| sys::exe_of(i.owner)).collect() };
    v.join(", ")
}
