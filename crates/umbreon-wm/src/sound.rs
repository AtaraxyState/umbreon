//! Short sounds. The program has them inside; one of the same name in a `sounds` folder next to it is played instead. Each plays on a thread of its own that ends with it; Windows mixes them.
use crate::sys;
use alloc::format;
use core::ffi::c_void;
use core::mem::{size_of, zeroed};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use umbreon_ui::prefs::{self, S};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Media::Audio::*;
use windows_sys::Win32::System::Threading::*;

#[derive(Clone, Copy)]
pub enum Sound {
    Volume,
    Message,
    Plug,
    Unplug,
    Capture,
}

const NAMES: [&str; 5] = ["volume", "message", "plug", "unplug", "capture"];
static OURS: [&[u8]; 5] = [
    include_bytes!("../../../sounds/volume.wav"),
    include_bytes!("../../../sounds/message.wav"),
    include_bytes!("../../../sounds/plug.wav"),
    include_bytes!("../../../sounds/unplug.wav"),
    include_bytes!("../../../sounds/capture.wav"),
];
/// The same one twice at once would only be louder.
static ON: [AtomicBool; 5] = [const { AtomicBool::new(false) }; 5];

/// How loud, in thousandths.
static LEVEL: AtomicU32 = AtomicU32::new(1000);
/// How loud Noctalia is at first; the files are as loud as that.
const HALF: f32 = 0.5;

pub fn play(s: Sound) {
    let n = s as usize;
    let of = [S::SoundVolume, S::SoundNotes, S::SoundPower, S::SoundPower, S::SoundShots][n];
    let level = prefs::num(S::SoundLevel);
    if !prefs::on(S::Sounds) || !prefs::on(of) || level <= 0.0 {
        return;
    }
    // Ears hear it as Noctalia has it: to the power 2.2.
    LEVEL.store((1000.0 * umbreon_ui::num::exp(2.2 * umbreon_ui::num::ln(level / HALF))) as u32, Relaxed);
    if ON[n].swap(true, AcqRel) {
        return;
    }
    unsafe {
        let t = CreateThread(core::ptr::null(), 0, Some(run), n as *const c_void, 0, null_mut());
        if t.is_null() {
            ON[n].store(false, Release);
        } else {
            CloseHandle(t);
        }
    }
}

unsafe extern "system" fn run(n: *mut c_void) -> u32 {
    let n = n as usize;
    let own = sys::read_bytes(&sys::beside(&format!("sounds\\{}.wav", NAMES[n])));
    unsafe { whole(own.as_deref().unwrap_or(OURS[n])) };
    ON[n].store(false, Release);
    0
}

type Open = unsafe extern "system" fn(*mut HWAVEOUT, u32, *const WAVEFORMATEX, usize, usize, u32) -> u32;
type Head = unsafe extern "system" fn(HWAVEOUT, *mut WAVEHDR, u32) -> u32;
type Close = unsafe extern "system" fn(HWAVEOUT) -> u32;

/// Plays a file as `tools/sounds.sh` makes them, the head 44 bytes long, and comes back at its end.
unsafe fn whole(b: &[u8]) {
    let run = || {
        let n = |at: usize| Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]));
        let (channels, bits) = (n(22)?, n(34)?);
        let rate = n(24)? as u32 | (n(26)? as u32) << 16;
        let data = b.get(44..).filter(|d| !d.is_empty() && b.starts_with(b"RIFF") && bits == 16 && channels > 0 && rate > 0)?;
        let open = sys::late!("winmm.dll", "waveOutOpen", Open)?;
        let prepare = sys::late!("winmm.dll", "waveOutPrepareHeader", Head)?;
        let write = sys::late!("winmm.dll", "waveOutWrite", Head)?;
        let done = sys::late!("winmm.dll", "waveOutUnprepareHeader", Head)?;
        let close = sys::late!("winmm.dll", "waveOutClose", Close)?;
        let each = channels * 2;
        let f = WAVEFORMATEX { wFormatTag: 1, nChannels: channels, nSamplesPerSec: rate, nAvgBytesPerSec: rate * each as u32, nBlockAlign: each, wBitsPerSample: 16, cbSize: 0 };
        unsafe {
            let ended = CreateEventW(core::ptr::null(), 0, 0, core::ptr::null());
            let mut w: HWAVEOUT = zeroed();
            let level = LEVEL.load(Relaxed) as i32;
            let louder: alloc::vec::Vec<i16> = if level == 1000 { alloc::vec::Vec::new() } else { data.chunks_exact(2).map(|c| (i16::from_le_bytes([c[0], c[1]]) as i32 * level / 1000).clamp(-32768, 32767) as i16).collect() };
            let (at, long) = if louder.is_empty() { (data.as_ptr(), data.len()) } else { (louder.as_ptr().cast(), louder.len() * 2) };
            let e = open(&mut w, WAVE_MAPPER, &f, ended as usize, 0, CALLBACK_EVENT);
            if e != 0 {
                note!("son : pas de sortie, code {e}\r\n");
            } else {
                let mut h = WAVEHDR { lpData: at as _, dwBufferLength: long as u32, ..zeroed() };
                let size = size_of::<WAVEHDR>() as u32;
                if prepare(w, &mut h, size) == 0 {
                    write(w, &mut h, size);
                    // It signals when opened too. Three seconds are more than the longest one lasts.
                    for _ in 0..30 {
                        if core::ptr::read_volatile(&raw const h.dwFlags) & WHDR_DONE != 0 {
                            break;
                        }
                        WaitForSingleObject(ended, 100);
                    }
                    if core::ptr::read_volatile(&raw const h.dwFlags) & WHDR_DONE == 0
                        && let Some(reset) = sys::late!("winmm.dll", "waveOutReset", Close)
                    {
                        reset(w);
                    }
                    done(w, &mut h, size);
                }
                close(w);
            }
            CloseHandle(ended);
        }
        Some(())
    };
    run();
}
