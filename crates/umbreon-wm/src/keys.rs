//! Shortcuts. Windows keeps most Win+key combinations for itself, so they are caught before it sees them.
//!
//! The hook lives on its own thread, which sleeps between key presses: Windows makes every key wait for this code, so
//! it must never share a thread with anything slow. The mouse hook, for the wheel and for windows moved by hand, exists only
//! while Win is held or such a window is.
use alloc::vec::Vec;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering::*};
use crate::later::Lock;
use umbreon_config::{ALONE, ALT, Bind, CTRL, Do, Key, SHIFT, WIN};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Sent to the main thread with the shortcut's place in the list.
pub const PRESSED: u32 = WM_APP + 1;
/// The box in the middle of the screen was closed by a key or a click: 1 to leave Umbreon.
pub const ANSWERED: u32 = WM_APP + 4;
/// To the hook's thread: such a box is up, or no more.
const BOARD: u32 = WM_APP + 5;
/// To the hook's thread: the shortcuts are others.
const OTHERS: u32 = WM_APP + 6;
/// To the hook's thread: a key that stays on was let go.
const LOCK: u32 = WM_APP + 12;
/// A window was taken with Win and the left button, or the right one: which, and where.
pub const TAKEN: u32 = WM_APP + 7;
pub const PULLED: u32 = WM_APP + 8;
/// The mouse moved since `STIRRED` was cleared, and that button went up.
pub const MOVED: u32 = WM_APP + 9;
pub const LET: u32 = WM_APP + 10;
/// While a key for the screen's brightness is held: when it counts again, in milliseconds. Windows does that for real keys.
const T_LIGHT: usize = 1;
const AGAIN: (u32, u32) = (400, 60);

/// What is in the middle of the screen, until any key or click.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Board {
    None,
    Keys,
    Quit,
}

/// Never freed once published: the hook may be reading it.
static BINDS: AtomicPtr<Vec<Bind>> = AtomicPtr::new(null_mut());
static MAIN: AtomicU32 = AtomicU32::new(0);
static HOOK: AtomicU32 = AtomicU32::new(0);
/// Every key goes to the program, except the one that turns this off.
pub static PASS: AtomicBool = AtomicBool::new(false);
pub static STIRRED: AtomicBool = AtomicBool::new(false);
/// The windows that can be taken.
pub static OURS: Lock<Vec<isize>> = Lock::new(Vec::new());

/// Touched by the hook thread only.
static mut HELD: [bool; 256] = [false; 256];
static mut WIN_DOWN: bool = false;
static mut WHEEL: HHOOK = null_mut();
/// Part of a notch of the wheel.
static mut TURNED: i32 = 0;
static mut HUSHED: bool = false;
/// Win is down and nothing else was pressed since, key or mouse button.
static mut LONE: bool = false;
static mut UP: Board = Board::None;
/// The mouse hook while such a box is up, and the button whose release goes nowhere, as its press.
static mut CLICK: HHOOK = null_mut();
static mut EATEN: u32 = 0;
/// While a window is held: the message its button sends when it goes up. Then the same for another one pressed meanwhile.
static mut GRAB: u32 = 0;
static mut ALSO: u32 = 0;

/// An unassigned key. Windows opens the Start menu when Win goes down and up with nothing in between.
const NOTHING: u16 = 0xE8;

pub fn set(binds: Vec<Bind>) {
    // Leaks the old list, a few KB per reload.
    BINDS.store(alloc::boxed::Box::into_raw(alloc::boxed::Box::new(binds)), Release);
    // Else it looks for itself when it starts.
    match HOOK.load(Acquire) {
        0 => {}
        t => _ = unsafe { PostThreadMessageW(t, OTHERS, 0, 0) },
    }
}

pub fn get(i: usize) -> Option<Do> {
    unsafe { BINDS.load(Acquire).as_ref() }?.get(i).map(|b| b.what.clone())
}

pub fn start() {
    unsafe {
        MAIN.store(GetCurrentThreadId(), Release);
        let t = CreateThread(null(), 0, Some(run), null(), 0, null_mut());
        SetThreadPriority(t, THREAD_PRIORITY_HIGHEST);
        CloseHandle(t);
    }
}

