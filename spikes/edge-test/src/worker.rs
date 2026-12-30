//! Arranges the monitors, scrolls the windows, measures, writes the report.
use crate::{meter, testwin};
use umbreon_win::clock::Clock;
use umbreon_win::{doors, rt, screen, wins};
use core::fmt::{self, Write};
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use strip_core::{Rect, desk, spring::Spring, strip};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::JobObjects::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const COLS: usize = 8;
const FRAMES: usize = 8192;
const TEST_WINDOWS: usize = 4;

#[derive(Clone, Copy)]
struct Col {
    h: HWND,
    extent: f64,
    border: Rect,
    dpi: u32,
    asked: Rect,
    shown: bool,
    test: bool,
}

struct Stats {
    n: usize,
    frame: [u32; FRAMES],
    calls: u32,
    call_max: i64,
    call_sum: i64,
    /// Per window: worst distance behind, times looked at, times behind.
    lag_max: [i32; COLS],
    seen: [u32; COLS],
    lagged: [u32; COLS],
    /// The window made to hang on purpose; its own lag says nothing about the others.
    hung: HWND,
    spills: u32,
}

struct App {
    mons: screen::Mons,
    main: usize,
    view: Rect,
    gap: i32,
    n: usize,
    c: [Col; COLS],
    focus: usize,
    sp: Spring,
    clock: Option<Clock>,
    quit: bool,
    bench: bool,
    outside: u32,
    last_mon: usize,
    real: bool,
    was_hz: [u32; desk::MAX],
    arrange_us: i64,
    st: Stats,
    log: [u8; 6000],
    log_n: usize,
}

static mut APP: App = unsafe { zeroed() };

/// Report line: console and file.
macro_rules! rep {
    ($a:expr, $($t:tt)*) => {{ say!($($t)*); let _ = write!($a, $($t)*); }};
}

impl Write for App {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let n = s.len().min(self.log.len() - self.log_n);
        self.log[self.log_n..self.log_n + n].copy_from_slice(&s.as_bytes()[..n]);
        self.log_n += n;
        Ok(())
    }
}

impl App {
    fn mons(&self) -> &[Rect] {
        &self.mons.rect[..self.mons.n]
    }

    fn extents(&self) -> [f64; COLS] {
        self.c.map(|c| c.extent)
    }

    /// Puts every column where the current scroll position says. Hidden columns are parked and then left alone.
    fn place(&mut self) {
        let (e, n, scroll) = (self.extents(), self.n, self.sp.pos as i32);
        let m = self.mons.rect[self.main];
        let x0 = self.view.l + strip::centre(&e[..n], self.view.w(), self.gap) - scroll;
        for i in 0..n {
            let (x, w) = strip::column(&e[..n], i, self.view.w(), self.gap);
            let seen = Rect::at(x0 + x, self.view.t, w, self.view.h());
            let b = self.c[i].border;
            let mut to = Rect::new(seen.l - b.l, seen.t - b.t, seen.r + b.r, seen.b + b.b);
            let shown = seen.hits(&m);
            if !shown {
                let (px, py) = desk::park(self.mons(), self.main, to.w(), to.h());
                to = Rect::at(px, py, to.w(), to.h());
            }
            let c = &mut self.c[i];
            c.shown = shown;
            if c.asked == to {
                continue;
            }
            let mut f = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
            if (c.asked.w(), c.asked.h()) == (to.w(), to.h()) {
                f |= SWP_NOSIZE;
            }
            c.asked = to;
            let t = meter::micros();
            unsafe { SetWindowPos(c.h, null_mut(), to.l, to.t, to.w(), to.h(), f) };
            let t = meter::micros() - t;
            self.st.calls += 1;
            self.st.call_sum += t;
            self.st.call_max = self.st.call_max.max(t);
        }
    }

    /// Reads back where the windows really are.
    fn check(&mut self) {
        for (i, c) in self.c[..self.n].iter().enumerate() {
            if !c.shown {
                continue;
            }
            let o = wins::outer(c.h);
            let lag = (o.l - c.asked.l).abs();
            self.st.lag_max[i] = self.st.lag_max[i].max(lag);
            self.st.seen[i] += 1;
            self.st.lagged[i] += (lag > 2) as u32;
            let seen = Rect::new(o.l + c.border.l, o.t + c.border.t, o.r - c.border.r, o.b - c.border.b);
            let main = self.main;
            if self.mons.rect[..self.mons.n].iter().enumerate().any(|(k, m)| k != main && m.hits(&seen)) {
                self.st.spills += 1;
            }
        }
    }

