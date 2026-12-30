//! Slow things done aside, one after the other, so that what is on the screen never waits for them.
//!
//! The thread that does them ends as soon as there is nothing left to do.
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use core::cell::UnsafeCell;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

type Job = Box<dyn FnOnce() + Send>;

/// The job being done, where it comes from and since when: one that never ends holds up all the others.
static NOW: Lock<(&str, i64)> = Lock::new(("", 0));

/// Where results are looked at, with which message.
static mut TELL: (HWND, u32) = (null_mut(), 0);
/// What waits, and whether a thread is at it.
static JOBS: Lock<(VecDeque<(&'static str, Job)>, bool)> = Lock::new((VecDeque::new(), false));

/// Something several threads touch, one at a time.
pub struct Lock<T>(UnsafeCell<SRWLOCK>, UnsafeCell<T>);
unsafe impl<T> Sync for Lock<T> {}

impl<T> Lock<T> {
    pub const fn new(t: T) -> Lock<T> {
        Lock(UnsafeCell::new(SRWLOCK_INIT), UnsafeCell::new(t))
    }

    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        unsafe {
            AcquireSRWLockExclusive(self.0.get());
            let r = f(&mut *self.1.get());
            ReleaseSRWLockExclusive(self.0.get());
            r
        }
    }
}

pub fn open(tell: HWND, message: u32) {
    unsafe { TELL = (tell, message) };
}

unsafe extern "system" fn thread(_: *mut core::ffi::c_void) -> u32 {
    unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) };
    loop {
        let job = JOBS.with(|(jobs, runs)| {
            let j = jobs.pop_front();
            *runs = j.is_some();
            j
        });
        match job {
            Some((from, j)) => {
                let since = umbreon_win::clock::micros();
                NOW.with(|n| *n = (from, since));
                j();
                let took = (umbreon_win::clock::micros() - since) / 1000;
                NOW.with(|n| *n = ("", 0));
                if took > 2000 {
                    note!("slow task: {from}, {took} ms\r\n");
                }
            }
            None => break,
        }
    }
    unsafe { CoUninitialize() };
    // What the work needed is freed by now, but Windows keeps it at hand.
    umbreon_win::rt::trim();
    0
}

/// Does `slow` aside, then `then` with what came out of it, back on the thread that draws.
pub fn run<T: Send + 'static, S: FnOnce() -> T + Send + 'static>(slow: S, then: impl FnOnce(T) + Send + 'static) {
    let from = core::any::type_name::<S>();
    let job: Job = Box::new(move || {
        let r = slow();
        here(move || then(r));
    });
    let start = JOBS.with(|(jobs, runs)| {
        jobs.push_back((from, job));
        !core::mem::replace(runs, true)
    });
    if start {
        unsafe {
            let t = CreateThread(null(), 0, Some(thread), null(), 0, null_mut());
            if t.is_null() {
                note!("no thread: {}\r\n", GetLastError());
                JOBS.with(|j| j.1 = false);
            }
            CloseHandle(t);
        }
    }
}

/// Writes down the job that holds the others up, if one has for long.
pub fn stuck() {
    let (from, since) = NOW.with(|n| *n);
    let (waiting, ms) = (JOBS.with(|j| j.0.len()), (umbreon_win::clock::micros() - since) / 1000);
    if since != 0 && ms > 2000 {
        note!("task stuck for {ms} ms: {from}, {waiting} waiting\r\n");
    }
}

/// From any thread: does this on the one that draws.
pub fn here(f: impl FnOnce() + Send + 'static) {
    let f: Box<Job> = Box::new(Box::new(f));
    let p = Box::into_raw(f);
    unsafe {
        if PostMessageW(TELL.0, TELL.1, 0, p as LPARAM) == 0 {
            drop(Box::from_raw(p));
        }
    }
}

/// The message of `open` came.
pub fn heard(lp: LPARAM) {
    unsafe { Box::from_raw(lp as *mut Job)() };
}
