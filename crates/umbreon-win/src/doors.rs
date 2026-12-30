//! Lets the mouse cross between monitors that only touch at a corner.
//!
//! Each door is an invisible one-pixel window on the edge. It costs nothing until the cursor reaches it, unlike a permanent
//! mouse hook, which would wake this program for every mouse movement. While a program holds the mouse (dragging), windows
//! under the cursor hear nothing, so a hook is installed for the length of the drag only.
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use strip_core::{Rect, desk::*};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::ValidateRect;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GMMP_USE_DISPLAY_POINTS, GetAsyncKeyState, GetMouseMovePointsEx, MOUSEMOVEPOINT, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

pub struct Doors {
    mons: [Rect; MAX],
    /// How high each really is, in millimetres. 0 when nobody knows.
    pub mm: [i32; MAX],
    nm: usize,
    d: [Door; MAX * 2],
    nd: usize,
    h: [HWND; MAX * 2],
    hook: HHOOK,
    /// The program let go of the mouse, or another one did, with a button still down.
    loose: bool,
    events: HWINEVENTHOOK,
    pub on: bool,
    /// The cursor goes on past a door as far as it meant to, and level with where it left.
    pub smooth: bool,
    pub crossed: u32,
    /// How much further than the edge the last one went.
    pub last: i32,
    pub dragged: u32,
}

static mut D: Doors = Doors {
    mons: [Rect::new(0, 0, 0, 0); MAX],
    mm: [0; MAX],
    nm: 0,
    d: [Door { on: 0, to: 0, side: Side::Left }; MAX * 2],
    nd: 0,
    h: [null_mut(); MAX * 2],
    hook: null_mut(),
    loose: false,
    events: null_mut(),
    on: false,
    smooth: true,
    crossed: 0,
    last: 0,
    dragged: 0,
};

/// Only touched from the worker's single thread: Windows calls the hooks below on the thread that installed them.
pub fn doors() -> &'static mut Doors {
    unsafe { &mut *(&raw mut D) }
}

impl Doors {
    fn mons(&self) -> &[Rect] {
        &self.mons[..self.nm]
    }
    /// How high the monitors on both sides of this door are, or the same when it does not matter.
    fn real(&self, d: &Door) -> (i32, i32) {
        let (a, b) = (self.mm[d.on], self.mm[d.to]);
        if self.smooth && matches!(d.side, Side::Left | Side::Right) && a > 0 && b > 0 { (a, b) } else { (1, 1) }
    }
    pub fn list(&self) -> &[Door] {
        &self.d[..self.nd]
    }
    pub fn set(&mut self, on: bool) {
        self.on = on;
        for h in &self.h[..self.nd] {
            unsafe { ShowWindow(*h, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
        }
    }
}

/// Puts the doors back above everything. A window that is always on top and was used since covers them: the taskbar after a
/// click, a pinned window against the edge.
pub fn raise() {
    let s = doors();
    for h in s.h[..s.nd].iter().filter(|_| s.on) {
        unsafe { SetWindowPos(*h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
    }
    // Last: a door along the edge has a whole side to be crossed by, a corner one pixel.
    crate::corners::raise();
}

/// Where the mouse meant to go before it was put at `p`, the latest first: Windows keeps it, past the edge too, so nothing has to
/// follow the mouse. It only answers about a place it noted, which the one at the edge is not.
fn past(p: (i32, i32)) -> ([(i32, i32); 16], usize) {
    let (mut b, mut out) = ([MOUSEMOVEPOINT::default(); 17], [(0, 0); 16]);
    // It writes and reads places left of or above the main monitor on 16 bits.
    let from = MOUSEMOVEPOINT { x: p.0 & 0xFFFF, y: p.1 & 0xFFFF, time: 0, dwExtraInfo: 0 };
    let n = unsafe { GetMouseMovePointsEx(size_of::<MOUSEMOVEPOINT>() as u32, &from, b.as_mut_ptr(), 17, GMMP_USE_DISPLAY_POINTS) };
    // An older move is another gesture.
    let n = b[..n.clamp(0, 17) as usize].iter().skip(1).take_while(|q| b[0].time.wrapping_sub(q.time) < 100).count();
    for (o, q) in out.iter_mut().zip(&b[1..1 + n]) {
        *o = (q.x as u16 as i16 as i32, q.y as u16 as i16 as i32);
    }
    (out, n)
}

unsafe extern "system" fn door_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_MOUSEMOVE => {
                let s = doors();
                let mut p = POINT { x: 0, y: 0 };
                GetCursorPos(&mut p);
                if let Some(i) = s.h[..s.nd].iter().position(|&x| x == h) {
                    let real = s.real(&s.d[i]);
                    let at = s.d[i].land(s.mons(), p.x, p.y, 0, real);
                    SetCursorPos(at.0, at.1);
                    let mut more = 0;
                    if s.smooth {
                        let (b, n) = past(at);
                        more = s.d[i].thrust(s.mons(), &b[..n]);
                        if more > 0 {
                            let (x, y) = s.d[i].land(s.mons(), p.x, p.y, more, real);
                            SetCursorPos(x, y);
                        }
                    }
                    s.crossed += 1;
                    s.last = more;
                }
                0
            }
            WM_PAINT => {
                ValidateRect(h, null());
                0
            }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

unsafe extern "system" fn drag_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let s = doors();
        if code == HC_ACTION as i32 && wp == WM_MOUSEMOVE as usize && s.on {
            let to = (*(lp as *const MSLLHOOKSTRUCT)).pt;
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            let hit = |d: &&Door| s.mons()[d.on].has(p.x, p.y) && d.passed(s.mons(), to.x, to.y);
            if let Some(d) = s.d[..s.nd].iter().find(hit) {
                // Here Windows tells how far the mouse meant to go.
                let more = if s.smooth { d.beyond(s.mons(), to.x, to.y) } else { 0 };
                let (x, y) = d.land(s.mons(), to.x, to.y, more, s.real(d));
                SetCursorPos(x, y);
                s.dragged += 1;
                return 1;
            }
        }
        if s.loose && matches!(wp as u32, WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP) {
            unhook(s);
        }
        CallNextHookEx(null_mut(), code, wp, lp)
    }
}

fn pressed() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(*k as i32) < 0 })
}