unsafe extern "system" fn run(_: *mut core::ffi::c_void) -> u32 {
    unsafe {
        let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), GetModuleHandleW(null()), 0);
        if h.is_null() {
            note!("clavier : Windows a refusé le crochet, code {}\r\n", GetLastError());
        }
        let mut m: MSG = zeroed();
        PeekMessageW(&mut m, null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
        HOOK.store(GetCurrentThreadId(), Release);
        let mut ears = null_mut();
        lights(&mut ears);
        let mut held = None;
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            match m.message {
                BOARD => {
                    UP = [Board::None, Board::Keys, Board::Quit][m.wParam.min(2)];
                    watch();
                }
                OTHERS => lights(&mut ears),
                LOCK => {
                    let bar = FindWindowW(crate::bar::CLASS, null());
                    if !bar.is_null() {
                        PostMessageW(bar, crate::bar::LOCKED, m.wParam, (GetKeyState(m.wParam as i32) & 1) as LPARAM);
                    }
                }
                WM_INPUT => {
                    let now = usages(m.lParam as HRAWINPUT).and_then(light);
                    if now != held {
                        held = now;
                        KillTimer(ears, T_LIGHT);
                        if let Some((i, repeat)) = now.and_then(find) {
                            press(i);
                            if repeat {
                                SetTimer(ears, T_LIGHT, AGAIN.0, None);
                            }
                        }
                    }
                }
                WM_TIMER if !m.hwnd.is_null() && m.hwnd == ears => match held.and_then(find) {
                    Some((i, _)) => {
                        press(i);
                        SetTimer(ears, T_LIGHT, AGAIN.1, None);
                    }
                    None => _ = KillTimer(ears, T_LIGHT),
                },
                _ => {}
            }
            DispatchMessageW(&m);
        }
        0
    }
}

/// The page of the keys that are not letters: volume, media, brightness. Windows makes keys of the first two only.
const CONSUMER: u16 = 0x0C;

/// Listens to those keys if a shortcut has one for the brightness, else not.
unsafe fn lights(ears: &mut HWND) {
    unsafe {
        let wanted = BINDS.load(Acquire).as_ref().is_some_and(|b| b.iter().any(|b| matches!(b.key, Key::Brighter | Key::Darker)));
        if wanted == !ears.is_null() {
            return;
        }
        if wanted {
            *ears = CreateWindowExW(0, windows_sys::w!("STATIC"), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), GetModuleHandleW(null()), null());
        }
        let d = RAWINPUTDEVICE { usUsagePage: CONSUMER, usUsage: 1, dwFlags: if wanted { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if wanted { *ears } else { null_mut() } };
        if RegisterRawInputDevices(&d, 1, size_of::<RAWINPUTDEVICE>() as u32) == 0 {
            note!("clavier : touches de luminosité indisponibles, code {}\r\n", GetLastError());
        }
        if !wanted {
            DestroyWindow(*ears);
            *ears = null_mut();
        }
    }
}

/// The keys of that page that are down, as the device says it.
unsafe fn usages(h: HRAWINPUT) -> Option<Vec<u16>> {
    type Usages = unsafe extern "system" fn(i32, u16, u16, *mut u16, *mut u32, *const u64, *const u8, u32) -> i32;
    const DONE: i32 = 0x0011_0000;
    unsafe {
        let head = size_of::<RAWINPUTHEADER>() as u32;
        let mut n = 0;
        GetRawInputData(h, RID_INPUT, null_mut(), &mut n, head);
        let mut b: Vec<u64> = alloc::vec![0; n as usize / 8 + 1];
        if n < head || GetRawInputData(h, RID_INPUT, b.as_mut_ptr().cast(), &mut n, head) != n {
            return None;
        }
        let i = &*b.as_ptr().cast::<RAWINPUT>();
        if i.header.dwType != RIM_TYPEHID {
            return None;
        }
        let mut n = 0;
        GetRawInputDeviceInfoW(i.header.hDevice, RIDI_PREPARSEDDATA, null_mut(), &mut n);
        let mut about: Vec<u64> = alloc::vec![0; n as usize / 8 + 1];
        if n == 0 || GetRawInputDeviceInfoW(i.header.hDevice, RIDI_PREPARSEDDATA, about.as_mut_ptr().cast(), &mut n) == u32::MAX {
            return None;
        }
        let read = crate::sys::late!("hid.dll", "HidP_GetUsages", Usages)?;
        let (mut v, mut many) = (alloc::vec![0u16; 16], 16);
        // The latest report, if there are several.
        let hid = &i.data.hid;
        let report = (&raw const hid.bRawData).cast::<u8>().add((hid.dwSizeHid * hid.dwCount.max(1).wrapping_sub(1)) as usize);
        let done = read(0, CONSUMER, 0, v.as_mut_ptr(), &mut many, about.as_ptr(), report, hid.dwSizeHid) == DONE;
        v.truncate(if done { many as usize } else { 0 });
        Some(v)
    }
}

fn light(down: Vec<u16>) -> Option<Key> {
    down.iter().find_map(|u| match u {
        0x6F => Some(Key::Brighter),
        0x70 => Some(Key::Darker),
        _ => None,
    })
}

