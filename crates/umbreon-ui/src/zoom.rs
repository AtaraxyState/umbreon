//! Magnifying a monitor about the pointer, as Umbriel does: what is under the pointer stays under it, so a click lands where
//! it seems to.
use strip_core::Rect;

const STEP: f64 = 1.25;
const MOST: f64 = 16.0;
/// Milliseconds.
const LASTS: f64 = 150.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Zoom {
    from: f64,
    to: f64,
    since: f64,
    /// The point that does not move, from 0 to 1 on each side: a change of size keeps it on the screen.
    at: (f64, f64),
}

impl Default for Zoom {
    fn default() -> Zoom {
        Zoom { from: 1.0, to: 1.0, since: -1e9, at: (0.5, 0.5) }
    }
}

impl Zoom {
    /// How large now, and whether that still changes.
    pub fn factor(&self, now: f64) -> (f64, bool) {
        let t = ((now - self.since) / LASTS).clamp(0.0, 1.0);
        let left = 1.0 - t;
        (self.to + (self.from - self.to) * left * left * left, t < 1.0)
    }

    pub fn is_on(&self, now: f64) -> bool {
        self.to > 1.0 || self.factor(now).0 > 1.0
    }

    /// A step larger or smaller.
    pub fn step(&mut self, larger: bool, now: f64) {
        let f = if larger { self.to * STEP } else { self.to / STEP };
        self.go(if f < 1.001 { 1.0 } else { f.min(MOST) }, now);
    }

    pub fn reset(&mut self, now: f64) {
        self.go(1.0, now);
    }

    fn go(&mut self, to: f64, now: f64) {
        if to != self.to {
            (self.from, self.to, self.since) = (self.factor(now).0, to, now);
        }
    }

    /// The pointer is here. It counts only on this monitor.
    pub fn follow(&mut self, mon: &Rect, x: i32, y: i32) {
        if mon.has(x, y) {
            self.at = ((x - mon.l) as f64 / mon.w() as f64, (y - mon.t) as f64 / mon.h() as f64);
        }
    }

    /// The part of the desktop that fills the monitor: its corner and its size.
    pub fn part(&self, mon: &Rect, now: f64) -> (f64, f64, f64, f64) {
        let (f, _) = self.factor(now);
        let (w, h) = (mon.w() as f64, mon.h() as f64);
        let rest = 1.0 - 1.0 / f;
        (mon.l as f64 + self.at.0 * w * rest, mon.t as f64 + self.at.1 * h * rest, w / f, h / f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON: Rect = Rect::new(2560, 0, 6400, 2160);

    #[test]
    fn steps_and_ends() {
        let mut z = Zoom::default();
        assert!(!z.is_on(0.0));
        z.step(false, 0.0);
        assert_eq!(z, Zoom::default());
        z.step(true, 0.0);
        assert_eq!(z.factor(0.0), (1.0, true));
        assert!(z.is_on(0.0) && z.factor(75.0).0 > 1.2);
        assert_eq!(z.factor(150.0), (1.25, false));
        (0..30).for_each(|n| z.step(true, 200.0 * n as f64));
        assert_eq!(z.factor(1e6).0, 16.0);
        (0..12).for_each(|n| z.step(false, 1e6 + 200.0 * n as f64));
        assert!(z.is_on(2e6));
        z.step(false, 2e6);
        assert!(z.is_on(2e6 + 100.0) && !z.is_on(2e6 + 150.0));
    }

    #[test]
    fn what_is_under_the_pointer_stays_there() {
        let mut z = Zoom::default();
        z.step(true, 0.0);
        for (x, y) in [(2560, 0), (6399, 2159), (4000, 700), (3001, 2000)] {
            z.follow(&MON, x, y);
            for now in [0.0, 40.0, 100.0, 500.0] {
                let (l, t, w, h) = z.part(&MON, now);
                let (f, _) = z.factor(now);
                assert!((l + (x - 2560) as f64 / f - x as f64).abs() < 1e-6 && (t + y as f64 / f - y as f64).abs() < 1e-6);
                assert!(l >= 2560.0 && t >= 0.0 && l + w <= 6400.001 && t + h <= 2160.001);
            }
        }
        let was = z;
        z.follow(&MON, 100, 100);
        assert_eq!(z, was, "the pointer is on another monitor");
    }
}
