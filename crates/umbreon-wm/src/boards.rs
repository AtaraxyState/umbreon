//! The list of shortcuts, or the question before leaving, in the middle of a screen. The window manager opens and closes
//! them: it hears every key and every click, and any of them closes these.
use crate::panel::{self, Sheet};
use crate::settings;
use alloc::string::String;
use alloc::vec::Vec;
use core::ptr::{null, null_mut};
use umbreon_config::Config;
use umbreon_ui::boxes::*;
use umbreon_ui::canvas::Canvas;
use umbreon_ui::font::Fonts;
use umbreon_win::screen;
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const CLASS: *const u16 = w!("UmbreonBoard");
const NAME: &str = "Umbreon";

/// Its window, whether it is the question, on which monitor.
static mut UP: Option<(HWND, bool, usize)> = None;
/// What is wrong with the settings, at the top.
static mut BANNER: HWND = null_mut();
/// Its timer: warnings go away.
const T_GONE: usize = 1;

pub fn start() {
    unsafe {
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), lpszClassName: CLASS, ..core::mem::zeroed() };
        RegisterClassW(&c);
    }
}

pub fn hide() {
    unsafe {
        if let Some((h, ..)) = (*(&raw mut UP)).take() {
            DestroyWindow(h);
        }
    }
}

pub fn show(quit: bool, out: usize, fonts: &mut Fonts) {
    hide();
    let m = screen::read();
    let Some(mon) = m.rect[..m.n].get(out).or(m.rect[..m.n].first()) else { return };
    let k = m.dpi[out.min(m.n - 1)] as f32 / 96.0;
    let Ok(cfg) = settings::read(false) else { return };
    let c = colours(&cfg);
    let b = if quit { Board::quit(NAME, &c, k) } else { Board::shortcuts(NAME, "Win", &cfg.written, &c, (mon.w() as f32, mon.h() as f32), k) };
    if let Some(h) = open(&b, mon, None, WS_EX_TRANSPARENT, fonts) {
        unsafe { UP = Some((h, quit, out)) };
    }
}

fn colours(cfg: &Config) -> Colours {
    let mut c = Colours::default();
    for (to, from) in [&mut c.ground, &mut c.text, &mut c.muted, &mut c.accent, &mut c.second, &mut c.error].into_iter().zip(cfg.colours) {
        *to = from.unwrap_or(*to);
    }
    c
}

/// Shows `b` in the middle of the monitor, or this far from its top.
fn open(b: &Board, mon: &Rect, top: Option<i32>, style: u32, fonts: &mut Fonts) -> Option<HWND> {
    let edge = b.margin();
    let (w, h) = ((b.w + 2.0 * edge) as i32, (b.h + 2.0 * edge) as i32);
    // Larger than the screen, its beginning at least is seen.
    let y = top.unwrap_or((mon.h() - b.h as i32) / 2).max(0) - edge as i32;
    let r = Rect::at(mon.l + ((mon.w() - b.w as i32) / 2).max(0) - edge as i32, mon.t + y, w, h);
    // Kept by Windows once shown.
    let mut s = Sheet::new(w, h)?;
    let px = s.all();
    px.fill(0);
    b.draw(&mut Canvas::new(px, w, h), fonts, edge, edge);
    unsafe {
        let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | style;
        let hw = CreateWindowExW(ex, CLASS, null(), WS_POPUP, r.l, r.t, w, h, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        s.show(hw, &r);
        ShowWindow(hw, SW_SHOWNOACTIVATE);
        panel::raise(hw);
        Some(hw)
    }
}

/// `told`: "error" or "warning", then a line for each thing: "config.toml:2:5: what". Nothing when all is well again.
pub fn banner(told: &str, out: usize, fonts: &mut Fonts) {
    unsafe {
        if !BANNER.is_null() {
            DestroyWindow(BANNER);
            BANNER = null_mut();
        }
    }
    let mut lines = told.lines();
    let error = lines.next().is_some_and(|l| l == "error");
    let all: Vec<(String, String)> = lines.map(|l| if error { l.split_once(": ").unwrap_or(("", l)) } else { ("", l) }).map(|(a, b)| (a.into(), b.into())).collect();
    let m = screen::read();
    let Some(mon) = m.rect[..m.n].get(out).or(m.rect[..m.n].first()).filter(|_| !all.is_empty()) else { return };
    let k = m.dpi[out.min(m.n - 1)] as f32 / 96.0;
    // Settings that cannot be read say nothing about colours.
    let c = settings::read(false).map_or(Colours::default(), |cfg| colours(&cfg));
    let b = Board::banner(error, &all, &c, mon.w() as f32, k);
    if let Some(h) = open(&b, mon, Some((BANNER_TOP * k) as i32), 0, fonts) {
        unsafe {
            BANNER = h;
            if !error {
                SetTimer(h, T_GONE, BANNER_STAY, None);
            }
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        // Time is up, or a click.
        if h == BANNER && matches!(m, WM_TIMER | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
            BANNER = null_mut();
            DestroyWindow(h);
            return 0;
        }
        DefWindowProcW(h, m, wp, lp)
    }
}

/// Monitors changed.
pub fn screens(fonts: &mut Fonts) {
    if let Some((_, quit, out)) = unsafe { *(&raw const UP) } {
        show(quit, out, fonts);
    }
}
