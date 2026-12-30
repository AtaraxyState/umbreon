//! The colours taken from a wallpaper: the same pixels, the same sums and the same choices as Noctalia, so that a picture
//! gives the same colours here and there.
use crate::style::Palette;
use crate::theme::SCHEMES;
use crate::theme::hue::{self, Hct, Kind, bytes, joined};
use alloc::vec::Vec;
use libm::{cbrt, cos, fabs, pow, round, sin, sqrt};

/// A picture is looked at in this size, whatever its shape.
pub const SIDE: usize = 112;

/// Which pixels make one, and how much of each.
struct Part {
    from: usize,
    to: usize,
    share: Vec<f32>,
}

/// `soft`: each pixel fades into the next ones, as Google's schemes want; else they are plain averages.
fn parts(size: usize, soft: bool) -> Vec<Part> {
    (0..SIDE)
        .map(|n| {
            if soft {
                let k = size as f32 / SIDE as f32;
                let wide = k.max(1.0);
                let mid = (n as f32 + 0.5) * k;
                let from = (crate::num::floor(mid - wide) as i32).clamp(0, size as i32 - 1) as usize;
                let to = (crate::num::ceil(mid + wide) as i32).max(from as i32 + 1).min(size as i32) as usize;
                let mut share: Vec<f32> = (from..to).map(|i| (1.0 - ((i as f32 - (mid - 0.5)) / wide).abs()).max(0.0)).collect();
                let sum: f32 = share.iter().sum();
                share.iter_mut().for_each(|s| *s /= sum);
                Part { from, to, share }
            } else {
                let k = SIDE as f64 / size as f64;
                let half = ((1.0 / k + 1e-12).max(1.0) * 0.5).max(0.5);
                let mid = (n as f64 + 0.5) / k + 1e-12;
                let from = (mid - half + 0.5).max(0.0) as usize;
                let to = ((mid + half + 0.5).min(size as f64) as usize).max(from);
                Part { from, to, share: alloc::vec![1.0 / (to - from) as f32; to - from] }
            }
        })
        .collect()
}

/// A picture made that small as it is read, row after row: it is never there as a whole.
pub struct Shrink {
    across: Vec<Part>,
    down: Vec<Part>,
    /// The rows being summed.
    sums: Vec<Vec<f32>>,
    out: Vec<u32>,
    /// How many rows came, and the first one of those to make that is not done.
    y: usize,
    next: usize,
}

impl Shrink {
    pub fn new(w: usize, h: usize, scheme: &str) -> Shrink {
        let soft = kind(scheme).is_some();
        Shrink { across: parts(w, soft), down: parts(h, soft), sums: (0..SIDE).map(|_| Vec::new()).collect(), out: alloc::vec![0; SIDE * SIDE], y: 0, next: 0 }
    }

    pub fn row(&mut self, px: &[u32]) {
        for n in self.next..SIDE {
            let p = &self.down[n];
            if p.from > self.y {
                break;
            }
            if self.y < p.to {
                let k = p.share[self.y - p.from];
                let s = &mut self.sums[n];
                s.resize(px.len() * 3, 0.0);
                for (s, p) in s.chunks_exact_mut(3).zip(px) {
                    s[0] += (p >> 16 & 0xFF) as f32 * k;
                    s[1] += (p >> 8 & 0xFF) as f32 * k;
                    s[2] += (p & 0xFF) as f32 * k;
                }
            }
            if self.y + 1 >= p.to {
                let s = core::mem::take(&mut self.sums[n]);
                for (a, o) in self.across.iter().zip(&mut self.out[n * SIDE..]) {
                    let mut c = [0.0f32; 3];
                    for (s, k) in s.chunks_exact(3).skip(a.from).zip(&a.share) {
                        (c[0], c[1], c[2]) = (c[0] + s[0] * k, c[1] + s[1] * k, c[2] + s[2] * k);
                    }
                    *o = joined(c.map(|v| (v.clamp(0.0, 255.0) + 0.5) as u32));
                }
                self.next = self.next.max(n + 1);
            }
        }
        self.y += 1;
    }

