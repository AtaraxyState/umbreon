//! Umbreon's window manager. Two processes, same program:
//! - guard (no argument): remembers windows and monitors, starts the worker, restarts it after a crash, and always puts
//!   everything back at the end;
//! - worker (`--worker`): the window manager itself.
//!
//! `umbreon --do "window-focus-left"` sends an action to the one already running.
#![cfg_attr(windows, no_std, no_main)]
// Everything runs on one thread, except the keyboard hook, which only shares what `keys` says it does.
#![allow(static_mut_refs)]

#[cfg(windows)]
extern crate alloc;
#[cfg(windows)]
#[macro_use]
extern crate umbreon_win;
#[cfg(windows)]
mod agent;
#[cfg(windows)]
mod annotate;
#[cfg(windows)]
mod apps;
#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod bar;
#[cfg(windows)]
mod blue;
#[cfg(windows)]
mod center;
#[cfg(windows)]
mod clip;
#[cfg(windows)]
mod crypt;
#[cfg(windows)]
mod dns;
#[cfg(windows)]
mod explore;
#[cfg(windows)]
mod fileops;
#[cfg(windows)]
mod files;
#[cfg(windows)]
mod grab;
#[cfg(windows)]
mod inbox;
#[cfg(windows)]
mod install;
#[cfg(windows)]
mod keep;
#[cfg(windows)]
mod keys;
#[cfg(windows)]
mod known;
#[cfg(windows)]
mod later;
#[cfg(windows)]
mod lights;
#[cfg(windows)]
mod listen;
#[cfg(windows)]
mod machine;
#[cfg(windows)]
mod media;
#[cfg(windows)]
mod mixer;
#[cfg(windows)]
mod old;
#[cfg(windows)]
mod options;
#[cfg(windows)]
mod osd;
#[cfg(windows)]
mod over;
#[cfg(windows)]
mod monitor;
mod mouse;
#[cfg(windows)]
mod names;
#[cfg(windows)]
mod net;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod pic;
#[cfg(windows)]
mod pick;
#[cfg(windows)]
mod quick;
#[cfg(windows)]
mod shot;
#[cfg(windows)]
mod sound;
#[cfg(windows)]
mod sys;
#[cfg(windows)]
mod taskbar;
#[cfg(windows)]
mod toasts;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod vpn;
#[cfg(windows)]
mod wall;
#[cfg(windows)]
mod weather;
mod web;
#[cfg(windows)]
mod wifi;
#[cfg(windows)]
mod worker;
#[cfg(windows)]
mod zoom;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod boards;

#[cfg(windows)]
mod guard {
    use crate::{bar, install, old, quick, sys, taskbar};
    use umbreon_config::Config;
    use umbreon_win::{clock, rt, screen, wins};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Storage::FileSystem::DeleteFileW;
    use windows_sys::Win32::System::Threading::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    use windows_sys::w;

    /// Held by the guard as long as it lives.
    pub const ALIVE: *const u16 = w!("Local\\UmbreonWm");

    static mut BEFORE: screen::Config = screen::Config::EMPTY;
    static mut WINDOWS: wins::Saved = wins::Saved::EMPTY;
    /// Windows' own arranging of dragged windows, which gets in the way of ours.
    static mut ARRANGES: bool = false;
    /// We are the ones who made Windows' taskbar hide by itself.
    static mut HID: bool = false;

    /// A process we keep running. Three deaths in a row, each within 20 seconds: give up rather than loop.
    struct Kept {
        arg: &'static str,
        p: HANDLE,
        since: i64,
        quick: u8,
    }

