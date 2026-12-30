//! The sound that comes out of the PC, for the bars of the Media page. Only while that page is on screen.
use umbreon_ui::waves::{RATE, Waves};
use umbreon_win::clock::micros;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::core::*;

pub struct Listener {
    client: IAudioClient,
    take: IAudioCaptureClient,
    channels: usize,
    waves: Waves,
    looked: i64,
    drawn: i64,
}

impl Listener {
    pub fn new() -> Result<Listener> {
        const FLOAT: u16 = 3;
        const EXTENSIBLE: u16 = 0xFFFE;
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let client: IAudioClient = all.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
            let f = client.GetMixFormat()?;
            let (tag, bits, channels, rate) = ((*f).wFormatTag, (*f).wBitsPerSample, (*f).nChannels as usize, (*f).nSamplesPerSec);
            // Windows mixes in 32-bit floats, always.
            let ok = matches!(tag, FLOAT | EXTENSIBLE) && bits == 32 && channels > 0;
            let r = if ok { client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, f, None) } else { Err(Error::empty()) };
            CoTaskMemFree(Some(f.cast()));
            r?;
            let take: IAudioCaptureClient = client.GetService()?;
            client.Start()?;
            Ok(Listener { client, take, channels, waves: Waves::new(rate as f32), looked: 0, drawn: 0 })
        }
    }

    /// Takes what was played since, and moves the bars. True while they move.
    pub fn follow(&mut self, bars: &mut [f32; 32]) -> bool {
        let now = micros();
        unsafe {
            while self.take.GetNextPacketSize().is_ok_and(|n| n > 0) {
                let (mut p, mut n, mut flags) = (core::ptr::null_mut(), 0, 0);
                if self.take.GetBuffer(&mut p, &mut n, &mut flags, None, None).is_err() {
                    break;
                }
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                let s: &[f32] = if silent || p.is_null() { &[] } else { core::slice::from_raw_parts(p.cast(), n as usize * self.channels) };
                let part = 1.0 / self.channels as f32;
                s.chunks_exact(self.channels).for_each(|c| self.waves.hear(c.iter().sum::<f32>() * part));
                _ = self.take.ReleaseBuffer(n);
            }
        }
        let step = (1e6 / RATE) as i64;
        if now - self.looked >= step {
            self.waves.look();
            self.looked = if now - self.looked > 3 * step { now } else { self.looked + step };
        }
        let ms = (now - self.drawn).min(100_000) as f32 / 1000.0;
        self.drawn = now;
        let moves = self.waves.follow(bars, ms);
        moves || !self.waves.idle
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        _ = unsafe { self.client.Stop() };
    }
}