    pub fn done(self) -> Vec<u32> {
        self.out
    }
}

/// Google's way for this name. None: Noctalia's own.
fn kind(scheme: &str) -> Option<Kind> {
    Some(match scheme {
        "m3-tonal-spot" => Kind::TonalSpot,
        "m3-fruit-salad" => Kind::FruitSalad,
        "m3-rainbow" => Kind::Rainbow,
        "m3-monochrome" => Kind::Monochrome,
        s if SCHEMES[5..].iter().any(|k| k.0 == s) => return None,
        _ => Kind::Content,
    })
}

/// The colours for a picture `Shrink` has made small for the same scheme.
pub fn palette(px: &[u32], scheme: &str, light: bool) -> Palette {
    Palette::from_all(match kind(scheme) {
        Some(k) => hue::roles(px, k, !light),
        None => roles(&main(px, scheme), scheme, !light),
    })
}

// ---- hue, saturation, lightness ----

type Hsl = (f64, f64, f64);

fn hsl(c: u32) -> Hsl {
    let [r, g, b] = bytes(c).map(|v| v as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (d, l) = (max - min, (max + min) / 2.0);
    if d == 0.0 {
        return (0.0, 0.0, l);
    }
    let h = if max == r {
        let t = (g - b) / d;
        if t < 0.0 { t + 6.0 } else { t }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (60.0 * h, if l != 0.0 && l != 1.0 { d / (1.0 - fabs(2.0 * l - 1.0)) } else { 0.0 }, l)
}

fn rgb(h: f64, s: f64, l: f64) -> u32 {
    let byte = |v: f64| round(v * 255.0).clamp(0.0, 255.0) as u32;
    if s == 0.0 {
        return joined([byte(l); 3]);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let h = h / 360.0;
    joined([h + 1.0 / 3.0, h, h - 1.0 / 3.0].map(|t| {
        let t = if t < 0.0 { t + 1.0 } else { t };
        let t = if t > 1.0 { t - 1.0 } else { t };
        byte(if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 1.0 / 2.0 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        })
    }))
}

fn turn(c: u32, by: f64) -> u32 {
    let (h, s, l) = hsl(c);
    rgb(if h + by >= 360.0 { h + by - 360.0 } else { h + by }, s, l)
}

fn apart(a: f64, b: f64) -> f64 {
    let d = fabs(a - b);
    d.min(360.0 - d)
}

// ---- what is read on what ----

fn linear(c: u32) -> f64 {
    let n = c as f64 / 255.0;
    if n <= 0.04045 { n / 12.92 } else { pow((n + 0.055) / 1.055, 2.4) }
}

fn luminance(c: u32) -> f64 {
    let [r, g, b] = bytes(c).map(linear);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: u32, b: u32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Lightness, chroma, hue.
type Lch = (f64, f64, f64);

fn lch(c: u32) -> Lch {
    let [r, g, b] = bytes(c).map(linear);
    let l = cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    let m = cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    let s = cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    let x = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let y = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    (0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s, libm::hypot(x, y), libm::atan2(y, x))
}

fn light((l, c, h): Lch) -> [f64; 3] {
    let (a, b) = (c * cos(h), c * sin(h));
    let cube = |v: f64| v * v * v;
    let x = cube(l + 0.3963377774 * a + 0.2158037573 * b);
    let y = cube(l - 0.1055613458 * a - 0.0638541728 * b);
    let z = cube(l - 0.0894841775 * a - 1.2914855480 * b);
    [4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z, -1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z, -0.0041960863 * x - 0.7034186147 * y + 1.7076147010 * z]
}

/// With as much of its chroma as a screen can show.
fn shown((l, c, h): Lch) -> u32 {
    let fits = |v: &[f64; 3]| v.iter().all(|v| (-1e-7..=1.0 + 1e-7).contains(v));
    let mut best = light((l, c, h));
    if !fits(&best) {
        best = light((l, 0.0, h));
        let (mut low, mut high) = (0.0, c);
        for _ in 0..20 {
            let c = (low + high) / 2.0;
            let v = light((l, c, h));
            if fits(&v) {
                (low, best) = (c, v);
            } else {
                high = c;
            }
        }
    }
    joined(best.map(|v| {
        let v = if v <= 0.0031308 { v * 12.92 } else { 1.055 * pow(v, 1.0 / 2.4) - 0.055 };
        round(v.clamp(0.0, 1.0) * 255.0) as u32
    }))
}

/// The same colour, as much lighter or darker as it takes to be read. `lighter`: which way, if it matters.
fn read(c: u32, under: u32, wanted: f64, lighter: Option<bool>) -> u32 {
    if contrast(c, under) >= wanted {
        return c;
    }
    let (l, chroma, hue) = lch(c);
    let up = lighter.unwrap_or(luminance(under) < 0.179);
    let end = |up: bool| shown((if up { 1.0 } else { 0.0 }, chroma, hue));
    let mut best = end(up);
    let far = contrast(best, under);
    if far < wanted {
        let other = end(!up);
        return if contrast(other, under) > far { other } else { best };
    }
    let (mut low, mut high) = if up { (l, 1.0) } else { (0.0, l) };
    for _ in 0..20 {
        let l = (low + high) / 2.0;
        let c = shown((l, chroma, hue));
        let ok = contrast(c, under) >= wanted;
        if ok {
            best = c;
        }
        *(if ok == up { &mut high } else { &mut low }) = l;
    }
    best
}

// ---- the main colours ----

#[derive(Clone, Copy, Default)]
struct Lab(f64, f64, f64);

const WHITE: [f64; 3] = [95.047, 100.0, 108.883];

impl Lab {
    fn of(c: u32) -> Lab {
        let [r, g, b] = bytes(c).map(linear);
        let f = |v: f64, w: f64| {
            let t = v * 100.0 / w;
            if t > 0.008856 { cbrt(t) } else { (903.3 * t + 16.0) / 116.0 }
        };
        let x = f(0.4124564 * r + 0.3575761 * g + 0.1804375 * b, WHITE[0]);
        let y = f(0.2126729 * r + 0.7151522 * g + 0.0721750 * b, WHITE[1]);
        let z = f(0.0193339 * r + 0.1191920 * g + 0.9503041 * b, WHITE[2]);
        Lab(116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z))
    }

    fn colour(self) -> u32 {
        let y = (self.0 + 16.0) / 116.0;
        let f = |t: f64, w: f64| w * if t > 0.206893 { t * t * t } else { (116.0 * t - 16.0) / 903.3 } / 100.0;
        let (x, y, z) = (f(self.1 / 500.0 + y, WHITE[0]), f(y, WHITE[1]), f(y - self.2 / 200.0, WHITE[2]));
        let v = [3.2404542 * x - 1.5371385 * y - 0.4985314 * z, -0.9692660 * x + 1.8760108 * y + 0.0415560 * z, 0.0556434 * x - 0.2040259 * y + 1.0572252 * z];
        joined(v.map(|v| {
            let v = v.clamp(0.0, 1.0);
            round(if v <= 0.0031308 { v * 12.92 } else { 1.055 * pow(v, 1.0 / 2.4) - 0.055 } * 255.0) as u32
        }))
    }

    fn far(self, o: Lab) -> f64 {
        let (a, b, c) = (self.0 - o.0, self.1 - o.1, self.2 - o.2);
        sqrt(a * a + b * b + c * c)
    }
}

/// `k` heaps of colours that look alike, the largest first: how many are in it, their middle, and the one closest to that.
fn heaps(px: &[u32], k: usize) -> Vec<(f64, u32, u32)> {
    let labs: Vec<Lab> = px.iter().map(|c| Lab::of(*c)).collect();
    let mut order: Vec<usize> = (0..px.len()).collect();
    order.sort_by(|a, b| labs[*a].0.total_cmp(&labs[*b].0));
    let mut mid: Vec<Lab> = (0..k).map(|i| labs[order[i * (px.len() / k)]]).collect();
    let mut mine = alloc::vec![0; px.len()];
    for _ in 0..10 {
        let mut sums = alloc::vec![(Lab::default(), 0.0); k];
        for (l, mine) in labs.iter().zip(&mut mine) {
            let mut least = f64::INFINITY;
            for (i, m) in mid.iter().enumerate() {
                let d = l.far(*m);
                if d < least {
                    (least, *mine) = (d, i);
                }
            }
            let (s, n) = &mut sums[*mine];
            *s = Lab(s.0 + l.0, s.1 + l.1, s.2 + l.2);
            *n += 1.0;
        }
        for (m, (s, n)) in mid.iter_mut().zip(sums).filter(|s| s.1.1 > 0.0) {
            *m = Lab(s.0 / n, s.1 / n, s.2 / n);
        }
    }
    let mut out: Vec<(f64, u32, u32, f64)> = mid.iter().map(|m| (0.0, m.colour(), 0, f64::INFINITY)).collect();
    for ((c, l), m) in px.iter().zip(&labs).zip(&mine) {
        let (o, d) = (&mut out[*m], l.far(mid[*m]));
        o.0 += 1.0;
        if d < o.3 {
            (o.2, o.3) = (*c, d);
        }
    }
    let mut v: Vec<(f64, u32, u32)> = out.into_iter().filter(|o| o.0 > 0.0).map(|o| (o.0, o.1, o.2)).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v
}

/// Best first. Those that are as good keep their order.
fn ranked(mut v: Vec<(f64, u32)>) -> Vec<u32> {
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.into_iter().map(|c| c.1).collect()
}

fn vivid(v: Vec<(f64, u32)>) -> Vec<u32> {
    ranked(
        v.into_iter()
            .map(|(n, c)| {
                let h = Hct::of(c);
                let t = h.tone;
                let dull = if t < 20.0 { (20.0 - t) * 2.0 } else if t > 80.0 { (t - 80.0) * 1.5 } else if t < 40.0 { (40.0 - t) * 0.5 } else if t > 60.0 { (t - 60.0) * 0.3 } else { 0.0 };
                let sick = if h.hue > 80.0 && h.hue < 110.0 { 5.0 } else { 0.0 };
                ((h.chroma - dull - sick) * pow(n, 0.3), c)
            })
            .collect(),
    )
}

/// Reds, oranges, yellows, greens, blues, purples: where each begins, and its middle.
const FAMILIES: [(f64, f64); 6] = [(330.0, 0.0), (30.0, 45.0), (60.0, 82.5), (105.0, 147.5), (190.0, 230.0), (270.0, 300.0)];

/// By family of hues. `odd`: rather one that is far from what there is most of.
fn by_family(v: Vec<(f64, u32)>, odd: bool) -> Vec<u32> {
    struct Family {
        middle: f64,
        total: f64,
        /// How many, which, its chroma.
        all: Vec<(f64, u32, f64)>,
    }
    let mut families: Vec<Family> = Vec::new();
    for (n, c) in &v {
        let h = Hct::of(*c);
        if h.chroma < 10.0 {
            continue;
        }
        let middle = if h.hue >= 330.0 || h.hue < 30.0 { 0.0 } else { FAMILIES[1..].iter().rev().find(|f| h.hue >= f.0).map_or(0.0, |f| f.1) };
        let i = families.iter().position(|f| f.middle == middle).unwrap_or_else(|| {
            // Where the table of the original puts it, which decides between families as large as each other.
            families.insert(0, Family { middle, total: 0.0, all: Vec::new() });
            0
        });
        families[i].total += n;
        families[i].all.push((*n, *c, h.chroma));
    }
    if families.is_empty() {
        return ranked(v);
    }
    families.sort_by(|a, b| b.total.total_cmp(&a.total));
    let most = |f: &Family| f.all.iter().map(|e| (e.0, e.2, e.1)).collect::<Vec<_>>();
    let mut out: Vec<(f64, u32)> = Vec::new();
    // Those of a family by one thing, then by the other.
    let mut put = |mut all: Vec<(f64, f64, u32)>, base: f64| {
        all.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.total_cmp(&a.1)));
        out.extend(all.iter().map(|e| (base + e.0 * 1000.0 + e.1, e.2)));
    };
    if !odd {
        let n = families.len();
        families.iter().enumerate().for_each(|(i, f)| put(most(f), (n - i) as f64 * 1_000_000.0));
        return ranked(out);
    }
    let main = families[0].middle;
    let enough = families.iter().map(|f| f.total).sum::<f64>() * 0.02;
    let rest = families.split_off(1);
    let (mut far, close): (Vec<Family>, Vec<Family>) = rest.into_iter().partition(|f| apart(main, f.middle) >= 45.0 && f.total >= enough);
    let worth = |f: &Family| apart(main, f.middle) * f.all.iter().fold(0.0, |m: f64, e| m.max(e.2));
    far.sort_by(|a, b| worth(b).total_cmp(&worth(a)));
    let n = far.len();
    far.iter().enumerate().for_each(|(i, f)| put(f.all.iter().map(|e| (e.2, e.0, e.1)).collect(), (n - i) as f64 * 1_000_000.0));
    families.iter().chain(&close).for_each(|f| put(most(f), 0.0));
    ranked(out)
}

