//! Sizes and colours, by Noctalia's names. Sizes are at 100 %.
use crate::num::sqrt;
use crate::prefs::{self, S};

pub const RADIUS_SM: f32 = 3.0;
pub const RADIUS_MD: f32 = 6.0;
pub const RADIUS_LG: f32 = 9.0;
pub const RADIUS_XL: f32 = 12.0;
pub const BORDER: f32 = 1.0;
pub const RING: f32 = 2.0;
pub const XS: f32 = 4.0;
pub const SM: f32 = 8.0;
pub const MD: f32 = 12.0;
pub const LG: f32 = 16.0;
pub const PADDING: f32 = 14.0;
pub const MINI: f32 = 11.0;
pub const CAPTION: f32 = 13.0;
pub const BODY: f32 = 14.0;
pub const TITLE: f32 = 16.0;
pub const HEADER: f32 = 20.0;
pub const CONTROL_SM: f32 = 32.0;
pub const CONTROL: f32 = 38.0;
pub const CONTROL_LG: f32 = 44.0;
pub const DISABLED: f32 = 0.55;

/// Milliseconds.
pub const FAST: f32 = 100.0;
pub const NORMAL: f32 = 200.0;
pub const SLOW: f32 = 400.0;

/// The shadow under bar, panels and toasts: how far it spreads, how far it falls.
pub const SHADOW: f32 = 12.0;
const FALL: f32 = 2.0;

/// How far it falls to the right and down, as chosen.
pub fn fall() -> (f32, f32) {
    match prefs::name(S::ShadowWay) {
        "center" => (0.0, 0.0),
        "up" => (0.0, -FALL),
        "left" => (-FALL, 0.0),
        "right" => (FALL, 0.0),
        "down_left" => (-FALL, FALL),
        "down_right" => (FALL, FALL),
        "up_left" => (-FALL, -FALL),
        "up_right" => (FALL, -FALL),
        _ => (0.0, FALL),
    }
}

/// A size of text, larger or smaller as chosen.
pub fn text(size: f32) -> f32 {
    size * prefs::num(S::TypeScale)
}

/// How much a floating panel hides of what is behind it, and a card of its panel.
pub fn glass() -> (f32, f32) {
    [(1.0, 1.0), (0.80, 0.88), (0.55, 0.65)][prefs::pick(S::Glass)]
}

/// How dark it is, as chosen.
pub fn shade() -> f32 {
    prefs::num(S::ShadowAlpha)
}

/// How long a movement of `ms` lasts with the speed chosen: not at all without animations.
pub fn lasts(ms: f32) -> f32 {
    if prefs::on(S::Animate) { ms / prefs::num(S::Speed).max(0.1) } else { 0.0 }
}

/// How far a movement of `ms` is after `gone`, from 0 to 1.
pub fn way(gone: f32, ms: f32) -> f32 {
    let ms = lasts(ms);
    if gone >= ms { 1.0 } else { (gone / ms).max(0.0) }
}

/// 0xRRGGBB.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Palette {
    pub primary: u32,
    pub on_primary: u32,
    pub primary_container: u32,
    pub on_primary_container: u32,
    pub secondary: u32,
    pub on_secondary: u32,
    pub secondary_container: u32,
    pub on_secondary_container: u32,
    pub tertiary: u32,
    pub on_tertiary: u32,
    pub error: u32,
    pub on_error: u32,
    pub surface: u32,
    pub on_surface: u32,
    pub on_surface_variant: u32,
    pub surface_container_low: u32,
    pub surface_container: u32,
    pub outline_variant: u32,
    pub hover: u32,
    pub on_hover: u32,
}

/// Mix of two colours, `t` of the second.
pub fn blend(a: u32, b: u32, t: f32) -> u32 {
    let c = |s: u32| {
        let (x, y) = ((a >> s & 0xFF) as f32, (b >> s & 0xFF) as f32);
        ((x + (y - x) * t + 0.5) as u32) << s
    };
    c(16) | c(8) | c(0)
}

