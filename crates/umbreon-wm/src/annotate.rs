//! Drawing on a screenshot before keeping it: a window as large as the monitor. What it shows, and what the mouse and the
//! keyboard do in it, is `umbreon_ui::annotate`.
use crate::panel::{self, Sheet};
use crate::sound::{self, Sound};
use crate::{later, pic, shot, sys};
use alloc::string::String;
use core::mem::zeroed;
use core::ptr::{null, null_mut};
use umbreon_ui::annotate::{Ask, Editor, Tools};
use umbreon_ui::canvas::Picture;
use umbreon_ui::edit::{Key, Mods};
use umbreon_ui::font::Fonts;
use umbreon_ui::style::Palette;
use umbreon_win::clock::micros;
use umbreon_win::{screen, wins};
use strip_core::Rect;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const CLASS: *const u16 = w!("UmbreonAnnotate");
const T_TIP: usize = 1;
const T_KEYS: usize = 2;
/// WM_MOUSELEAVE, which windows-sys keeps with the common controls.
const WM_MOUSELEAVE: u32 = 0x02A3;

struct State {
    h: HWND,
    at: Rect,
    k: f32,
    /// The monitor.
    name: String,
    sheet: Sheet,
    e: Editor,
    look: Palette,
    /// The window used before, for another picture.
    front: isize,
    /// What it remembered when it opened.
    was: Tools,
    /// The pointer is in the window.
    inside: bool,
    /// When it last had to take the keyboard back, and how many times in a row.
    back: (f32, u32),
    /// How many times it was drawn, and how long that took: in all, and at most.
    count: (u32, i64, i64),
}

static mut STATE: Option<State> = None;

fn state() -> &'static mut Option<State> {
    unsafe { &mut *(&raw mut STATE) }
}

pub fn start() {
    unsafe {
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: CLASS, ..zeroed() };
        RegisterClassW(&c);
    }
}

pub fn busy() -> bool {
    state().as_ref().is_some_and(|s| s.e.moves())
}

/// One at a time, and nothing else is captured meanwhile.
pub fn refuses() -> bool {
    let open = state().is_some();
    if open {
        shot::failed("An annotation overlay is already active");
    }
    open
}

/// Draws on a picture already kept.
pub fn file(path: &str) {
    if refuses() {
        return;
    }
    let (path, front) = (sys::wide(path), unsafe { GetForegroundWindow() } as isize);
    later::run(
        move || pic::within(&path, i16::MAX as i32, i16::MAX as i32),
        move |p| match p {
            Some(p) => begin(p, front),
            None => shot::failed("Failed to open the screenshot"),
        },
    );
}

/// The monitor of that name, else the one under the pointer: where it is, how large 100 % is there, and its name.
fn monitor(name: &str) -> (Rect, f32, String) {
    let m = screen::read();
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    let called = |n: usize| String::from_utf16_lossy(&m.dev[n][..m.dev[n].iter().position(|c| *c == 0).unwrap_or(32)]);
    let n = (0..m.n).find(|n| called(*n) == name).or_else(|| (0..m.n).find(|n| m.rect[*n].has(p.x, p.y))).unwrap_or(m.primary);
    (m.rect[n], m.dpi[n] as f32 / 96.0, called(n))
}

/// Draws on this picture. `front`: the window used before.
pub fn begin(p: Picture, front: isize) {
    if refuses() {
        return;
    }
    let start = micros();
    let (at, k, name) = monitor("");
    let Some(sheet) = Sheet::new(at.w(), at.h()) else { return shot::failed("Not enough memory") };
    let was = Tools::read(&sys::read(&sys::local("annotate.txt")).unwrap_or_default());
    let size = (p.w, p.h);
    let look = Palette::from_all([0; 20]);
    let ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
    let h = unsafe { CreateWindowExW(ex, CLASS, w!("Annotation"), WS_POPUP, at.l, at.t, at.w(), at.h(), null_mut(), null_mut(), GetModuleHandleW(null()), null()) };
    let e = Editor::new(p, (at.w(), at.h(), k), &name, was.clone(), &look);
    *state() = Some(State { h, at, k, name, sheet, e, look, front, was, inside: false, back: (0.0, 0), count: (0, 0, 0) });
    // Whole from the first moment.
    panel::draw_annotation();
    if let Some(s) = state() {
        s.sheet.show(h, &s.at);
        unsafe { ShowWindow(h, SW_SHOWNOACTIVATE) };
        panel::raise(h);
        panel::keyboard(h);
    }
    note!("annotation: picture of {} x {}, opened in {} ms\r\n", size.0, size.1, (micros() - start) / 1000);
}

