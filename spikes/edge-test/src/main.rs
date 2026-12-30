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
        say!("UMBREON, test du bord des écrans\r\n\r\n");
        say!("Le test range tes deux écrans coin contre coin et fait défiler des fenêtres.\r\n");
        say!("Rien n'est installé ni enregistré. Tout est remis en place à la fin.\r\n\r\n");
        say!("  1  fenêtres de test seulement\r\n");
        say!("  2  aussi tes fenêtres déjà ouvertes sur l'écran principal (plus réaliste)\r\n");
        say!("  3  comme 2, mais tout se mesure tout seul puis se ferme (1 minute, ne touche à rien)\r\n\r\n");
        say!("Tape 1, 2 ou 3 puis Entrée : ");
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
            say!("\r\nImpossible de démarrer le test.\r\n");
        } else {
            unsafe {
                WaitForSingleObject(p, INFINITE);
                GetExitCodeProcess(p, &mut code);
                CloseHandle(p);
            }
        }
        put_back();
        say!("\r\nÉcrans et fenêtres remis en place.\r\n");
        if code != 0 {
            say!("Le test s'est arrêté avec le code {code:#x}.\r\n");
        }
        if !auto {
            say!("Entrée pour fermer.");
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