    fn aim(&mut self) {
        let e = self.extents();
        self.sp.to = strip::reveal(&e[..self.n], self.focus, self.sp.to as i32, self.view.w(), self.gap) as f64;
    }

    fn go(&mut self, d: isize, activate: bool) {
        self.focus = (self.focus as isize + d).clamp(0, self.n as isize - 1) as usize;
        self.aim();
        if activate {
            unsafe { SetForegroundWindow(self.c[self.focus].h) };
        }
    }

    fn cycle(&mut self) {
        let c = &mut self.c[self.focus];
        c.extent = if c.extent < 0.4 { 0.5 } else if c.extent < 0.6 { 2.0 / 3.0 } else { 1.0 / 3.0 };
        self.aim();
        self.place();
    }

    /// Runs until the strip is at rest. This is the only loop that wakes up every frame.
    fn glide(&mut self) {
        let period = 1.0 / self.mons.hz[self.main] as f64;
        let mut last = meter::micros();
        let mut dt = period;
        while !self.quit {
            let more = self.sp.step(dt);
            self.place();
            if !more {
                break;
            }
            if let Some(c) = &self.clock {
                c.frame(last, self.mons.hz[self.main]);
            }
            let now = meter::micros();
            dt = ((now - last) as f64 / 1e6).clamp(0.0005, 0.1);
            if self.st.n < FRAMES {
                self.st.frame[self.st.n] = (now - last) as u32;
                self.st.n += 1;
            }
            last = now;
            self.check();
            self.pump();
        }
    }

