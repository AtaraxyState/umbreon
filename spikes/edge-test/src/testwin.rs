//! A plain window standing in for an app. It counts, so a frozen picture is easy to spot, and can freeze on demand.
use core::fmt::Write;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::Sleep;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

pub const CLASS: *const u16 = w!("UmbreonTestWindow");
/// Makes the window stop answering for `wparam` milliseconds.
pub const FREEZE: u32 = WM_APP + 1;

static mut TICKS: u32 = 0;
static mut NUMBER: u32 = 0;

struct Text([u16; 600], usize);
impl Write for Text {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for c in s.encode_utf16() {
            if self.1 < 600 {
                self.0[self.1] = c;
                self.1 += 1;
            }
        }
        Ok(())
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_TIMER => {
                TICKS += 1;
                InvalidateRect(h, null(), FALSE);
            }
            FREEZE => Sleep(wp as u32),
            WM_CLOSE => {}
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = zeroed();
                let dc = BeginPaint(h, &mut ps);
                let mut r: RECT = zeroed();
                GetClientRect(h, &mut r);
                let dpi = GetDpiForWindow(h) as i32;
                let f = CreateFontW(-15 * dpi / 96, 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI"));
                let old = SelectObject(dc, f);
                SetBkColor(dc, 0x35231f);
                SetTextColor(dc, 0xf5cac0);
                let (n, ticks) = (NUMBER, TICKS);
                let mut t = Text([0; 600], 0);
                let _ = write!(
                    t,
                    "Fenêtre {n}     {}.{} s\n\nCtrl+Alt+Gauche / Droite   défiler\nCtrl+Alt+R   changer la largeur\n\
                     Ctrl+Alt+P   porte de la souris : oui / non\nCtrl+Alt+B   mesurer (40 s, ne touche à rien)\nCtrl+Alt+Q   quitter",
                    ticks / 4,
                    ticks % 4 * 25
                );
                ExtTextOutW(dc, 0, 0, ETO_OPAQUE, &r, null(), 0, null());
                let pad = 28 * dpi / 96;
                (r.left, r.top) = (pad, pad);
                DrawTextW(dc, t.0.as_mut_ptr(), t.1 as i32, &mut r, DT_NOPREFIX);
                SelectObject(dc, old);
                DeleteObject(f);
                EndPaint(h, &ps);
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}

pub fn main(n: u32) -> u32 {
    unsafe {
        NUMBER = n;
        let inst = GetModuleHandleW(null());
        let c = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(proc),
            hInstance: inst,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: CLASS,
            ..zeroed()
        };
        RegisterClassExW(&c);
        let h = CreateWindowExW(0, CLASS, w!("Umbreon test"), WS_OVERLAPPEDWINDOW, 80, 80, 900, 700, null_mut(), null_mut(), inst, null());
        ShowWindow(h, SW_SHOWNOACTIVATE);
        SetTimer(h, 1, 250, None);
        let mut m: MSG = zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&m);
        }
    }
    0
}
