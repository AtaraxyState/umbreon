//! The colour of the borders of the window in use and of the one before it. Windows draws them, so they cost nothing.
//!
//! Windows Terminal, for one, sets its own colour as it takes or loses the keyboard, up to 15 ms after us. Nothing says when, and
//! one picture of the wrong colour shows as a blink. So for a moment after each change ours is set again and again, by a thread that
//! ends right after: one call takes less than a millionth of a second, and the same colour again changes nothing on the screen.
use core::ffi::c_void;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, AtomicU32, Ordering::SeqCst};
use umbreon_win::clock::micros;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DwmSetWindowAttribute};
use windows_sys::Win32::System::Threading::*;

/// How long without a pause, for a window known to set its own; then once a millisecond.
const HELD: i64 = 40_000;
const NEAR: i64 = 100_000;
/// And now and then until this.
const LONG: i64 = 250_000;

/// The window in use, then the one before it, and their colours.
static WHO: [AtomicIsize; 2] = [AtomicIsize::new(0), AtomicIsize::new(0)];
static WITH: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)];
static SINCE: AtomicI64 = AtomicI64::new(0);
static STUBBORN: AtomicBool = AtomicBool::new(false);
static RUNS: AtomicBool = AtomicBool::new(false);

/// `lit` and `dimmed` with their colours, as 0xRRGGBB. `stubborn`: one of them sets its own colour.
pub fn set(lit: (isize, u32), dimmed: (isize, u32), stubborn: bool) {
    for (n, (id, rgb)) in [lit, dimmed].into_iter().enumerate() {
        WITH[n].store((rgb & 0xFF) << 16 | rgb & 0xFF00 | rgb >> 16 & 0xFF, SeqCst);
        WHO[n].store(id, SeqCst);
    }
    STUBBORN.store(stubborn, SeqCst);
    SINCE.store(micros(), SeqCst);
    paint();
    if !RUNS.swap(true, SeqCst) {
        unsafe {
            let t = CreateThread(null(), 64 << 10, Some(hold), null(), STACK_SIZE_PARAM_IS_A_RESERVATION, null_mut());
            if t.is_null() {
                RUNS.store(false, SeqCst);
            }
            CloseHandle(t);
        }
    }
}

fn paint() {
    // The one in use last, should they be the same.
    for n in [1, 0] {
        let (id, c) = (WHO[n].load(SeqCst), WITH[n].load(SeqCst));
        if id != 0 {
            unsafe { DwmSetWindowAttribute(id as HWND, DWMWA_BORDER_COLOR as u32, (&raw const c).cast(), 4) };
        }
    }
}

unsafe extern "system" fn hold(_: *mut c_void) -> u32 {
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let timer = CreateWaitableTimerExW(null(), null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
        loop {
            let age = micros() - SINCE.load(SeqCst);
            paint();
            if age > LONG {
                RUNS.store(false, SeqCst);
                // A change may have come just before that, and counted on us.
                if micros() - SINCE.load(SeqCst) > LONG || RUNS.swap(true, SeqCst) {
                    break;
                }
            } else if age < HELD && STUBBORN.load(SeqCst) {
                (0..200).for_each(|_| core::hint::spin_loop());
            } else {
                let due: i64 = if age < NEAR { -5_000 } else { -100_000 };
                if timer.is_null() || SetWaitableTimer(timer, &due, 0, None, null(), FALSE) == 0 {
                    Sleep(1);
                } else {
                    WaitForSingleObject(timer, 20);
                }
            }
        }
        CloseHandle(timer);
    }
    0
}