    /// Handles everything waiting, without blocking.
    fn pump(&mut self) {
        unsafe {
            let mut m: MSG = zeroed();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                self.message(&m);
            }
        }
    }

    fn message(&mut self, m: &MSG) {
        match (m.message, m.wParam) {
            (WM_HOTKEY, 1) => self.go(-1, true),
            (WM_HOTKEY, 2) => self.go(1, true),
            (WM_HOTKEY, 3) => self.cycle(),
            (WM_HOTKEY, 4) => {
                let d = doors::doors();
                d.set(!d.on);
                say!("Porte de la souris : {}\r\n", if d.on { "oui" } else { "non (réglage de Windows seul)" });
                self.last_mon = self.cursor_mon();
                unsafe { if d.on { KillTimer(null_mut(), self.timer(0)) } else { self.timer(SetTimer(null_mut(), 0, 60, None)) as i32 } };
            }
            (WM_HOTKEY, 5) => self.bench = true,
            (WM_HOTKEY, 6) | (WM_QUIT, _) => self.quit = true,
            (WM_TIMER, _) if m.hwnd.is_null() => {
                let k = self.cursor_mon();
                self.outside += (k != self.last_mon) as u32;
                self.last_mon = k;
            }
            _ => unsafe {
                DispatchMessageW(m);
            },
        }
    }

    /// Remembers the id of the only timer; 0 reads it.
    fn timer(&self, set: usize) -> usize {
        static mut ID: usize = 0;
        unsafe {
            if set != 0 {
                ID = set;
            }
            ID
        }
    }

    fn cursor_mon(&self) -> usize {
        let mut p = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p) };
        self.mons().iter().position(|m| m.has(p.x, p.y)).unwrap_or(self.last_mon)
    }

    /// Sleeps until something happens or `ms` passed. Zero CPU meanwhile.
    fn rest(&mut self, ms: u32) {
        let end = meter::micros() + ms as i64 * 1000;
        while !self.quit {
            let left = (end - meter::micros()) / 1000;
            if left <= 0 {
                break;
            }
            unsafe { MsgWaitForMultipleObjects(0, null(), FALSE, left as u32, QS_ALLINPUT) };
            self.pump();
        }
    }

    /// Back and forth along the strip for `ms`.
    fn tour(&mut self, ms: i64) {
        let (end, mut dir) = (meter::micros() + ms * 1000, 1);
        while meter::micros() < end && !self.quit {
            if self.focus as isize + dir < 0 || self.focus as isize + dir >= self.n as isize {
                dir = -dir;
            }
            self.go(dir, false);
            self.glide();
            self.rest(60);
        }
    }

    fn frames(&mut self, title: &str) {
        let hz = self.mons.hz[self.main];
        let (n, period) = (self.st.n.max(1), 1_000_000 / hz);
        let f = &mut self.st.frame[..n];
        f.sort_unstable();
        let (mid, p99, max) = (f[n / 2], f[n * 99 / 100], f[n - 1]);
        let late = f.iter().filter(|&&v| v > period * 3 / 2).count();
        let (calls, avg, cmax) = (self.st.calls, self.st.call_sum / self.st.calls.max(1) as i64, self.st.call_max);
        let (mut lag, mut seen, mut lagged) = (0, 0, 0);
        for i in (0..self.n).filter(|&i| self.c[i].h != self.st.hung) {
            lag = lag.max(self.st.lag_max[i]);
            seen += self.st.seen[i];
            lagged += self.st.lagged[i];
        }
        let (behind, spills) = (lagged as f64 * 100.0 / seen.max(1) as f64, self.st.spills);
        rep!(self, "\r\n{title}\r\n");
        rep!(self, "  images : {n}, attendu {period} us par image à {hz} Hz\r\n");
        rep!(self, "  durée : médiane {mid} us, 99% sous {p99} us, max {max} us, en retard {late}\r\n");
        rep!(self, "  déplacements : {calls}, moyenne {avg} us, max {cmax} us\r\n");
        rep!(self, "  retard des fenêtres : {behind:.1}% du temps, {lag} px max\r\n");
        rep!(self, "  débordements sur l'autre écran : {spills}\r\n");
    }

    /// One line per window. Class names only ("Chrome_WidgetWin_1"), never titles.
    fn each_window(&mut self) {
        rep!(self, "\r\nPar fenêtre\r\n");
        for i in 0..self.n {
            let c = self.c[i];
            let mut name = [0u16; 32];
            let n = unsafe { GetClassNameW(c.h, name.as_mut_ptr(), 32) } as usize;
            let (seen, lag) = (self.st.seen[i], self.st.lag_max[i]);
            let behind = self.st.lagged[i] as f64 * 100.0 / seen.max(1) as f64;
            rep!(self, "  {} : vue {seen} images, en retard {behind:.1}%, {lag} px max, ", i + 1);
            for &u in &name[..n] {
                rep!(self, "{}", char::from_u32(u as u32).filter(|c| c.is_ascii_graphic()).unwrap_or('?'));
            }
            rep!(self, "\r\n");
        }
    }

    /// `own` is what one snapshot costs us, so that measuring does not count as running.
    fn cost(&mut self, title: &str, a: &meter::Snap, b: &meter::Snap, own: u64) {
        let (me, dwm, all) = meter::cpu(a, b, own);
        rep!(self, "  {title} : nous {me:.3}%, dwm {dwm:.2}%, tout le PC {all:.1}% (100% = un cœur)\r\n");
    }

    /// Pushes the cursor like a hand would, until it changes monitor. False when it never does.
    fn push(&mut self, (dx, dy): (i32, i32), steps: u32) -> bool {
        let from = self.cursor_mon();
        for _ in 0..steps {
            mouse(MOUSEEVENTF_MOVE, dx, dy);
            self.rest(8);
            if self.cursor_mon() != from {
                return true;
            }
        }
        false
    }

    /// Crosses every door near its two ends and in the middle. Returns how many tries worked, and how many there were.
    fn cross(&mut self) -> (u32, u32) {
        let (mut ok, mut all) = (0, 0);
        for i in 0..doors::doors().list().len() {
            let d = doors::doors().list()[i];
            let (m, (sx, sy)) = (self.mons.rect[d.on], d.side.dir());
            for part in [1, 5, 9] {
                // 200 px before the edge, at 10, 50 and 90 % of its length.
                let along = |a: i32, len: i32, s: i32| match s {
                    0 => a + len * part / 10,
                    1 => a + len - 200,
                    _ => a + 200,
                };
                unsafe { SetCursorPos(along(m.l, m.w(), sx), along(m.t, m.h(), sy)) };
                self.rest(60);
                all += 1;
                ok += self.push((sx * 25, sy * 25), 40) as u32;
            }
        }
        (ok, all)
    }

    /// Carries a test window by its title bar to the other monitor. Returns (cursor crossed, window followed).
    fn carry(&mut self) -> Option<(bool, bool)> {
        let main = self.mons.rect[self.main];
        let d = *doors::doors().list().iter().find(|d| d.on == self.main)?;
        let i = (0..self.n).find(|&i| self.c[i].test && self.c[i].shown && main.overlap_x(&self.c[i].asked) > 300)?;
        let (h, r) = (self.c[i].h, self.c[i].asked);
        let x = (r.l.max(main.l) + r.r.min(main.r)) / 2;
        let y = r.t + self.c[i].border.t + 14 * self.mons.dpi[self.main] as i32 / 96;
        unsafe {
            SetForegroundWindow(h);
            SetCursorPos(x, y);
        }
        self.rest(200);
        // Never click on anything but our own window.
        if unsafe { WindowFromPoint(POINT { x, y }) } != h {
            return None;
        }
        let (sx, sy) = d.side.dir();
        mouse(MOUSEEVENTF_LEFTDOWN, 0, 0);
        self.rest(150);
        let crossed = self.push((sx * 60, sy * 60), 150);
        for _ in 0..12 {
            // Away from the edges, where letting go would snap the window.
            mouse(MOUSEEVENTF_MOVE, sx * 30, 30);
            self.rest(8);
        }
        mouse(MOUSEEVENTF_LEFTUP, 0, 0);
        self.rest(300);
        let followed = desk::owner(self.mons(), &wins::outer(h)) == d.to;
        // Twice: the first move may change the window's scale, and with it its size.
        for _ in 0..2 {
            self.c[i].asked = Rect::default();
            self.place();
            self.rest(300);
        }
        Some((crossed, followed))
    }

    fn mouse_test(&mut self) {
        let mut at = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut at) };
        let was = doors::doors().on;
        doors::doors().set(true);
        self.rest(100);
        let (ok, all) = self.cross();
        let carried = self.carry();
        doors::doors().set(false);
        self.rest(100);
        let (alone, _) = self.cross();
        doors::doors().set(was);
        unsafe { SetCursorPos(at.x, at.y) };
        rep!(self, "\r\nSouris, testée par le programme\r\n  avec la porte : {ok} passages sur {all}\r\n");
        rep!(self, "  sans la porte, Windows seul : {alone} sur {all}\r\n");
        let yes = |b| if b { "oui" } else { "NON" };
        match carried {
            Some((c, f)) => rep!(self, "  en tenant une fenêtre : la souris passe {}, la fenêtre suit {}\r\n", yes(c), yes(f)),
            None => rep!(self, "  en tenant une fenêtre : pas testé\r\n"),
        }
    }

    /// Returns the number of spills.
    fn measure(&mut self) -> u32 {
        self.log_n = 0;
        say!("\r\nMesure en cours, 40 secondes au plus. Ne touche à rien, la souris va bouger toute seule...\r\n");
        let d = doors::doors();
        let (cr, dr, out) = (d.crossed, d.dragged, self.outside);
        self.glide();
        self.header();
        self.st = unsafe { zeroed() };
        let a0 = meter::snap();
        let a = meter::snap();
        let own = a.me - a0.me;
        self.rest(5000);
        let b = meter::snap();
        self.tour(9000);
        let c = meter::snap();
        self.frames("Défilement");
        self.each_window();
        let mut spills = self.st.spills;
        rep!(self, "\r\nProcesseur\r\n");
        self.cost("au repos", &a, &b, own);
        self.cost("en défilement", &b, &c, own);
        rep!(self, "\r\nMémoire privée\r\n  nous {} Ko, dwm {} Ko avant, {} Ko après\r\n", c.me_kb, b.dwm_kb, c.dwm_kb);

        self.st = unsafe { zeroed() };
        if let Some(c) = self.c[..self.n].iter().find(|c| c.test) {
            self.st.hung = c.h;
            unsafe { PostMessageW(c.h, testwin::FREEZE, 3500, 0) };
            self.tour(3000);
            self.frames("Avec une fenêtre bloquée pendant 3,5 s (chiffres des autres fenêtres)");
            spills += self.st.spills;
            self.rest(1000);
        }

        let dpi = self.c[..self.n].iter().filter(|c| unsafe { GetDpiForWindow(c.h) } != c.dpi).count();
        let parked = self.c[..self.n].iter().filter(|c| !c.shown).count();
        rep!(self, "\r\nFenêtres rangées : {parked}, avec une échelle modifiée : {dpi}\r\n");
        self.mouse_test();
        rep!(self, "  à la main, avant la mesure : {cr} passages par la porte, {dr} en glissant, {out} sans la porte\r\n");
        self.save();
        spills
    }

    fn header(&mut self) {
        let mut v = 0u32;
        let mut len = 4;
        let ease = unsafe {
            let k = RegGetValueW(HKEY_CURRENT_USER, w!("Control Panel\\Cursors"), w!("CursorDeadzoneJumpingSetting"), RRF_RT_REG_DWORD,
                null_mut(), (&raw mut v).cast(), &mut len);
            if k == 0 { v as i32 } else { -1 }
        };
        let build = os_build();
        let (n, clock) = (self.n, if self.clock.as_ref().is_some_and(|c| c.is_compositor()) { "CompositorClock" } else { "DwmFlush" });
        rep!(self, "\r\nUmbreon, test du bord\r\nWindows build {build}, horloge {clock}, {n} fenêtres, curseur facilité {ease}\r\n");
        for i in 0..self.mons.n {
            let (r, dpi, hz) = (self.mons.rect[i], self.mons.dpi[i], self.mons.hz[i]);
            let p = if i == self.main { " principal" } else { "" };
            let was = self.was_hz[i];
            rep!(self, "Écran {}{p} : {}x{} en {},{} à {hz} Hz (avant : {was}), échelle {}%\r\n", i + 1, r.w(), r.h(), r.l, r.t, dpi * 100 / 96);
        }
        let clear = desk::is_clear(self.mons());
        rep!(self, "Coin contre coin : {}, changé en {} ms\r\n", if clear { "oui" } else { "NON" }, self.arrange_us / 1000);
    }

    /// Next to the program, so the file comes back on the same USB stick.
    fn save(&self) {
        let mut p = [0u16; 640];
        let n = rt::exe(&mut p[..600]);
        let dir = p[..n].iter().rposition(|&c| c == b'\\' as u16).map_or(0, |i| i + 1);
        let name = if self.real { "oberon-edge-rapport-2.txt" } else { "oberon-edge-rapport-1.txt" };
        for (i, b) in name.bytes().chain([0]).enumerate() {
            p[dir + i] = b as u16;
        }
        let ok = unsafe {
            let f = CreateFileW(p.as_ptr(), FILE_GENERIC_WRITE, 0, null(), CREATE_ALWAYS, 0, null_mut());
            let mut w = 0;
            f != INVALID_HANDLE_VALUE && WriteFile(f, self.log.as_ptr(), self.log_n as u32, &mut w, null_mut()) != 0 && CloseHandle(f) != 0
        };
        if ok {
            say!("\r\nRapport enregistré : {name}, à côté du programme.\r\n");
        } else {
            say!("\r\nRapport NON enregistré : copie le texte ci-dessus.\r\n");
        }
    }
}

