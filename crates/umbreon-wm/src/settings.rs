//! The user's files, read from the folder of the program.
use crate::sys;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::{null, null_mut};
use umbreon_config::Config;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

const DEFAULT: &str = include_str!("../../umbreon-config/tests/umbriel.toml");
const DEFAULT_EXTRA: &str = include_str!("../../umbreon-config/src/windows.toml");

/// What a new user starts from.
pub const OWN: [(&str, &str); 2] = [("config.toml", DEFAULT), ("windows.toml", DEFAULT_EXTRA)];

/// Those that come with the program, for when the user's cannot be read.
pub fn own() -> Config {
    Config::parse(&[("config.toml", DEFAULT)], DEFAULT_EXTRA).unwrap_or_default()
}

/// `config.toml`, what it includes and `windows.toml`. `loud`: says in the log what is missing.
pub fn read(loud: bool) -> Result<Config, String> {
    // Included files come first: the file that includes them wins over them.
    fn gather(name: &str, text: String, depth: u8, files: &mut Vec<(String, String)>, loud: bool) {
        for i in umbreon_config::includes(&text) {
            match sys::config(&i) {
                Some(t) if depth < 8 && files.iter().all(|f| f.0 != i) => gather(&i, t, depth + 1, files, loud),
                None if loud => note!("réglages : {i}, inclus par {name}, est introuvable\r\n"),
                _ => {}
            }
        }
        files.push((name.into(), text));
    }
    let mut files = Vec::new();
    gather("config.toml", sys::config("config.toml").unwrap_or_else(|| DEFAULT.into()), 0, &mut files, loud);
    let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
    Config::parse(&files, sys::config("windows.toml").as_deref().unwrap_or(DEFAULT_EXTRA))
}

/// Posts `message` to `h` when a settings file changes. A thread per folder, asleep until then: the program's log lives in one
/// of them, and what is written there is nobody's business.
pub fn watch(h: HWND, message: u32) {
    let folder = |p: Vec<u16>| p[..p.iter().rposition(|c| *c == b'\\' as u16).unwrap_or(0)].iter().copied().chain([0]).collect::<Vec<u16>>();
    let mut all = alloc::vec![folder(sys::beside("x"))];
    for there in [sys::config_path("config.toml"), sys::own_path("noctalia.toml")].map(folder) {
        if !all.contains(&there) {
            all.push(there);
        }
    }
    for dir in all {
        let job = alloc::boxed::Box::into_raw(alloc::boxed::Box::new((dir, h as usize, message)));
        unsafe { CloseHandle(CreateThread(null(), 64 << 10, Some(wait), job.cast(), STACK_SIZE_PARAM_IS_A_RESERVATION, null_mut())) };
    }
}

unsafe extern "system" fn wait(job: *mut c_void) -> u32 {
    unsafe {
        let (dir, h, message) = *alloc::boxed::Box::from_raw(job as *mut (Vec<u16>, usize, u32));
        let f = CreateFileW(dir.as_ptr(), FILE_LIST_DIRECTORY, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, null_mut());
        if f == INVALID_HANDLE_VALUE {
            return 1;
        }
        let mut b = [0u32; 512];
        loop {
            let mut n = 0;
            if ReadDirectoryChangesW(f, b.as_mut_ptr().cast(), 2048, 0, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE, &mut n, null_mut(), None) == 0 {
                return 1;
            }
            // Nothing told: too much at once.
            let (mut ours, mut at) = (n == 0, 0);
            while n > 0 {
                let i = b.as_ptr().cast::<u8>().add(at).cast::<FILE_NOTIFY_INFORMATION>();
                let name = core::slice::from_raw_parts((&raw const (*i).FileName).cast::<u16>(), (*i).FileNameLength as usize / 2);
                ours |= String::from_utf16_lossy(name).to_ascii_lowercase().ends_with(".toml");
                match (*i).NextEntryOffset {
                    0 => break,
                    next => at += next as usize,
                }
            }
            if ours {
                PostMessageW(h as HWND, message, 0, 0);
            }
        }
    }
}
