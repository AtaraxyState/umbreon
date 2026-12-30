//! What this program left under its first name, Oberon, which it had until 27 December 2026.
use crate::sys::{self, narrow, wide};
use alloc::format;
use alloc::string::String;
use core::ptr::null;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Environment::GetEnvironmentVariableW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows_sys::core::PCWSTR;
use windows_sys::w;

fn variable(name: PCWSTR) -> Option<String> {
    let mut b = [0u16; 400];
    let n = unsafe { GetEnvironmentVariableW(name, b.as_mut_ptr(), 400) } as usize;
    (1..400).contains(&n).then(|| narrow(&b[..n]))
}

/// Has the old one leave if it runs, as two would fight over the windows, then takes over its settings. Before anything makes
/// the new folders: settings already there under the new name win.
pub fn succeed() {
    let desk = w!("OberonDesk");
    unsafe {
        if !FindWindowW(desk, null()).is_null() {
            sys::ask(desk, "session-quit skip-confirmation");
        }
        // Its guard goes last, once everything is back in place.
        for _ in 0..100 {
            let m = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, w!("Local\\OberonWm"));
            if m.is_null() && GetLastError() == ERROR_FILE_NOT_FOUND {
                break;
            }
            if !m.is_null() {
                CloseHandle(m);
            }
            Sleep(100);
        }
        for name in [w!("APPDATA"), w!("LOCALAPPDATA")] {
            if let Some(p) = variable(name) {
                MoveFileW(wide(&format!("{p}\\Oberon")).as_ptr(), wide(&format!("{p}\\Umbreon")).as_ptr());
            }
        }
    }
}