/// One mouse event, through the same path as a real mouse.
fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32) {
    unsafe {
        let mut i: INPUT = zeroed();
        i.r#type = INPUT_MOUSE;
        i.Anonymous.mi = MOUSEINPUT { dx, dy, dwFlags: flags, ..zeroed() };
        SendInput(1, &i, size_of::<INPUT>() as i32);
    }
}

fn os_build() -> u32 {
    #[link(name = "ntdll.dll", kind = "raw-dylib", modifiers = "+verbatim")]
    unsafe extern "system" {
        fn RtlGetVersion(v: *mut OSVERSIONINFOW) -> i32;
    }
    unsafe {
        let mut v = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..zeroed() };
        RtlGetVersion(&mut v);
        v.dwBuildNumber
    }
}

/// Windows found for the strip. `skip` is the console the test was started from.
struct Find {
    n: usize,
    h: [HWND; COLS],
    main: Rect,
    skip: HWND,
    tests: bool,
}

unsafe extern "system" fn find(h: HWND, p: LPARAM) -> i32 {
    unsafe {
        let f = &mut *(p as *mut Find);
        let mut name = [0u16; 32];
        let n = GetClassNameW(h, name.as_mut_ptr(), 32) as usize;
        let test = n == 16 && "UmbreonTestWindow".bytes().zip(name).all(|(b, c)| b as u16 == c);
        let ok = if f.tests { test } else { !test && h != f.skip && wins::ordinary(h) && wins::outer(h).hits(&f.main) };
        if ok && f.n < COLS {
            f.h[f.n] = h;
            f.n += 1;
        }
        1
    }
}