impl Palette {
    /// The colour of the role chosen in this setting. None: things keep their own.
    pub fn chosen(&self, s: S) -> Option<u32> {
        let p = self;
        Some(match prefs::name(s) {
            "primary" => p.primary,
            "on_primary" => p.on_primary,
            "primary_container" => p.primary_container,
            "on_primary_container" => p.on_primary_container,
            "secondary" => p.secondary,
            "on_secondary" => p.on_secondary,
            "secondary_container" => p.secondary_container,
            "on_secondary_container" => p.on_secondary_container,
            "tertiary" => p.tertiary,
            "on_tertiary" => p.on_tertiary,
            "error" => p.error,
            "on_error" => p.on_error,
            "surface" => p.surface,
            "on_surface" => p.on_surface,
            "on_surface_variant" => p.on_surface_variant,
            "surface_container_low" => p.surface_container_low,
            "surface_container" => p.surface_container,
            "outline_variant" => p.outline_variant,
            "hover" => p.hover,
            "on_hover" => p.on_hover,
            _ => return None,
        })
    }

    /// The colour of an outline.
    pub fn edge(&self, s: S) -> u32 {
        self.chosen(s).unwrap_or(self.outline_variant)
    }

    /// Darks darker, lights lighter, and outlines that are seen well: as Noctalia does.
    pub fn stark(&self, light: bool) -> Palette {
        let mut c = self.all();
        for v in &mut c {
            let t = tone(*v);
            *v = toned(*v, if t < 50.0 { (t - 20.0).max(0.0) } else { (t + 20.0).min(100.0) });
        }
        let mut p = Palette::from_all(c);
        let t = tone(self.outline_variant);
        p.outline_variant = toned(self.outline_variant, if light { t.min(20.0) } else { t.max(80.0) });
        p
    }

    pub fn all(&self) -> [u32; 20] {
        let p = self;
        [p.primary, p.on_primary, p.primary_container, p.on_primary_container, p.secondary, p.on_secondary, p.secondary_container, p.on_secondary_container, p.tertiary, p.on_tertiary, p.error, p.on_error, p.surface, p.on_surface, p.on_surface_variant, p.surface_container_low, p.surface_container, p.outline_variant, p.hover, p.on_hover]
    }

    pub fn from_all(c: [u32; 20]) -> Palette {
        let [primary, on_primary, primary_container, on_primary_container, secondary, on_secondary, secondary_container, on_secondary_container, tertiary, on_tertiary, error, on_error, surface, on_surface, on_surface_variant, surface_container_low, surface_container, outline_variant, hover, on_hover] = c;
        Palette { primary, on_primary, primary_container, on_primary_container, secondary, on_secondary, secondary_container, on_secondary_container, tertiary, on_tertiary, error, on_error, surface, on_surface, on_surface_variant, surface_container_low, surface_container, outline_variant, hover, on_hover }
    }

    /// The roles a palette file gives; the others follow from them, as in Noctalia.
    #[allow(clippy::too_many_arguments)]
    pub const fn new(primary: u32, secondary: u32, tertiary: u32, error: u32, on: u32, surface: u32, on_surface: u32, container: u32, variant: u32, outline: u32) -> Palette {
        Palette {
            primary,
            on_primary: on,
            primary_container: 0,
            on_primary_container: primary,
            secondary,
            on_secondary: on,
            secondary_container: 0,
            on_secondary_container: secondary,
            tertiary,
            on_tertiary: on,
            error,
            on_error: on,
            surface,
            on_surface,
            on_surface_variant: variant,
            surface_container_low: 0,
            surface_container: container,
            outline_variant: outline,
            hover: tertiary,
            on_hover: on,
        }
    }

    /// From the colours a palette gives: each accent followed by what is readable on it, then surfaces, outline and hover.
    pub fn roles(c: &[u32; 15]) -> Palette {
        let p = Palette::new(c[0], c[2], c[4], c[6], c[1], c[8], c[9], c[10], c[11], c[12]);
        Palette { on_secondary: c[3], on_tertiary: c[5], on_error: c[7], hover: c[13], on_hover: c[14], ..p }.derive()
    }