pub fn frame(fonts: &mut Fonts, look: &Palette) {
    let Some(s) = state() else { return };
    let start = micros();
    if s.look != *look {
        s.look = *look;
        s.e.dress(look);
    }
    let parts = s.e.frame(s.sheet.all(), fonts, panel::time());
    for p in &parts {
        s.sheet.touch(s.h, &s.at, &Rect::new(p.x as i32, p.y as i32, p.right() as i32, p.bottom() as i32));
    }
    let took = micros() - start;
    s.count = (s.count.0 + 1, s.count.1 + took, s.count.2.max(took));
}

/// It goes. Whoever had the keyboard gets it back, unless something else of ours comes next.
fn close(next: bool) -> Option<State> {
    let s = state().take()?;
    unsafe { DestroyWindow(s.h) };
    if s.e.tools != s.was {
        sys::write(&sys::local("annotate.txt"), &s.e.tools.write());
    }
    if !next {
        sys::send("bar-done");
    }
    let (n, all, most) = s.count;
    note!("annotation: drawn {n} times, {} us on average, {} us at most\r\n", all / n.max(1) as i64, most);
    Some(s)
}

/// Monitors came, went or changed: the same work goes on where there is room.
pub fn screens() {
    let Some(s) = state() else { return };
    let (at, k, name) = monitor(&s.name);
    if (at, k) == (s.at, s.k) {
        return;
    }
    let Some(sheet) = Sheet::new(at.w(), at.h()) else { return };
    s.e.refit((at.w(), at.h(), k), &name);
    (s.sheet, s.at, s.k, s.name) = (sheet, at, k, name);
    unsafe { SetWindowPos(s.h, HWND_TOPMOST, at.l, at.t, at.w(), at.h(), SWP_NOACTIVATE) };
}

/// What a window shows, even under others.
fn window(h: HWND) -> Option<Picture> {
    if unsafe { IsWindow(h) == 0 || IsWindowVisible(h) == 0 || IsIconic(h) != 0 } {
        return None;
    }
    let (o, b) = (wins::outer(h), wins::border(h));
    let mut all = Sheet::new(o.w(), o.h())?;
    if !all.print(h) {
        return None;
    }
    let (w, high) = (o.w() - b.l - b.r, o.h() - b.t - b.b);
    if w < 1 || high < 1 {
        return None;
    }
    let (wide, px) = (o.w() as usize, all.all());
    let px = (b.t..b.t + high).flat_map(|y| &px[y as usize * wide + b.l as usize..][..w as usize]).map(|c| c | 0xFF00_0000).collect();
    Some(Picture { w, h: high, px })
}

fn act(a: Ask) {
    let Some(s) = state() else { return };
    match a {
        Ask::Stay => {}
        Ask::Close => _ = close(false),
        // All three keep it and copy it, as every screenshot.
        Ask::Copy | Ask::Save | Ask::Done => {
            let (p, around) = (s.e.result(panel::fonts()), s.e.frame_of());
            close(false);
            shot::keep(p, "annotated", around, false);
        }
        Ask::Region => {
            let front = s.front;
            close(true);
            // Until it is off the screen: the picture is taken from there.
            (0..2).for_each(|_| _ = unsafe { DwmFlush() });
            shot::region(shot::For::Editor(front));
        }
        Ask::Window => match window(s.front as HWND) {
            Some(p) => {
                let front = s.front;
                close(true);
                sound::play(Sound::Capture);
                begin(p, front);
            }
            None => shot::failed("The window that was focused when the editor opened is no longer available"),
        },
    }
}