/// Test windows die with this process, however it ends.
fn job() -> HANDLE {
    unsafe {
        let j = CreateJobObjectW(null(), null());
        let mut i: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
        i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let n = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
        SetInformationJobObject(j, JobObjectExtendedLimitInformation, (&raw const i).cast(), n);
        j
    }
}

pub fn main(real: bool, auto: bool) -> u32 {
    let a = unsafe { &mut *(&raw mut APP) };
    let skip = unsafe { GetForegroundWindow() };
    let before = screen::read();
    if before.n == 0 {
        say!("Aucun écran trouvé.\r\n");
        return 2;
    }
    let old = &before.rect[..before.n];
    (a.real, a.was_hz) = (real, before.hz);
    if !desk::is_clear(old) {
        let to = desk::staircase(old, before.primary);
        let t = meter::micros();
        let e = screen::arrange(old, &to[..before.n]);
        a.arrange_us = meter::micros() - t;
        if e != 0 {
            say!("Windows a refusé la disposition coin contre coin (code {e}). Le test continue sans.\r\n");
        }
        unsafe { Sleep(700) };
    }
    a.mons = screen::read();
    a.main = a.mons.primary;
    if a.mons.n != before.n {
        say!("Le nombre d'écrans a changé pendant le test.\r\n");
        return 3;
    }
    a.gap = 8 * a.mons.dpi[a.main] as i32 / 96;
    a.view = a.mons.work[a.main].inset(a.gap);
    a.sp = Spring::new(0.0);
    a.clock = Some(Clock::new());
    doors::open(old, &a.mons.rect[..a.mons.n]);

    let j = job();
    for i in 0..TEST_WINDOWS {
        let args = ["--window 1", "--window 2", "--window 3", "--window 4"][i];
        let p = rt::spawn(args, DETACHED_PROCESS);
        unsafe {
            AssignProcessToJobObject(j, p);
            CloseHandle(p);
        }
    }
    let mut f = Find { n: 0, h: [null_mut(); COLS], main: a.mons.rect[a.main], skip, tests: true };
    for _ in 0..60 {
        f.n = 0;
        unsafe {
            EnumWindows(Some(find), &raw mut f as LPARAM);
            if f.n == TEST_WINDOWS {
                break;
            }
            Sleep(100);
        }
    }
    let tests = f.n;
    if real {
        f.tests = false;
        unsafe { EnumWindows(Some(find), &raw mut f as LPARAM) };
    }
    if f.n == 0 {
        say!("Les fenêtres de test ne se sont pas ouvertes.\r\n");
        return 4;
    }
    unsafe { Sleep(300) };
    a.n = f.n;
    for i in 0..f.n {
        let h = f.h[i];
        unsafe {
            if IsZoomed(h) != 0 {
                ShowWindowAsync(h, SW_RESTORE);
                Sleep(300);
            }
            SetWindowPos(h, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
        let extent = [0.5, 2.0 / 3.0, 0.5, 1.0 / 3.0][i % 4];
        a.c[i] = Col { h, extent, border: Rect::default(), dpi: a.mons.dpi[a.main], asked: Rect::default(), shown: true, test: i < tests };
    }
    // Once on the right monitor, borders and scale are known; then place for good.
    a.place();
    a.rest(500);
    for c in &mut a.c[..f.n] {
        (c.border, c.dpi, c.asked) = (wins::border(c.h), unsafe { GetDpiForWindow(c.h) }, Rect::default());
    }
    a.place();
    a.rest(300);
    for (i, k) in [(1, VK_LEFT), (2, VK_RIGHT), (3, b'R' as u16), (4, b'P' as u16), (5, b'B' as u16), (6, b'Q' as u16)] {
        if unsafe { RegisterHotKey(null_mut(), i, MOD_CONTROL | MOD_ALT, k as u32) } == 0 {
            say!("Raccourci {i} déjà pris par un autre programme.\r\n");
        }
    }
    say!("\r\nC'est prêt. Les touches sont écrites dans les fenêtres de test. Ctrl+Alt+Q pour finir.\r\n");
    a.header();
    if auto {
        return if a.measure() == 0 { 0 } else { 5 };
    }
    unsafe { SetForegroundWindow(a.c[0].h) };
    let mut m: MSG = unsafe { zeroed() };
    while !a.quit {
        if core::mem::take(&mut a.bench) {
            a.measure();
        } else if a.sp.pos != a.sp.to {
            a.glide();
        } else if unsafe { GetMessageW(&mut m, null_mut(), 0, 0) } > 0 {
            a.message(&m);
        }
    }
    0
}
