//! The graphics card: how busy, how full, how hot. Asked of Windows' own graphics kernel, as the Task Manager does, so it works
//! for every maker. NVIDIA's library says the same but keeps 20 MB until the program ends, and Windows' counters keep 4 MB.
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::mem::{size_of, zeroed};
use umbreon_win::clock::micros;
use windows_sys::Wdk::Graphics::Direct3D::*;
use windows_sys::Win32::Foundation::{HANDLE, LUID};

/// How long an engine has worked, in tenths of microseconds, when that was read, and its share of the time since the read before.
#[derive(Clone, Copy, Default)]
struct Work {
    ran: i64,
    when: i64,
    share: f32,
    /// Read twice at least: there was something to compare with.
    known: bool,
}

impl Work {
    fn read(&mut self, ran: i64) {
        let now = micros() * 10;
        if self.when > 0 && now > self.when {
            self.share = ((ran - self.ran).max(0) as f32 / (now - self.when) as f32).min(1.0);
            self.known = true;
        }
        (self.ran, self.when) = (ran, now);
    }
}

#[derive(Clone, Copy, Default)]
struct Engine {
    all: Work,
    /// Of this very program.
    mine: Work,
}

struct Card {
    /// Windows' handle on it, closed at the end.
    h: u32,
    id: LUID,
    engines: Vec<Engine>,
    /// Which one had its turn last.
    turn: usize,
    parts: u32,
    /// Its own memory.
    size: u64,
}

pub struct Cards {
    /// The one with the most memory first.
    all: Vec<Card>,
}

#[derive(Default)]
pub struct Look {
    /// The busiest engine of the busiest card, 0 to 1. None the first time: there is nothing to compare with.
    pub used: Option<f32>,
    /// The same, for this very program alone.
    pub mine: f32,
}

fn ask<T>(h: u32, what: KMTQUERYADAPTERINFOTYPE) -> Option<T> {
    unsafe {
        let mut v: T = zeroed();
        let mut q = D3DKMT_QUERYADAPTERINFO { hAdapter: h, Type: what, pPrivateDriverData: (&raw mut v).cast::<c_void>(), PrivateDriverDataSize: size_of::<T>() as u32 };
        (D3DKMTQueryAdapterInfo(&mut q) >= 0).then_some(v)
    }
}

/// One of the kernel's counts. `n`: which engine or which part of the memory.
fn count(id: LUID, what: D3DKMT_QUERYSTATISTICS_TYPE, of: HANDLE, n: u32) -> Option<D3DKMT_QUERYSTATISTICS_RESULT> {
    unsafe {
        let mut q: D3DKMT_QUERYSTATISTICS = zeroed();
        (q.Type, q.AdapterLuid, q.hProcess) = (what, id, of);
        q.Anonymous.QueryNode.NodeId = n;
        (D3DKMTQueryStatistics(&raw mut q) >= 0).then_some(q.QueryResult)
    }
}

impl Cards {
    pub fn new() -> Option<Cards> {
        unsafe {
            let mut found: [D3DKMT_ADAPTERINFO; 16] = zeroed();
            let mut q = D3DKMT_ENUMADAPTERS2 { NumAdapters: 16, pAdapters: found.as_mut_ptr() };
            if D3DKMTEnumAdapters2(&mut q) < 0 {
                return None;
            }
            let mut all = Vec::new();
            for a in &found[..(q.NumAdapters as usize).min(16)] {
                // Bit 2: drawn by the processor, which is no card.
                let real = ask::<u32>(a.hAdapter, KMTQAITYPE_ADAPTERTYPE).is_some_and(|k| k & 4 == 0);
                match count(a.AdapterLuid, D3DKMT_QUERYSTATISTICS_ADAPTER, core::ptr::null_mut(), 0).filter(|_| real) {
                    Some(r) => {
                        let (engines, parts) = (r.AdapterInformation.NodeCount.min(64) as usize, r.AdapterInformation.NbSegments.min(64));
                        let size = ask::<D3DKMT_SEGMENTSIZEINFO>(a.hAdapter, KMTQAITYPE_GETSEGMENTSIZE).map_or(0, |s| s.DedicatedVideoMemorySize);
                        all.push(Card { h: a.hAdapter, id: a.AdapterLuid, engines: alloc::vec![Engine::default(); engines], turn: 0, parts, size });
                    }
                    None => close(a.hAdapter),
                }
            }
            all.sort_by_key(|c| core::cmp::Reverse(c.size));
            (!all.is_empty()).then_some(Cards { all })
        }
    }

    /// How much they worked since the last look. `mine`: this very program too.
    ///
    /// Reading an engine takes 0.4 ms, as the driver is asked for its speed at the same time, and a card has a dozen. So each time:
    /// the first, which draws, those that were at work, and one of the others in its turn.
    pub fn look(&mut self, mine: bool) -> Look {
        let mut l = Look::default();
        for c in &mut self.all {
            c.turn = if c.turn + 1 < c.engines.len() { c.turn + 1 } else { 1 };
            for (n, e) in c.engines.iter_mut().enumerate() {
                if (n == 0 || n == c.turn || e.all.share > 0.02)
                    && let Some(r) = count(c.id, D3DKMT_QUERYSTATISTICS_NODE, core::ptr::null_mut(), n as u32)
                {
                    e.all.read(unsafe { r.NodeInformation.GlobalInformation.RunningTime });
                }
                // -1: this program, which needs no opening. This one is quick.
                if mine && let Some(r) = count(c.id, D3DKMT_QUERYSTATISTICS_PROCESS_NODE, -1isize as HANDLE, n as u32) {
                    e.mine.read(unsafe { r.ProcessNodeInformation.RunningTime });
                    l.mine = l.mine.max(e.mine.share);
                }
                if e.all.known {
                    l.used = Some(l.used.unwrap_or(0.0).max(e.all.share));
                }
            }
        }
        l
    }
    /// The main card's own memory: used, and all of it.
    pub fn memory(&self) -> Option<(u64, u64)> {
        let c = self.all.first().filter(|c| c.size > 0)?;
        let mut used = 0;
        for n in 0..c.parts {
            if let Some(r) = count(c.id, D3DKMT_QUERYSTATISTICS_SEGMENT, core::ptr::null_mut(), n) {
                let s = unsafe { r.SegmentInformation };
                // The other parts are the computer's own memory, lent to the card.
                if s.Aperture == 0 {
                    used += s.BytesResident;
                }
            }
        }
        Some((used.min(c.size), c.size))
    }

    /// In degrees. None if its driver does not say.
    pub fn heat(&self) -> Option<f32> {
        let p: D3DKMT_ADAPTER_PERFDATA = ask(self.all.first()?.h, KMTQAITYPE_ADAPTERPERFDATA)?;
        (p.Temperature > 0).then_some(p.Temperature as f32 / 10.0)
    }

    pub fn name(&self) -> Option<String> {
        let r: D3DKMT_ADAPTERREGISTRYINFO = ask(self.all.first()?.h, KMTQAITYPE_ADAPTERREGISTRYINFO)?;
        let s = String::from_utf16_lossy(r.AdapterString.split(|c| *c == 0).next()?);
        (!s.trim().is_empty()).then(|| s.trim().into())
    }
}

fn close(h: u32) {
    unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: h }) };
}

impl Drop for Cards {
    fn drop(&mut self) {
        self.all.iter().for_each(|c| close(c.h));
    }
}
