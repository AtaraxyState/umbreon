//! Bars that follow the sound, as Noctalia's: how loud each of 32 bands is, from low to high, always scaled to what plays.
use crate::num::*;
use alloc::vec::Vec;

const LONG: usize = 4096;
const BANDS: usize = 32;
const TOP: f32 = 0.9;
/// How slowly bars follow: 0 at once, 1 never.
const CALM: f32 = 0.77;
/// Looks a second.
pub const RATE: f32 = 60.0;
/// The time bars take to go most of the way on screen, in milliseconds.
const TAU: f32 = 60.0;

pub struct Waves {
    /// The last sounds, in a ring.
    ring: Vec<f32>,
    at: usize,
    full: bool,
    heard: bool,
    window: Vec<f32>,
    turn: Vec<(f32, f32)>,
    /// Where each band is among the frequencies.
    bins: [f32; BANDS],
    scale: f32,
    first: bool,
    was: [f32; BANDS],
    peak: [f32; BANDS],
    fall: [f32; BANDS],
    kept: [f32; BANDS],
    goal: [f32; BANDS],
    quiet: u32,
    /// Nothing was heard for a second.
    pub idle: bool,
}

impl Waves {
    pub fn new(rate: f32) -> Waves {
        let turn = |i: usize, n: usize| 2.0 * core::f32::consts::PI * i as f32 / n as f32;
        let ratio = ln((rate / 2.0).min(20_000.0) / 20.0);
        Waves {
            ring: alloc::vec![0.0; LONG],
            at: 0,
            full: false,
            heard: false,
            window: (0..LONG).map(|i| 0.5 * (1.0 - cos(turn(i, LONG - 1)))).collect(),
            turn: (0..LONG / 2).map(|i| (cos(turn(i, LONG)), -sin(turn(i, LONG)))).collect(),
            bins: core::array::from_fn(|i| (20.0 * exp(ratio * i as f32 / (BANDS - 1) as f32) * LONG as f32 / rate).clamp(1.0, (LONG / 2) as f32)),
            scale: 0.01,
            first: true,
            was: [0.0; BANDS],
            peak: [0.0; BANDS],
            fall: [0.0; BANDS],
            kept: [0.0; BANDS],
            goal: [0.0; BANDS],
            quiet: 0,
            idle: true,
        }
    }

    /// New sound, one value per moment.
    pub fn hear(&mut self, v: f32) {
        self.ring[self.at] = v;
        self.heard |= v != 0.0;
        self.at = (self.at + 1) % LONG;
        self.full |= self.at == 0;
    }

    /// Splits the sound into its frequencies: how strong each is.
    fn split(&self) -> Vec<f32> {
        let bits = LONG.trailing_zeros();
        let mut v: Vec<(f32, f32)> = (0..LONG)
            .map(|i| {
                let j = i.reverse_bits() >> (usize::BITS - bits);
                (self.ring[(self.at + j) % LONG] * self.window[j], 0.0)
            })
            .collect();
        let mut half = 1;
        while half < LONG {
            let step = LONG / 2 / half;
            for from in (0..LONG).step_by(2 * half) {
                for k in 0..half {
                    let (c, s) = self.turn[k * step];
                    let (a, b) = (v[from + k], v[from + k + half]);
                    let b = (b.0 * c - b.1 * s, b.0 * s + b.1 * c);
                    v[from + k] = (a.0 + b.0, a.1 + b.1);
                    v[from + k + half] = (a.0 - b.0, a.1 - b.1);
                }
            }
            half *= 2;
        }
        v[..=LONG / 2].iter().map(|c| sqrt(c.0 * c.0 + c.1 * c.1)).collect()
    }