    pub fn derive(mut self) -> Palette {
        self.primary_container = blend(self.surface, self.primary, 0.3);
        self.secondary_container = blend(self.surface, self.secondary, 0.3);
        self.surface_container_low = blend(self.surface, self.surface_container, 0.5);
        self.on_primary_container = readable(self.primary, self.primary_container);
        self.on_secondary_container = readable(self.secondary, self.secondary_container);
        self
    }
}

pub const TOKYO_NIGHT_MOON: Palette =
    Palette::new(0x7a88cf, 0xd7729f, 0x9cd58a, 0xf7768e, 0x1f2335, 0x1f2335, 0xa9b1d6, 0x2c314a, 0xc0caf5, 0x4b517a);

/// Black or white, whichever is read best on this.
pub fn on(under: u32) -> u32 {
    if luminance(under) > 0.179 { 0 } else { 0xFF_FFFF }
}

/// What stands a little out of this surface: lighter in the dark, darker in the light, of the same hue.
pub fn raised(c: u32, dark: bool) -> u32 {
    let v = |s: u32| (c >> s & 0xFF) as f32 / 255.0;
    let (r, g, b) = (v(16), v(8), v(0));
    let l = (r.max(g).max(b) + r.min(g).min(b)) / 2.0;
    let to = if dark { (l + 0.04).min(0.4) } else { (l - 0.04).max(0.6) };
    // Same hue, same saturation: channels follow the lightness from black below a half, from white above.
    let grown = |v: f32| match (l < 0.5, to < 0.5) {
        (true, true) if l > 0.0 => v * to / l,
        (false, false) if l < 1.0 => 1.0 - (1.0 - v) * (1.0 - to) / (1.0 - l),
        _ => to,
    };
    let byte = |v: f32| (grown(v).clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    byte(r) << 16 | byte(g) << 8 | byte(b)
}

/// sRGB to linear light and back, 0 to 1.
fn linear(v: f32) -> f32 {
    if v <= 0.04045 {
        return v / 12.92;
    }
    // b^2.4 = b² · (b²)^(1/5)
    let b = (v + 0.055) / 1.055;
    let n = b * b;
    let mut x = f32::from_bits(((n.to_bits() as i32 - 0x3F80_0000) / 5 + 0x3F80_0000) as u32);
    for _ in 0..4 {
        let x4 = x * x * x * x;
        x -= (x4 * x - n) / (5.0 * x4);
    }
    n * x
}

fn encoded(v: f32) -> f32 {
    // v^(1/2.4) = v^(1/3) · v^(1/12)
    let c = cbrt(v.max(0.0));
    if v <= 0.0031308 { v * 12.92 } else { 1.055 * c * sqrt(sqrt(c)) - 0.055 }
}

pub(crate) fn cbrt(v: f32) -> f32 {
    if v <= 0.0 {
        return 0.0;
    }
    // A third of the exponent, near enough for a few rounds of Newton.
    let mut x = f32::from_bits(v.to_bits() / 3 + 0x2A51_4067);
    for _ in 0..4 {
        x -= (x * x * x - v) / (3.0 * x * x);
    }
    x
}

fn luminance(c: u32) -> f32 {
    let l = |s: u32| linear((c >> s & 0xFF) as f32 / 255.0);
    0.2126 * l(16) + 0.7152 * l(8) + 0.0722 * l(0)
}

/// How light a colour is to the eye, from 0 to 100.
fn tone(c: u32) -> f32 {
    let y = luminance(c);
    if y > 0.008_856 { 116.0 * cbrt(y) - 16.0 } else { y * 903.3 }
}

/// The same hue, this light.
fn toned(c: u32, to: f32) -> u32 {
    if to <= 0.0 {
        return 0;
    }
    if to >= 100.0 {
        return 0xFF_FFFF;
    }
    let (_, a, b) = oklab(c);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..16 {
        let mid = (lo + hi) / 2.0;
        if tone(shown(mid, a, b)) < to { lo = mid } else { hi = mid }
    }
    shown(hi, a, b)
}

/// Oklab: how light, then two axes of colour.
fn oklab(c: u32) -> (f32, f32, f32) {
    let v = |s: u32| linear((c >> s & 0xFF) as f32 / 255.0);
    let (r, g, b) = (v(16), v(8), v(0));
    let l = cbrt(0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_995 * b);
    let m = cbrt(0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b);
    let s = cbrt(0.088_302_46 * r + 0.281_718_84 * g + 0.629_978_7 * b);
    let light = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
    (light, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s)
}

fn contrast(a: u32, b: u32) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `c` made lighter or darker until it can be read on `under` (4.5 to 1), keeping its hue as the eye sees it (Oklch).
pub fn readable(c: u32, under: u32) -> u32 {
    if contrast(c, under) >= 4.5 {
        return c;
    }
    let (light, a, b) = oklab(c);
    let up = luminance(under) < 0.179;
    let (mut lo, mut hi) = if up { (light, 1.0) } else { (0.0, light) };
    let mut best = if up { 0xFF_FFFF } else { 0 };
    for _ in 0..20 {
        let mid = (lo + hi) / 2.0;
        let q = shown(mid, a, b);
        if contrast(q, under) >= 4.5 {
            best = q;
            if up { hi = mid } else { lo = mid }
        } else if up {
            lo = mid
        } else {
            hi = mid
        }
    }
    best
}

/// Oklab to sRGB, paler when the screen cannot show so strong a colour.
fn shown(light: f32, a: f32, b: f32) -> u32 {
    let rgb = |k: f32| {
        let (a, b) = (a * k, b * k);
        let cube = |v: f32| v * v * v;
        let l = cube(light + 0.396_337_78 * a + 0.215_803_76 * b);
        let m = cube(light - 0.105_561_346 * a - 0.063_854_17 * b);
        let s = cube(light - 0.089_484_18 * a - 1.291_485_5 * b);
        [4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s, -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s, -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s]
    };
    let fits = |c: &[f32; 3]| c.iter().all(|v| (-1e-5..=1.00001).contains(v));
    let mut c = rgb(1.0);
    if !fits(&c) {
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..20 {
            let mid = (lo + hi) / 2.0;
            if fits(&rgb(mid)) { lo = mid } else { hi = mid }
        }
        c = rgb(lo);
    }
    c.iter().fold(0, |o, v| o << 8 | (encoded(v.clamp(0.0, 1.0)).clamp(0.0, 1.0) * 255.0 + 0.5) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stark_colours() {
        let (p, s) = (TOKYO_NIGHT_MOON.derive(), TOKYO_NIGHT_MOON.derive().stark(false));
        assert!(contrast(s.on_surface, s.surface) > contrast(p.on_surface, p.surface));
        assert!((tone(s.outline_variant) - 80.0).abs() < 1.5 && tone(s.surface) < 1.0, "{:06x} {:06x}", s.outline_variant, s.surface);
        assert!((tone(0x77_7777) - 50.0).abs() < 1.0 && toned(0x123456, 0.0) == 0);
        assert_eq!(p.chosen(S::NoteInk), Some(p.outline_variant));
        assert_eq!((p.chosen(S::CapFill), p.chosen(S::PillOn), p.chosen(S::PillUsed), p.chosen(S::BarInk)), (Some(p.surface_container), Some(p.primary), Some(p.secondary), None));
    }

    #[test]
    fn colours_that_follow() {
        let p = TOKYO_NIGHT_MOON.derive();
        assert_eq!(p.secondary_container, 0x563b55);
        assert!(contrast(p.on_secondary_container, p.secondary_container) >= 4.5);
        for v in 0..=255 {
            assert_eq!((encoded(linear(v as f32 / 255.0)) * 255.0 + 0.5) as i32, v);
        }
    }
}