/// The keyboard is ours as long as it is open: what is typed must not end up in a window under it, which was only given the
/// keyboard because another one closed. Except for our own panels, and for who insists more than us.
fn again(s: &mut State) {
    let f = unsafe { GetForegroundWindow() };
    let mut id = 0;
    unsafe { GetWindowThreadProcessId(f, &mut id) };
    let now = panel::time();
    if f == s.h || s.back.1 >= 20 && now - s.back.0 < 1000.0 {
        unsafe { KillTimer(s.h, T_KEYS) };
    } else if id != unsafe { GetCurrentProcessId() } {
        s.back = (now, if now - s.back.0 < 1000.0 { s.back.1 + 1 } else { 0 });
        panel::raise(s.h);
        panel::keyboard(s.h);
    }
}

fn mods() -> Mods {
    let down = |k: u16| unsafe { GetKeyState(k as i32) } < 0;
    Mods { shift: down(VK_SHIFT), ctrl: down(VK_CONTROL), alt: down(VK_MENU) }
}

/// Ctrl with one of the keys that zoom, wherever the keyboard has them.
fn zooms(wp: WPARAM) -> Option<Key> {
    let m = mods();
    if !m.ctrl || m.alt {
        return None;
    }
    let c = match wp as u16 {
        VK_0 | VK_NUMPAD0 => '0',
        VK_ADD => '+',
        VK_SUBTRACT => '-',
        k => match unsafe { MapVirtualKeyW(k as u32, MAPVK_VK_TO_CHAR) } as u8 {
            b'+' | b'=' => '+',
            b'-' => '-',
            _ => return None,
        },
    };
    Some(Key::Char(c))
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let Some(s) = state().as_mut().filter(|s| s.h == h) else { return DefWindowProcW(h, m, wp, lp) };
        let (x, y) = (lp as i16 as f32 + 0.5, (lp >> 16) as i16 as f32 + 0.5);
        let f = panel::fonts();
        match m {
            WM_LBUTTONDOWN => {
                SetCapture(h);
                KillTimer(h, T_TIP);
                s.e.press(x, y, mods(), f);
            }
            WM_MOUSEMOVE => {
                if !s.inside {
                    s.inside = true;
                    TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
                }
                let had = s.e.hot();
                s.e.moved(x, y, mods(), f, panel::time());
                if s.e.hot() != had {
                    KillTimer(h, T_TIP);
                    if s.e.puzzled() {
                        SetTimer(h, T_TIP, 500, None);
                    }
                }
            }
            WM_LBUTTONUP => {
                let a = s.e.release(x, y, f);
                ReleaseCapture();
                act(a);
            }
            // Something took the mouse in the middle of it: what was drawn so far counts.
            WM_CAPTURECHANGED => _ = s.e.release(-1.0, -1.0, f),
            WM_RBUTTONUP => s.e.right(x, y, f),
            WM_MOUSELEAVE => {
                s.inside = false;
                KillTimer(h, T_TIP);
                s.e.left(panel::time());
            }
            WM_MOUSEWHEEL => {
                let mut p = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
                ScreenToClient(h, &mut p);
                s.e.wheel(p.x as f32 + 0.5, p.y as f32 + 0.5, (wp >> 16) as i16 as f32 / 120.0, mods());
            }
            WM_KEYDOWN | WM_CHAR => {
                if let Some(k) = (m == WM_KEYDOWN).then(|| zooms(wp)).flatten() {
                    s.e.key(k, mods(), f);
                } else if let Some((k, m)) = panel::typed(m, wp) {
                    let a = s.e.key(k, m, f);
                    act(a);
                }
            }
            WM_SETCURSOR => {
                let mut p = POINT { x: 0, y: 0 };
                GetCursorPos(&mut p);
                ScreenToClient(h, &mut p);
                SetCursor(LoadCursorW(null_mut(), if s.e.draws_at(p.x as f32, p.y as f32) { IDC_CROSS } else { IDC_ARROW }));
                return 1;
            }
            WM_ACTIVATE => {
                if wp & 0xFFFF == WA_INACTIVE as usize {
                    SetTimer(h, T_KEYS, 60, None);
                }
            }
            WM_TIMER if wp == T_KEYS => again(s),
            WM_TIMER => {
                KillTimer(h, T_TIP);
                s.e.explain();
            }
            WM_CLOSE => act(Ask::Close),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}