    /// One look, `RATE` times a second.
    pub fn look(&mut self) {
        if !self.full || self.idle && !self.heard {
            self.heard = false;
            return;
        }
        if !core::mem::take(&mut self.heard) {
            self.ring.iter_mut().for_each(|v| *v *= 0.85);
        }
        let all = self.split();
        let (mut over, mut silent) = (false, true);
        let mut bands: [f32; BANDS] = core::array::from_fn(|i| {
            let low = (self.bins[i] as usize).clamp(1, LONG / 2);
            let high = (low + 1).min(LONG / 2);
            let v = all[low] + (all[high] - all[low]) * (self.bins[i] - low as f32).clamp(0.0, 1.0);
            let v = (v - CALM * LONG as f32 * 0.00005).max(0.0);
            // A quiet high note stays visible next to a loud bass.
            let v = ln(1.0 + v * 0.15) / 0.15 * self.scale;
            over |= v > TOP;
            silent &= v <= 0.01;
            v.clamp(0.0, TOP)
        });
        if over {
            (self.scale, self.first) = (self.scale * 0.98, false);
        } else if !silent {
            self.scale *= if self.first { 1.1011 } else { 1.001 };
        }
        self.scale = self.scale.clamp(0.001, 30.0);
        if silent {
            self.quiet += 1;
            if self.quiet as f32 >= RATE {
                (self.idle, self.goal) = (true, [0.0; BANDS]);
                (self.was, self.peak, self.fall, self.kept, self.full) = ([0.0; BANDS], [0.0; BANDS], [0.0; BANDS], [0.0; BANDS], false);
                return;
            }
        } else {
            (self.quiet, self.idle) = (0, false);
        }
        // What falls falls faster and faster; what rises rises at once. Both are then softened.
        for i in 0..BANDS {
            if bands[i] < self.was[i] {
                bands[i] = (self.peak[i] * (1.0 - self.fall[i] * self.fall[i] * 2.0)).max(0.0);
                self.fall[i] += 0.04;
            } else {
                (self.peak[i], self.fall[i]) = (bands[i], 0.0);
            }
            self.was[i] = bands[i];
            bands[i] = (self.kept[i] * CALM + bands[i] * (1.0 - CALM)).clamp(0.0, TOP);
            self.kept[i] = bands[i];
        }
        // Each band pulls its neighbours up.
        for z in 0..BANDS {
            for way in [-1i32, 1] {
                let (mut spread, mut m) = (bands[z] / 1.5, z as i32 + way);
                while (0..BANDS as i32).contains(&m) && spread > 0.01 {
                    bands[m as usize] = bands[m as usize].max(spread);
                    (spread, m) = (spread / 1.5, m + way);
                }
            }
        }
        self.goal = bands.map(|b| b.clamp(0.0, TOP));
    }

    /// Moves what is on screen towards the last look. True while it is not there.
    pub fn follow(&self, shown: &mut [f32; BANDS], ms: f32) -> bool {
        let a = 1.0 - exp(-ms.max(0.0) / TAU);
        let mut more = false;
        for (s, g) in shown.iter_mut().zip(self.goal) {
            let d = g - *s;
            if d.abs() < 1.0 / 512.0 {
                *s = g;
            } else {
                (*s, more) = (*s + d * a, true);
            }
        }
        more
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_note_raises_its_band() {
        let mut w = Waves::new(48_000.0);
        let mut shown = [0.0; 32];
        // Each band listens to one height only, a third of an octave from the next: this one is the 18th.
        for i in 0..48_000 {
            w.hear(0.3 * (i as f32 * 883.2 * 2.0 * core::f32::consts::PI / 48_000.0).sin());
            if i % 800 == 799 {
                w.look();
                w.follow(&mut shown, 16.7);
            }
        }
        let best = (0..32).max_by(|a, b| shown[*a].total_cmp(&shown[*b])).unwrap();
        assert!(best == 17 && shown[best] > 0.3, "{best} {shown:?}");
        assert!(shown[2] < 0.1 && !w.idle);
        for i in 0..200 * 800 {
            w.hear(0.0);
            if i % 800 == 799 {
                w.look();
                w.follow(&mut shown, 16.7);
            }
        }
        assert!(w.idle && shown.iter().all(|s| *s == 0.0));
    }
}
