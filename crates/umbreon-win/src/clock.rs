//! Time, and waiting for the next picture without polling.
use core::mem::transmute;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Performance::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::{s, w};

pub fn micros() -> i64 {
    static mut FREQ: i64 = 0;
    unsafe {
        if FREQ == 0 {
            QueryPerformanceFrequency(&raw mut FREQ);
        }
        let mut t = 0;
        QueryPerformanceCounter(&mut t);
        (t as i128 * 1_000_000 / FREQ as i128) as i64
    }
}

type Wait = unsafe extern "system" fn(u32, *const HANDLE, u32) -> u32;

pub struct Clock {
    timer: HANDLE,
    wait: Option<Wait>,
}

impl Clock {
    pub fn new() -> Clock {
        unsafe {
            let timer = CreateWaitableTimerExW(null(), null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
            // Windows 11 only. DwmFlush follows one monitor, this one follows the fastest.
            let lib = LoadLibraryExW(w!("dcomp.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            let wait = if lib.is_null() { None } else { transmute::<FARPROC, Option<Wait>>(GetProcAddress(lib, s!("DCompositionWaitForCompositorClock"))) };
            Clock { timer, wait }
        }
    }

    pub fn is_compositor(&self) -> bool {
        self.wait.is_some()
    }

    /// Waits for the next frame. `last` is when the previous one started, `hz` the fastest monitor's rate.
    ///
    /// The display clock can return at once (screen off, composition paused). Without the timer below, the loop would then
    /// spin and burn a whole core.
    pub fn frame(&self, last: i64, hz: u32) {
        unsafe {
            match self.wait {
                Some(f) => {
                    f(0, null(), 100);
                }
                None => {
                    DwmFlush();
                }
            }
            let period = 1_000_000 / hz.max(1) as i64;
            let left = last + period - micros();
            if left > period / 2 {
                let due = -left * 10;
                SetWaitableTimer(self.timer, &due, 0, None, null(), FALSE);
                WaitForSingleObject(self.timer, 100);
            }
        }
    }
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}