/// Tells the hooks that a key or a click is an answer to this, from now on.
pub fn board(b: Board) {
    unsafe { PostThreadMessageW(HOOK.load(Acquire), BOARD, b as usize, 0) };
}

/// The mouse is listened to only while a box is up.
unsafe fn watch() {
    unsafe {
        if UP != Board::None && CLICK.is_null() {
            CLICK = SetWindowsHookExW(WH_MOUSE_LL, Some(on_click), GetModuleHandleW(null()), 0);
        } else if UP == Board::None && EATEN == 0 && !CLICK.is_null() {
            UnhookWindowsHookEx(CLICK);
            CLICK = null_mut();
        }
    }
}

unsafe fn answer(leave: bool) {
    unsafe {
        UP = Board::None;
        PostThreadMessageW(MAIN.load(Acquire), ANSWERED, leave as usize, 0);
        watch();
    }
}

/// A click closes the box and does nothing else: what is under it cannot be seen.
unsafe extern "system" fn on_click(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let m = wp as u32;
            if UP != Board::None && matches!(m, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN) {
                EATEN = m + 1;
                answer(false);
                return 1;
            }
            if EATEN != 0 && m == EATEN {
                EATEN = 0;
                watch();
                return 1;
            }
        }
        CallNextHookEx(null_mut(), code, wp, lp)
    }
}

fn down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

fn mods() -> u8 {
    let win = down(VK_LWIN) || down(VK_RWIN);
    SHIFT * down(VK_SHIFT) as u8 | CTRL * down(VK_CONTROL) as u8 | ALT * down(VK_MENU) as u8 | WIN * win as u8
}

/// The shortcut for this key right now, and whether holding the key repeats it.
fn find(key: Key) -> Option<(usize, bool)> {
    let m = mods();
    let pass = PASS.load(Acquire);
    let binds = unsafe { BINDS.load(Acquire).as_ref() }?;
    let i = binds.iter().position(|b| b.key == key && b.mods == m)?;
    (!pass || binds[i].what == Do::PassKeys).then_some((i, binds[i].repeat))
}

/// True when Start or its search is open. Then releasing Win may do its usual thing, which is to close it.
fn start_menu() -> bool {
    let exe = crate::sys::exe_of(unsafe { GetForegroundWindow() });
    matches!(exe.as_str(), "searchhost.exe" | "startmenuexperiencehost.exe")
}

/// What Windows would do with this undoes the order of the windows: all of them reduced, other desktops, its own layouts.
/// Nothing happens instead, unless a shortcut says otherwise.
fn undoes(vk: u16) -> bool {
    const ONLY: u8 = WIN;
    const WITH_SHIFT: u8 = WIN | SHIFT;
    const WITH_CTRL: u8 = WIN | CTRL;
    !PASS.load(Acquire) && matches!((mods(), vk), (ONLY, VK_D | VK_M | VK_HOME | VK_TAB | VK_Z) | (WITH_SHIFT, VK_M | VK_TAB) | (WITH_CTRL, VK_D | VK_F4 | VK_LEFT | VK_RIGHT))
}

fn press(i: usize) {
    unsafe {
        hush();
        PostThreadMessageW(MAIN.load(Acquire), PRESSED, i, 0);
    }
}

/// Windows must not take the Win key for a lone one.
fn hush() {
    unsafe {
        if !HUSHED && !start_menu() {
            let mut k: [INPUT; 2] = zeroed();
            for (n, k) in k.iter_mut().enumerate() {
                k.r#type = INPUT_KEYBOARD;
                k.Anonymous.ki = KEYBDINPUT { wVk: NOTHING, dwFlags: if n == 1 { KEYEVENTF_KEYUP } else { 0 }, ..zeroed() };
            }
            SendInput(2, k.as_ptr(), size_of::<INPUT>() as i32);
        }
        HUSHED = true;
    }
}