fn hook(s: &mut Doors) {
    if s.hook.is_null() {
        s.hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(drag_hook), GetModuleHandleW(null()), 0) };
    }
}

/// Another window came to the front. A console that a click brings there keeps the mouse until the button is let go, and tells
/// nobody: no capture is announced, and the doors hear nothing.
pub fn front() {
    let s = doors();
    if s.on && s.hook.is_null() && pressed() {
        hook(s);
        s.loose = true;
    }
}

fn unhook(s: &mut Doors) {
    unsafe { UnhookWindowsHookEx(s.hook) };
    (s.hook, s.loose) = (null_mut(), false);
}

unsafe extern "system" fn on_capture(_: HWINEVENTHOOK, e: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    let s = doors();
    // Moving a window is reported twice, as a capture and as a move. Either is enough.
    let start = e == EVENT_SYSTEM_CAPTURESTART || e == EVENT_SYSTEM_MOVESIZESTART;
    if start && s.on {
        s.loose = false;
        hook(s);
    } else if !start && !s.hook.is_null() {
        // A click on a window behind makes the one in front let go, which is told after the new one took hold.
        s.loose = pressed();
        if !s.loose {
            unhook(s);
        }
    }
}

/// Opens the doors, or moves them after a change of monitors. `before` is how the monitors stood, `now` how they stand.
pub fn open(before: &[Rect], now: &[Rect]) {
    let s = doors();
    s.nm = now.len();
    s.mons[..now.len()].copy_from_slice(now);
    (s.d, s.nd) = strip_core::desk::doors(before);
    unsafe {
        for h in &mut s.h {
            if !h.is_null() {
                DestroyWindow(*h);
                *h = null_mut();
            }
        }
        let inst = GetModuleHandleW(null());
        let c = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(door_proc),
            hInstance: inst,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: w!("UmbreonDoor"),
            ..zeroed()
        };
        RegisterClassExW(&c);
        for i in 0..s.nd {
            let r = s.d[i].line(now);
            // NOREDIRECTIONBITMAP: Windows keeps no picture of the window at all.
            let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
            s.h[i] = CreateWindowExW(ex, w!("UmbreonDoor"), null(), WS_POPUP, r.l, r.t, r.w(), r.h(), null_mut(), null_mut(), inst, null());
        }
        if s.events.is_null() {
            let f = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            s.events = SetWinEventHook(EVENT_SYSTEM_CAPTURESTART, EVENT_SYSTEM_MOVESIZEEND, null_mut(), Some(on_capture), 0, 0, f);
        }
    }
    s.set(true);
}