    impl Kept {
        fn start(arg: &'static str) -> Kept {
            Kept { arg, p: rt::spawn(arg, 0), since: clock::micros(), quick: 0 }
        }
        /// After it ended with `code`. False when it is no use trying again.
        fn again(&mut self, code: u32) -> bool {
            note!("garde : {} s'est arrêté, code {code:#x}\r\n", self.arg);
            unsafe { CloseHandle(self.p) };
            self.quick = if clock::micros() - self.since < 20_000_000 { self.quick + 1 } else { 1 };
            (self.p, self.since) = (core::ptr::null_mut(), clock::micros());
            self.quick < 3
        }
        fn code(&self) -> u32 {
            let mut c = 0;
            unsafe { GetExitCodeProcess(self.p, &mut c) };
            c
        }
    }

    pub fn main() -> u32 {
        old::succeed();
        let admin = sys::is_admin();
        let (wish, with_bar) = sys::config("windows.toml").and_then(|s| Config::parse(&[], &s).ok()).map_or((true, true), |c| (c.admin, c.bar));
        unsafe {
            let one = || CreateMutexW(core::ptr::null(), TRUE, ALIVE);
            let m = one();
            // Refused: the one running has administrator rights and we do not.
            if m.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
                let text = sys::either("Umbreon tourne déjà. Win+Échap pour le quitter.", "Umbreon is running already. Win+Esc to leave it.");
                MessageBoxW(core::ptr::null_mut(), sys::wide(text).as_ptr(), w!("Umbreon"), MB_OK);
                return 1;
            }
            if wish && !admin {
                CloseHandle(m);
                if install::installed() == Some(install::Way::Admin) && install::start() || sys::restart_as_admin() {
                    return 0;
                }
                one();
            }
        }
        sys::keep_logs();
        rt::log_to(sys::log().as_ptr(), false);
        if !admin {
            note!("sans droits d'administrateur : une fenêtre administrateur devant bloquera la souris et les raccourcis\r\n");
        }
        sys::wait_for_shell();
        unsafe {
            // Left by one that was ended before it could tidy up, all its processes at once: the way things are now is its doing.
            if !remember() {
                BEFORE = screen::Config::read();
                ARRANGES = wins::arranges();
            }
            HID |= with_bar && !taskbar::by_itself(None);
            // Written before anything is changed.
            sys::write_bytes(&sys::local(KEPT), &[&[ARRANGES as u8 | (HID as u8) << 1], BEFORE.bytes()].concat());
            if HID {
                taskbar::by_itself(Some(with_bar));
            }
            WINDOWS.fill();
            wins::arrange(false);
        }
        let [ending, ended] = sys::ending();
        let mut worker = Kept::start("--worker");
        let mut bar = with_bar.then(|| Kept::start("--bar"));
        let code = loop {
            if worker.p.is_null() {
                break 1;
            }
            let b = bar.as_ref().map_or(core::ptr::null_mut(), |b| b.p);
            let all = [ending, worker.p, b];
            match unsafe { WaitForMultipleObjects(2 + !b.is_null() as u32, all.as_ptr(), 0, INFINITE) } {
                // Windows is closing: programs save where their windows are, so they must be back before that.
                WAIT_OBJECT_0 => {
                    put_back(true);
                    note!("garde : Windows se ferme, écrans et fenêtres remis en place\r\n");
                    unsafe { SetEvent(ended) };
                    return 0;
                }
                1 => {
                    let code = worker.code();
                    if code == 0 {
                        break 0;
                    }
                    let more = worker.again(code);
                    put_back(false);
                    if !more {
                        break code;
                    }
                    worker.p = rt::spawn("--worker --again", 0);
                }
                2 => {
                    let b = bar.as_mut().unwrap();
                    let code = b.code();
                    if b.again(code) {
                        b.p = rt::spawn(b.arg, 0);
                    } else {
                        // Better Windows' taskbar than none.
                        note!("garde : la barre ne tient pas, celle de Windows revient\r\n");
                        unsafe {
                            if HID {
                                taskbar::by_itself(Some(false));
                            }
                        }
                        taskbar::show();
                    }
                }
                _ => break 1,
            }
        };
        if let Some(b) = bar.filter(|b| !b.p.is_null()) {
            unsafe {
                PostMessageW(FindWindowW(bar::CLASS, core::ptr::null()), WM_CLOSE, 0, 0);
                if WaitForSingleObject(b.p, 1500) != WAIT_OBJECT_0 {
                    TerminateProcess(b.p, 1);
                }
            }
        }
        put_back(true);
        note!("garde : écrans et fenêtres remis en place\r\n");
        if code != 0 {
            let text = sys::either("Umbreon s'est arrêté après plusieurs erreurs. Le détail est dans umbreon.log.", "Umbreon stopped after several errors. umbreon.log says more.");
            unsafe { MessageBoxW(core::ptr::null_mut(), sys::wide(text).as_ptr(), w!("Umbreon"), MB_OK) };
        }
        code
    }

    /// How things were before, for as long as they are not.
    const KEPT: &str = "avant.bin";

    /// Reads it. False when there is none, or it is about another session.
    fn remember() -> bool {
        let Some(b) = sys::read_bytes(&sys::local(KEPT)) else { return false };
        // The taskbar's is Explorer's own setting: it outlives the session, unlike the rest.
        unsafe { HID = b.first().is_some_and(|b| b & 2 != 0) };
        let Some((on, c)) = b.split_first().and_then(|(on, b)| Some((*on & 1 != 0, screen::Config::kept(b)?))) else { return false };
        unsafe { (BEFORE, ARRANGES) = (c, on) };
        true
    }

    /// Called by the worker when the guard was ended and nobody else is left to do this.
    pub fn relieve() {
        note!("le garde a été arrêté : tout est remis en place sans lui\r\n");
        unsafe {
            PostMessageW(FindWindowW(bar::CLASS, core::ptr::null()), WM_CLOSE, 0, 0);
            Sleep(300);
        }
        if remember() {
            put_back(true);
        }
    }

    /// `all`: the taskbar too. Not between two workers, where it would only flash.
    fn put_back(all: bool) {
        unsafe {
            screen::restore(&BEFORE);
            Sleep(400);
            if all {
                quick::unhush();
                if HID {
                    taskbar::by_itself(Some(false));
                }
                taskbar::show();
                wins::arrange(ARRANGES);
            }
            WINDOWS.restore();
            let m = screen::read();
            wins::rescue(m.work[m.primary]);
            if all {
                DeleteFileW(sys::local(KEPT).as_ptr());
            }
        }
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
extern "C" fn start() -> ! {
    use umbreon_win::rt;
    use windows_sys::Win32::System::Threading::ExitProcess;
    use windows_sys::Win32::UI::HiDpi::*;
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let (what, rest) = sys::told();
    // The guard starts a new log, the others go on with it.
    let logged = || rt::log_to(sys::log().as_ptr(), true);
    let code = match what.as_str() {
        "--open" => {
            logged();
            sys::open(&rest)
        }
        "--agent" => {
            logged();
            agent::main(&rest)
        }
        "--do" => sys::send(rest.trim_matches('"')),
        "--files" => {
            logged();
            files::main(!rest.is_empty())
        }
        "--apps" => apps::main(rest.parse().unwrap_or(60)),
        "--folder" => options::folder(&rest),
        "--explorer" => {
            logged();
            explore::main(&rest)
        }
        "--answer" => {
            logged();
            inbox::deliver(rest.trim_matches('"'))
        }
        "--install" => install::install(&rest),
        "--remove" => install::remove(&rest),
        "--bar" => {
            logged();
            bar::main()
        }
        "--worker" => {
            logged();
            worker::main()
        }
        // umbreon-setup.exe is this program under another name.
        "" if install::setup() => install::install(""),
        _ => guard::main(),
    };
    unsafe { ExitProcess(code) }
}

#[cfg(not(windows))]
fn main() {
    println!("Windows only. Build with: cargo build --release -p umbreon --target x86_64-pc-windows-msvc");
}