unsafe extern "system" fn on_key(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let vk = (*(lp as *const KBDLLHOOKSTRUCT)).vkCode as usize & 255;
            if vk == NOTHING as usize {
                return CallNextHookEx(null_mut(), code, wp, lp);
            }
            let is_down = wp == WM_KEYDOWN as usize || wp == WM_SYSKEYDOWN as usize;
            if !is_down && matches!(vk as u16, VK_CAPITAL | VK_NUMLOCK | VK_SCROLL) {
                // Looked at once Windows took it into account.
                PostThreadMessageW(HOOK.load(Acquire), LOCK, vk, 0);
            }
            if vk == VK_LWIN as usize || vk == VK_RWIN as usize {
                if is_down && !WIN_DOWN {
                    HUSHED = false;
                    LONE = mods() & !WIN == 0;
                    if !PASS.load(Acquire) && WHEEL.is_null() {
                        WHEEL = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), GetModuleHandleW(null()), 0);
                    }
                } else if !is_down {
                    if GRAB == 0 {
                        deaf();
                    }
                    if core::mem::take(&mut LONE) && let Some((i, _)) = find(ALONE) {
                        press(i);
                    }
                }
                WIN_DOWN = is_down;
            } else if is_down {
                LONE = false;
                let again = HELD[vk];
                let found = find(Key::Vk(vk as u16));
                let modifier = matches!(vk as u16, VK_SHIFT | VK_CONTROL | VK_MENU | VK_LSHIFT..=VK_RMENU);
                if UP != Board::None && !modifier {
                    let what = found.and_then(|(i, _)| BINDS.load(Acquire).as_ref()?.get(i)).map(|b| &b.what);
                    if UP == Board::Quit {
                        // Held since before it was asked: not an answer.
                        if !again {
                            HELD[vk] = true;
                            answer(vk == VK_RETURN as usize || matches!(what, Some(Do::Quit(_))));
                        }
                        return 1;
                    }
                    if !matches!(what, Some(Do::Keys(_))) {
                        answer(false);
                    }
                }
                if let Some((i, repeat)) = found {
                    HELD[vk] = true;
                    if repeat || !again {
                        press(i);
                    }
                    return 1;
                }
                if undoes(vk as u16) {
                    HELD[vk] = true;
                    hush();
                    return 1;
                }
            } else if core::mem::take(&mut HELD[vk]) {
                // The program never saw this key go down.
                return 1;
            }
        }
        CallNextHookEx(null_mut(), code, wp, lp)
    }
}

/// Win is up and nothing is held: the mouse is no longer listened to.
unsafe fn deaf() {
    unsafe {
        if !WHEEL.is_null() {
            UnhookWindowsHookEx(WHEEL);
            WHEEL = null_mut();
        }
    }
}

/// Win and a button: takes the window under the pointer, which then hears nothing of it. True when Windows must not either.
unsafe fn taken(m: u32, p: POINT) -> bool {
    unsafe {
        let tell = |m, w| PostThreadMessageW(MAIN.load(Acquire), m, w, (p.x as i16 as u16 as u32 | (p.y as i16 as u16 as u32) << 16) as LPARAM);
        match m {
            WM_MOUSEMOVE => {
                if GRAB != 0 && !STIRRED.swap(true, AcqRel) {
                    tell(MOVED, 0);
                }
                false
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                // It went up where it could not be seen: on the lock screen, say.
                if GRAB == m + 1 {
                    GRAB = 0;
                    tell(LET, 0);
                }
                if GRAB != 0 {
                    ALSO = m + 1;
                    return true;
                }
                if !WIN_DOWN || PASS.load(Acquire) {
                    return false;
                }
                // Win was held for this, not alone, whatever is under the pointer.
                hush();
                if !matches!(m, WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
                    return false;
                }
                // A dialog stands for the window it belongs to.
                let h = GetAncestor(WindowFromPoint(p), GA_ROOTOWNER) as isize;
                if h == 0 || !OURS.with(|o| o.contains(&h)) {
                    return false;
                }
                GRAB = m + 1;
                tell(if m == WM_LBUTTONDOWN { TAKEN } else { PULLED }, h as usize);
                true
            }
            m if m != 0 && m == ALSO => {
                ALSO = 0;
                true
            }
            m if m != 0 && m == GRAB => {
                GRAB = 0;
                tell(LET, 0);
                if !WIN_DOWN {
                    deaf();
                }
                true
            }
            _ => false,
        }
    }
}

unsafe extern "system" fn on_mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 && wp != WM_MOUSEMOVE as usize {
            LONE = false;
        }
        if code == HC_ACTION as i32 && taken(wp as u32, (*(lp as *const MSLLHOOKSTRUCT)).pt) {
            return 1;
        }
        if code == HC_ACTION as i32 && wp == WM_MOUSEWHEEL as usize {
            let by = ((*(lp as *const MSLLHOOKSTRUCT)).mouseData >> 16) as i16 as i32;
            if let Some((i, _)) = find(if by > 0 { Key::WheelUp } else { Key::WheelDown }) {
                let n = crate::sys::notches(&mut *(&raw mut TURNED), by);
                if n == 0 {
                    // Win was held for this, not alone.
                    hush();
                }
                (0..n.abs()).for_each(|_| press(i));
                return 1;
            }
        }
        CallNextHookEx(null_mut(), code, wp, lp)
    }
}
