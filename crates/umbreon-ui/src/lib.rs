//! Noctalia's look, drawn in memory. Nothing here knows about Windows: on Linux the same code draws pictures that
//! `tools/compare.py` sets against photographs of the real thing.
#![no_std]
extern crate alloc;

pub mod annotate;
pub mod bar;
pub mod boxes;
pub mod calc;
pub mod canvas;
pub mod clip;
pub mod control;
pub mod edit;
pub mod explorer;
pub mod files;
pub mod font;
pub mod icons;
pub mod json;
pub mod launcher;
pub mod mark;
pub mod osd;
pub mod over;
pub mod pick;
pub mod prefs;
pub mod search;
pub mod session;
pub mod settings;
pub mod shot;
pub mod style;
pub mod theme;
pub mod toast;
pub mod ui;
pub mod wall;
pub mod when;
pub mod waves;
pub mod xml;
pub mod zoom;

/// Floating-point helpers the core library lacks without a C runtime.
pub mod num {
    use core::arch::x86_64::*;
    pub fn sqrt(v: f32) -> f32 {
        unsafe { _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(v))) }
    }
    /// How long the way (`x`, `y`) is.
    pub fn hypot(x: f32, y: f32) -> f32 {
        sqrt(x * x + y * y)
    }
    pub fn floor(v: f32) -> f32 {
        let t = v as i32 as f32;
        if t > v { t - 1.0 } else { t }
    }
    pub fn ceil(v: f32) -> f32 {
        -floor(-v)
    }
    /// Halves away from zero, as C's `round`.
    pub fn round(v: f32) -> f32 {
        if v < 0.0 { -floor(-v + 0.5) } else { floor(v + 0.5) }
    }
    /// Good to about a millionth.
    pub fn sin(v: f32) -> f32 {
        let t = v as f64 * core::f64::consts::FRAC_1_PI;
        let n = if t < 0.0 { t - 0.5 } else { t + 0.5 } as i64;
        let x = (t - n as f64) * core::f64::consts::PI;
        let q = x * x;
        let s = x * (1.0 - q / 6.0 * (1.0 - q / 20.0 * (1.0 - q / 42.0 * (1.0 - q / 72.0 * (1.0 - q / 110.0)))));
        (if n % 2 == 0 { s } else { -s }) as f32
    }
    pub fn cos(v: f32) -> f32 {
        sin(v + core::f32::consts::FRAC_PI_2)
    }
    pub fn exp(v: f32) -> f32 {
        let t = v as f64 * core::f64::consts::LOG2_E;
        let n = (if t < 0.0 { t - 0.5 } else { t + 0.5 } as i64).clamp(-1000, 1000);
        let x = (t - n as f64) * core::f64::consts::LN_2;
        let e = 1.0 + x * (1.0 + x / 2.0 * (1.0 + x / 3.0 * (1.0 + x / 4.0 * (1.0 + x / 5.0 * (1.0 + x / 6.0)))));
        (e * f64::from_bits(((n + 1023) as u64) << 52)) as f32
    }
    /// Of a positive number.
    pub fn ln(v: f32) -> f32 {
        let b = (v as f64).to_bits();
        let mut e = (b >> 52) as i64 - 1023;
        let mut m = f64::from_bits(b & ((1 << 52) - 1) | 1023 << 52);
        if m > core::f64::consts::SQRT_2 {
            m /= 2.0;
            e += 1;
        }
        let x = (m - 1.0) / (m + 1.0);
        let q = x * x;
        (e as f64 * core::f64::consts::LN_2 + 2.0 * x * (1.0 + q * (1.0 / 3.0 + q * (0.2 + q * (1.0 / 7.0 + q / 9.0))))) as f32
    }
    pub fn smoothstep(a: f32, b: f32, v: f32) -> f32 {
        let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn functions_match_the_real_ones() {
        for i in -2000..2000 {
            let v = i as f32 * 0.01;
            assert!((super::num::sin(v) - v.sin()).abs() < 2e-6, "sin {v}");
            assert!((super::num::cos(v) - v.cos()).abs() < 2e-6, "cos {v}");
            assert!((super::num::exp(v) / v.exp() - 1.0).abs() < 2e-5, "exp {v}");
            if v > 0.0 {
                assert!((super::num::ln(v) - v.ln()).abs() < 2e-6, "ln {v}");
            }
        }
    }
}
