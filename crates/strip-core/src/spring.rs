//! Critically damped spring, the curve Umbriel uses. Exact for any frame time, so a late frame does not change the path.

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub pos: f64,
    pub vel: f64,
    pub to: f64,
    /// Square root of the stiffness. Umbriel's `spring:1,800` is 28.28.
    pub omega: f64,
}

pub const OMEGA_800: f64 = 28.284271247461902;
pub const OMEGA_1000: f64 = 31.622776601683793;

impl Spring {
    pub const fn new(at: f64) -> Self {
        Self::with(at, OMEGA_800)
    }
    pub const fn with(at: f64, omega: f64) -> Self {
        Self { pos: at, vel: 0.0, to: at, omega }
    }
    /// Advances by `dt` seconds. Returns false once it has settled.
    pub fn step(&mut self, dt: f64) -> bool {
        let x = self.pos - self.to;
        let k = self.vel + self.omega * x;
        let e = exp_neg(self.omega * dt);
        self.pos = self.to + (x + k * dt) * e;
        self.vel = (self.vel - self.omega * k * dt) * e;
        let far = |v: f64, lim: f64| v > lim || v < -lim;
        if far(self.pos - self.to, 0.5) || far(self.vel, 20.0) {
            return true;
        }
        (self.pos, self.vel) = (self.to, 0.0);
        false
    }
}

/// e^-x for x >= 0. `f64::exp` is not in `core`.
pub fn exp_neg(x: f64) -> f64 {
    if x > 700.0 {
        return 0.0;
    }
    let (mut y, mut n) = (x, 0);
    while y > 0.25 {
        y *= 0.5;
        n += 1;
    }
    let mut r = 1.0;
    for i in (1..=12).rev() {
        r = 1.0 - y / i as f64 * r;
    }
    for _ in 0..n {
        r *= r;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exp_matches_std() {
        for i in 0..4000 {
            let x = i as f64 * 0.01;
            assert!((exp_neg(x) - (-x).exp()).abs() < 1e-12, "{x}");
        }
    }

    #[test]
    fn settles_without_overshoot_and_ignores_frame_rate() {
        let run = |dt: f64| {
            let (mut s, mut t, mut last) = (Spring::new(0.0), 0.0, 0.0);
            s.to = 1900.0;
            while s.step(dt) {
                t += dt;
                assert!(s.pos >= last && s.pos <= 1900.0);
                last = s.pos;
            }
            assert_eq!(s.pos, 1900.0);
            t
        };
        let (fast, slow) = (run(1.0 / 155.0), run(1.0 / 60.0));
        assert!(fast < 0.5 && (fast - slow).abs() < 0.02, "{fast} {slow}");
    }

    #[test]
    fn new_target_keeps_the_speed() {
        let mut s = Spring::new(0.0);
        s.to = 1000.0;
        for _ in 0..10 {
            s.step(1.0 / 155.0);
        }
        let v = s.vel;
        s.to = 2000.0;
        assert!(v > 0.0 && s.vel == v);
    }
}
