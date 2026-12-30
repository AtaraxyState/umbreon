//! Edge test. Three roles in one program:
//! - guard (no argument): remembers windows and monitors, starts the worker, always puts everything back;
//! - worker (`--worker`): arranges the monitors, scrolls real windows, measures;
//! - test window (`--window`): a plain window in its own process, like a real app.
#![cfg_attr(windows, no_std, no_main)]

#[cfg(windows)]
#[macro_use]
extern crate umbreon_win;
#[cfg(windows)]
mod meter;
#[cfg(windows)]
mod testwin;
#[cfg(windows)]
mod worker;

#[cfg(windows)]
mod guard {
    use umbreon_win::{rt, screen, wins};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::System::Console::*;
    use windows_sys::Win32::System::Threading::*;

    static mut BEFORE: screen::Config = screen::Config::EMPTY;
    static mut WINDOWS: wins::Saved = wins::Saved::EMPTY;

    /// Safe to run twice.
    fn put_back() {
        unsafe {
            screen::restore(&*(&raw const BEFORE));
            Sleep(400);
            (*(&raw const WINDOWS)).restore();
        }
    }

    /// Closing the console kills the worker; the guard gets a few seconds to restore first.
    unsafe extern "system" fn on_console(event: u32) -> i32 {
        if event != CTRL_C_EVENT && event != CTRL_BREAK_EVENT {
            unsafe { Sleep(200) };
            put_back();
        }
        1
    }

    pub fn main() -> u32 {
        let auto = rt::arg("--auto").is_some();
        say!("UMBREON, test of the edges between monitors\r\n\r\n");
        say!("The test places your two monitors corner to corner and scrolls windows.\r\n");
        say!("Nothing is installed or saved. Everything is put back at the end.\r\n\r\n");
        say!("  1  test windows only\r\n");
        say!("  2  the windows already open on the main monitor too (closer to real use)\r\n");
        say!("  3  like 2, but it measures by itself and closes (1 minute, touch nothing)\r\n\r\n");
        say!("Type 1, 2 or 3, then Enter:");
        let choice = if auto { 0 } else { rt::read_line() };
        unsafe {
            *(&raw mut BEFORE) = screen::Config::read();
            (*(&raw mut WINDOWS)).fill();
            SetConsoleCtrlHandler(Some(on_console), TRUE);
        }
        let args = match choice {
            0 => "--worker 1 --auto",
            b'2' => "--worker 2",
            b'3' => "--worker 2 --auto",
            _ => "--worker 1",
        };
        let p = rt::spawn(args, 0);
        let mut code = 0;
        if p.is_null() {
            say!("\r\nThe test could not start.\r\n");
        } else {
            unsafe {
                WaitForSingleObject(p, INFINITE);
                GetExitCodeProcess(p, &mut code);
                CloseHandle(p);
            }
        }
        put_back();
        say!("\r\nMonitors and windows put back.\r\n");
        if code != 0 {
            say!("The test stopped with code {code:#x}.\r\n");
        }
        if !auto {
            say!("Enter to close.");
            rt::read_line();
        }
        code
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
extern "C" fn start() -> ! {
    use windows_sys::Win32::System::{Console::SetConsoleOutputCP, Threading::ExitProcess};
    use umbreon_win::rt;
    use windows_sys::Win32::UI::HiDpi::*;
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        SetConsoleOutputCP(65001);
    }
    let code = if let Some(n) = rt::arg("--window") {
        testwin::main(n)
    } else if let Some(mode) = rt::arg("--worker") {
        worker::main(mode == 2, rt::arg("--auto").is_some())
    } else {
        guard::main()
    };
    unsafe { ExitProcess(code) }
}

#[cfg(not(windows))]
fn main() {
    println!("Windows only. Build with: cargo build --release -p edge-test --target x86_64-pc-windows-msvc");
}