/// Five colours for a picture, the one that matters most first.
fn main(px: &[u32], scheme: &str) -> Vec<u32> {
    let some: Vec<u32> = px.iter().step_by(16).copied().collect();
    let mut v = if scheme == "vibrant" {
        let kept: Vec<u32> = some.iter().copied().filter(|c| Hct::of(*c).chroma >= 5.0).collect();
        vivid(heaps(if kept.len() >= 40 { &kept } else { &some }, 20).into_iter().map(|h| (h.0, h.1)).collect())
    } else {
        let muted = scheme == "muted";
        let v = heaps(&some, if muted { 24 } else { 48 }).into_iter().map(|h| (h.0, h.2)).collect();
        if muted { ranked(v) } else { by_family(v, scheme == "dysfunctional") }
    };
    while v.len() < 5 {
        v.push(turn(v[0], v.len() as f64 * 60.0));
    }
    v.truncate(5);
    v
}

// ---- which colour each role has ----

/// What sets the schemes apart.
struct Style {
    /// The least and the most saturation of the three accents.
    accents: [(f64, f64); 3],
    /// Of the surface, what is on it, the low container and the container.
    surfaces: [f64; 4],
    /// Of the text and the lesser text.
    texts: (f64, f64),
    /// Of what is read on an accent.
    on: f64,
}

