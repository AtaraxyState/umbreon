//! One monitor larger than it is, about the pointer. Windows' own magnifier enlarges all monitors together; this is its other
//! form, a lens, as large as the monitor and letting clicks through. It exists only while something is enlarged.
use crate::panel;
use crate::sys::late;
use alloc::vec::Vec;
use core::mem::zeroed;
use core::ptr::{null, null_mut};
use umbreon_ui::zoom::Zoom;
use umbreon_win::clock::micros;
use umbreon_win::screen;
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Magnification::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const CLASS: *const u16 = w!("UmbreonLens");

struct Lens {
    at: Rect,
    zoom: Zoom,
    h: HWND,
    glass: HWND,
    shown: bool,
}

static mut LENSES: Vec<Lens> = Vec::new();
/// Windows draws the pointer; the lens does otherwise.
static mut POINTER: bool = true;
/// How many pictures, how long to make them all and the longest, for the log.
static mut COUNT: (u32, i64, i64) = (0, 0, 0);

fn lenses() -> &'static mut Vec<Lens> {
    unsafe { &mut *(&raw mut LENSES) }
}

type Plain = unsafe extern "system" fn() -> i32;
type Show = unsafe extern "system" fn(i32) -> i32;
type Source = unsafe extern "system" fn(HWND, RECT) -> i32;
type Transform = unsafe extern "system" fn(HWND, *mut MAGTRANSFORM) -> i32;

fn now() -> f64 {
    micros() as f64 / 1000.0
}

fn pointer() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

pub fn start() {
    unsafe {
        let c = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: GetModuleHandleW(null()), lpszClassName: CLASS, ..zeroed() };
        RegisterClassW(&c);
    }
}

/// What it shows changes at any time: it is drawn again for each picture of the screen.
pub fn busy() -> bool {
    !lenses().is_empty()
}

/// "zoom-in", "zoom-out" or "zoom-reset", on the monitor under the pointer.
pub fn command(what: &str) {
    let (x, y) = pointer();
    let m = screen::read();
    let Some(at) = m.rect[..m.n].iter().find(|r| r.has(x, y)) else { return };
    let i = match lenses().iter().position(|l| l.at == *at) {
        Some(i) => i,
        None if what == "zoom-in" => {
            let Some(l) = open(at) else { return };
            lenses().push(l);
            lenses().len() - 1
        }
        None => return,
    };
    let z = &mut lenses()[i].zoom;
    match what {
        "zoom-in" => z.step(true, now()),
        "zoom-out" => z.step(false, now()),
        _ => z.reset(now()),
    }
}

fn open(at: &Rect) -> Option<Lens> {
    unsafe {
        if lenses().is_empty() && late!("magnification.dll", "MagInitialize", Plain)?() == 0 {
            note!("zoom : loupe indisponible, code {}\r\n", GetLastError());
            return None;
        }
        let inst = GetModuleHandleW(null());
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let h = CreateWindowExW(ex, CLASS, null(), WS_POPUP, at.l, at.t, at.w(), at.h(), null_mut(), null_mut(), inst, null());
        SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
        // Pictures of the screen show it as it is.
        SetWindowDisplayAffinity(h, WDA_EXCLUDEFROMCAPTURE);
        let glass = CreateWindowExW(0, WC_MAGNIFIERW, null(), WS_CHILD | WS_VISIBLE | MS_SHOWMAGNIFIEDCURSOR as u32, 0, 0, at.w(), at.h(), h, null_mut(), inst, null());
        if glass.is_null() {
            note!("zoom : pas de loupe, code {}\r\n", GetLastError());
            DestroyWindow(h);
            return None;
        }
        Some(Lens { at: *at, zoom: Zoom::default(), h, glass, shown: false })
    }
}

fn show_pointer(on: bool) {
    unsafe {
        if core::mem::replace(&mut *(&raw mut POINTER), on) != on
            && let Some(f) = late!("magnification.dll", "MagShowSystemCursor", Show)
        {
            if f(on as i32) == 0 {
                note!("zoom : pointeur, code {}\r\n", GetLastError());
            }
        }
    }
}

pub fn frame() {
    let (now, (x, y)) = (now(), pointer());
    let on = lenses().iter().any(|l| l.at.has(x, y) && l.zoom.is_on(now));
    if !on {
        show_pointer(true);
    }
    lenses().retain_mut(|l| {
        if !l.zoom.is_on(now) {
            unsafe { DestroyWindow(l.h) };
            return false;
        }
        l.zoom.follow(&l.at, x, y);
        let start = micros();
        l.draw(now);
        let took = micros() - start;
        unsafe { COUNT = (COUNT.0 + 1, COUNT.1 + took, COUNT.2.max(took)) };
        true
    });
    if on {
        show_pointer(false);
    }
    if lenses().is_empty() {
        close();
    }
}

fn close() {
    show_pointer(true);
    unsafe {
        let (n, all, longest) = core::mem::take(&mut *(&raw mut COUNT));
        note!("zoom : {n} images, {} µs chacune, la plus longue {} µs\r\n", all / n.max(1) as i64, longest);
        if let Some(f) = late!("magnification.dll", "MagUninitialize", Plain) {
            f();
        }
    }
}

/// Monitors came, went or changed: as they are, again.
pub fn screens() {
    if !lenses().is_empty() {
        lenses().drain(..).for_each(|l| _ = unsafe { DestroyWindow(l.h) });
        close();
    }
}

/// Something to see lies above. The invisible windows that take the pointer from a monitor to the next do not count: the
/// window manager would put them back at once.
fn covered(h: HWND) -> bool {
    unsafe {
        let mut p = GetWindow(h, GW_HWNDPREV);
        while !p.is_null() {
            let mut r = zeroed();
            if IsWindowVisible(p) != 0 && GetWindowRect(p, &mut r) != 0 && r.right - r.left > 1 && r.bottom - r.top > 1 && !lenses().iter().any(|l| l.h == p) {
                return true;
            }
            p = GetWindow(p, GW_HWNDPREV);
        }
        false
    }
}

impl Lens {
    fn draw(&mut self, now: f64) {
        let (f, _) = self.zoom.factor(now);
        let (l, t, w, h) = self.zoom.part(&self.at, now);
        let whole = |v: f64| (v + 65536.5) as i32 - 65536;
        let r = RECT { left: whole(l), top: whole(t), right: whole(l) + w as i32 + 1, bottom: whole(t) + h as i32 + 1 };
        unsafe {
            let (Some(turn), Some(from)) = (late!("magnification.dll", "MagSetWindowTransform", Transform), late!("magnification.dll", "MagSetWindowSource", Source)) else { return };
            let f = f as f32;
            turn(self.glass, &mut MAGTRANSFORM { v: [f, 0.0, 0.0, 0.0, f, 0.0, 0.0, 0.0, 1.0] });
            from(self.glass, r);
            InvalidateRect(self.glass, null(), 1);
            if !self.shown {
                self.shown = true;
                ShowWindow(self.h, SW_SHOWNOACTIVATE);
            }
            // Menus and the like come above it: it goes back over them, and shows them.
            if covered(self.h) {
                panel::raise(self.h);
            }
        }
    }
}