const NONE: f64 = f64::NEG_INFINITY;
const ALL: f64 = f64::INFINITY;

/// Every role, in the order of `Palette::all`.
fn roles(v: &[u32], scheme: &str, dark: bool) -> [u32; 20] {
    let (soft, muted) = (scheme == "soft", scheme == "muted");
    let mode = |d: f64, l: f64| if dark { d } else { l };
    let first = v[0];
    let (h, s, _) = hsl(first);
    let (mut second, mut third) = if muted { (turn(first, 15.0), turn(first, 30.0)) } else { (turn(first, 30.0), turn(first, 60.0)) };
    if !muted {
        let hue = |c: u32| hsl(c).0;
        if apart(h, hue(v[1])) > 30.0 {
            second = v[1];
        }
        if apart(h, hue(v[2])) > 30.0 && apart(hue(second), hue(v[2])) > 30.0 {
            third = v[2];
        }
    }
    let red = |c: &&u32| {
        let (h, s, l) = hsl(**c);
        (h <= 30.0 || h >= 330.0) && s > 0.4 && l > 0.3 && l < 0.7
    };
    let error = v.iter().find(red).copied().unwrap_or(0xFD4663);

    // A surface takes its hue from the first colour; that of a cyan is drawn to blue.
    let cyan = !soft && !muted && dark && (160.0..=200.0).contains(&h);
    let base = if cyan { h + 10.0 } else { h };
    let cap: f64 = if base < 60.0 || base > 300.0 { 0.35 } else if base < 120.0 { 0.50 } else { 0.90 };
    let k = if muted {
        Style { accents: [(NONE, 0.15), (NONE, 0.12), (NONE, 0.10)], surfaces: [0.08; 4], texts: (0.03, 0.03), on: mode(0.10, 0.05) }
    } else if soft {
        Style { accents: [(0.30, 0.55), (0.24, 0.45), (0.20, 0.40)], surfaces: [0.16, 0.18, 0.14, 0.16], texts: (0.04, 0.05), on: mode(0.12, 0.08) }
    } else {
        let surfaces = if dark { [cap, cap.min(0.80), 0.85, 0.70] } else { [0.90, 0.80, 0.85, 0.80] };
        Style { accents: [(0.7, ALL), (0.6, ALL), (0.5, ALL)], surfaces, texts: (0.05, 0.05), on: mode(0.20, 0.1) }
    };
    let under = if muted && dark {
        rgb(h, 0.08, 0.5)
    } else if soft {
        rgb(h, s.min(0.22), 0.5)
    } else if muted || !dark {
        first
    } else {
        rgb(base, s.min(cap), 0.5)
    };
    let at = |most: f64, l: f64| {
        let (h, s, _) = hsl(under);
        rgb(h, s.min(most), l)
    };
    let lights = if dark { [0.12, 0.16, 0.14, 0.16] } else { [0.90, 0.78, 0.88, 0.86] };
    let [surface, variant, low, container]: [u32; 4] = core::array::from_fn(|i| at(k.surfaces[i], lights[i]));

    let on = rgb(h, k.on, mode(0.12, 0.98));
    let tones = if dark { [(0.65, ALL), (0.60, ALL), (0.60, ALL)] } else { [(0.25, 0.45), (0.22, 0.40), (0.20, 0.35)] };
    let of: [[u32; 4]; 3] = core::array::from_fn(|i| {
        let c = [first, second, third][i];
        let ((ch, cs, cl), (least, most), (darkest, lightest)) = (hsl(c), k.accents[i], tones[i]);
        // Muted ones may be as dark as they are.
        let darkest = if muted && !dark { NONE } else { darkest };
        let accent = rgb(ch, cs.max(least).min(most), cl.max(darkest).min(lightest));
        let (ah, a, al) = hsl(accent);
        let much = match (soft, muted, dark) {
            (true, _, true) => (a + 0.08).min(0.60),
            (true, _, false) => (a - 0.10).max(0.18),
            (_, true, true) => (a + 0.05).min(0.15),
            (_, true, false) => (a - 0.05).max(0.05),
            (_, _, true) => a + 0.15 * (1.0 - a),
            (_, _, false) => (a - 0.20).max(0.30),
        };
        let holder = rgb(ah, much, if dark { (al - 0.35).max(0.15) } else { (al + 0.35).min(0.85) });
        let text = if muted { 0.05 } else if soft && i == 0 { 0.20 } else if soft { cs.min(0.20) } else { cs };
        [accent, read(on, accent, 4.5, None), holder, read(rgb(ch, text, mode(0.90, 0.15)), holder, 4.5, Some(dark))]
    });
    let line = if muted {
        rgb(h, 0.05, mode(0.40, 0.75))
    } else if soft {
        rgb(h, mode(0.12, 0.10), mode(0.40, 0.75))
    } else if dark {
        rgb(h, s.min(0.10), 0.40)
    } else {
        rgb(h, (s * 0.3).max(0.20), 0.75)
    };
    let [a, b, c] = of;
    [
        a[0],
        a[1],
        a[2],
        a[3],
        b[0],
        b[1],
        b[2],
        b[3],
        c[0],
        c[1],
        error,
        read(on, error, 4.5, None),
        surface,
        read(rgb(h, k.texts.0, mode(0.95, 0.10)), surface, 4.5, None),
        read(rgb(h, k.texts.1, mode(0.70, 0.35)), variant, 4.5, None),
        low,
        container,
        read(line, surface, 3.0, None),
        c[2],
        c[3],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;

    /// What `noctalia theme` answers for the same picture.
    #[test]
    fn as_noctalia() {
        let px: Vec<u32> = (0..200u32)
            .flat_map(|y| (0..300u32).map(move |x| joined(if x / 60 % 2 == 1 { [40 + x * 2 / 5, 60 + y / 2, 200 - x / 3] } else { [220 - y / 2, 90 + x / 4, 30 + y / 3] })))
            .collect();
        for (scheme, light, want) in [
            ("m3-content", false, "ffb595 571e00 e86c2b 391100 ffb595 51230b 703b21 f1a786 d6ca4c 363100 ffb4ab 690005 1c110c f4ded5 dfc0b4 251914 291d18 584239 baae32 464100"),
            ("m3-tonal-spot", true, "8e4d2e ffffff ffdbcc 713619 77574a ffffff ffdbcc 5d4034 665f30 ffffff ba1a1a ffffff fff8f6 231a16 52443d fff1ec fceae4 d8c2ba eee4a9 4e471b"),
            ("m3-monochrome", false, "ffffff 1b1b1b d4d4d4 000000 c6c6c6 1b1b1b 474747 e2e2e2 e2e2e2 1b1b1b ffb4ab 690005 131313 e2e2e2 c6c6c6 1b1b1b 1f1f1f 474747 919191 000000"),
            ("vibrant", false, "e59167 251d18 863a13 f8e0d3 e1c951 251d18 706010 f8f2d3 b1e151 251d18 d35f24 201814 291b14 f3f2f2 b6b1af 302017 37241b 73665e 507010 ebf8d3"),
            ("faithful", true, "c38f22 313131 e6d5b2 41300c 94ad1f 3a3939 d4dfa0 37410c 43971b 1e1e1e fd4663 262525 f7ecd4 1b1a18 5e5b55 f6e8cb f4e4c3 8f8877 a5d88c 1d410c"),
            ("soft", false, "d7b775 22201b 7b5d1f ebe7e0 b7c76b 22201b 56621e e9ebe0 8ac270 22201b fd4663 22201b 23201a f3f2f2 b6b4af 29261f 2f2b22 726a5a 355e21 e4ebe0"),
            ("dysfunctional", true, "3122c3 f9f9fa b7b2e6 181538 7129a3 f9f9fa c4a6d9 291538 862d7e f9f9fa fd4663 262526 dcdaf1 18181b 45454d d5d2ee cecbec 7d7a92 ca9cc6 381535"),
            ("muted", true, "627984 030303 c7ced1 242728 5a6572 fafafa bbbfc4 242628 505462 fafafa fd4663 252525 e3e6e8 191a1a 525456 dee1e3 d8dcde 818486 aeb0b6 242528"),
        ] {
            let mut s = Shrink::new(300, 200, scheme);
            px.chunks_exact(300).for_each(|r| s.row(r));
            let got: Vec<String> = palette(&s.done(), scheme, light).all().iter().map(|c| alloc::format!("{c:06x}")).collect();
            assert_eq!(got.join(" "), want, "{scheme}");
        }
    }

    /// Whatever the picture, there are colours.
    #[test]
    fn any_picture() {
        for (w, h) in [(1, 1), (3, 500), (113, 1), (64, 64)] {
            for c in [0, 0xFF_FFFF, 0x80_8080, 0xFF_0000] {
                for (scheme, _) in SCHEMES {
                    let mut s = Shrink::new(w, h, scheme);
                    (0..h).for_each(|_| s.row(&alloc::vec![c; w]));
                    let small = s.done();
                    assert!(small.iter().all(|p| *p == c), "{scheme} {w} {h}");
                    for light in [false, true] {
                        let p = palette(&small, scheme, light);
                        assert!(contrast(p.on_surface, p.surface) >= 4.5, "{scheme}");
                    }
                }
            }
        }
    }
}
