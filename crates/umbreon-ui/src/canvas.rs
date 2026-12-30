//! Shapes, shadows, pictures and text on a block of pixels: 0xAARRGGBB, colours already multiplied by the alpha.
use crate::font::{Face, Fonts};
use crate::num::*;
use crate::style;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}

impl R {
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn inset(&self, d: f32) -> R {
        r(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    /// What holds both.
    pub fn with(&self, o: &R) -> R {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        r(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    /// The whole pixels it touches.
    pub fn whole(&self) -> R {
        let (x, y) = (floor(self.x), floor(self.y));
        r(x, y, ceil(self.right()) - x, ceil(self.bottom()) - y)
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
    /// The least that holds both.
    pub fn or(&self, o: &R) -> R {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        r(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
    /// What they have in common.
    pub fn both(&self, o: &R) -> R {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (w, h) = (self.right().min(o.right()) - x, self.bottom().min(o.bottom()) - y);
        // Nothing at all: between two pixels, it would still touch one once rounded.
        if w <= 0.0 || h <= 0.0 { R::default() } else { r(x, y, w, h) }
    }
}

/// Those that touch as one: each pixel once, or nearly.
pub fn joined(mut v: Vec<R>) -> Vec<R> {
    let mut n = 0;
    while n < v.len() {
        let met = (n + 1..v.len()).find(|m| !v[n].both(&v[*m]).is_empty());
        match met {
            Some(m) => {
                let o = v.swap_remove(m);
                v[n] = v[n].with(&o);
                n = 0;
            }
            None => n += 1,
        }
    }
    v
}

/// A picture, colours multiplied by the alpha.
#[derive(Clone)]
pub struct Picture {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

pub struct Canvas<'a> {
    pub px: &'a mut [u32],
    pub w: i32,
    pub h: i32,
    /// Nothing is drawn outside.
    pub clip: R,
    /// Everything drawn is this much there.
    pub alpha: f32,
}

/// `k` of 0..=256.
fn scale(c: u32, k: u32) -> u32 {
    let (a, b) = ((c & 0x00FF_00FF) * k + 0x0080_0080 >> 8, (c >> 8 & 0x00FF_00FF) * k + 0x0080_0080);
    a & 0x00FF_00FF | b & 0xFF00_FF00
}

pub(crate) fn over(under: &mut u32, c: u32) {
    *under = match c >> 24 {
        0 => return,
        255 => c,
        a => c.wrapping_add(scale(*under, 256 - a - (a >> 7))),
    };
}

/// A piece of a line `r` pixels to each side of its middle, from `a` to `b`. Round at its ends, or cut straight and then this
/// much longer at each.
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub r: f32,
    pub cut: Option<(f32, f32)>,
}

impl Seg {
    pub fn round(a: (f32, f32), b: (f32, f32), r: f32) -> Seg {
        Seg { a, b, r, cut: None }
    }

    fn reach(&self) -> f32 {
        // A straight end sticks out sideways as much as lengthwise.
        self.r + self.cut.map_or(0.0, |c| c.0.max(c.1)) + 1.0
    }

    fn bounds(&self) -> R {
        let (x, y, d) = (self.a.0.min(self.b.0), self.a.1.min(self.b.1), self.reach());
        r(x - d, y - d, (self.a.0 - self.b.0).abs() + 2.0 * d, (self.a.1 - self.b.1).abs() + 2.0 * d)
    }

    /// The columns it may touch between two heights.
    fn columns(&self, top: f32, bottom: f32) -> (f32, f32) {
        let (d, dy) = (self.reach(), self.b.1 - self.a.1);
        let (mut t0, mut t1) = (0.0f32, 1.0f32);
        if dy.abs() > 0.001 {
            let (p, q) = ((top - d - self.a.1) / dy, (bottom + d - self.a.1) / dy);
            (t0, t1) = (p.min(q).clamp(0.0, 1.0), p.max(q).clamp(0.0, 1.0));
        }
        let x = |t: f32| self.a.0 + (self.b.0 - self.a.0) * t;
        (x(t0).min(x(t1)) - d, x(t0).max(x(t1)) + d)
    }

    /// How far (`x`, `y`) is outside, negative inside.
    fn outside(&self, x: f32, y: f32) -> f32 {
        let (dx, dy, px, py) = (self.b.0 - self.a.0, self.b.1 - self.a.1, x - self.a.0, y - self.a.1);
        let long = dx * dx + dy * dy;
        if let Some((e0, e1)) = self.cut
            && long > 0.0001
        {
            let l = sqrt(long);
            let (along, across) = ((px * dx + py * dy) / l, (px * dy - py * dx) / l);
            return (across.abs() - self.r).max(-along - e0).max(along - l - e1);
        }
        let t = if long > 0.0001 { ((px * dx + py * dy) / long).clamp(0.0, 1.0) } else { 0.0 };
        hypot(px - dx * t, py - dy * t) - self.r
    }
}

/// A colour as the canvas stores it.
pub fn ink(rgb: u32, alpha: f32) -> u32 {
    let a = (alpha.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    if a == 255 { 0xFF00_0000 | rgb } else { scale(rgb & 0xFF_FFFF, a + (a >> 7)) & 0xFF_FFFF | a << 24 }
}

/// Distance to the edge of a rounded rectangle, negative inside. Radii: top left, top right, bottom right, bottom left.
pub fn distance(x: f32, y: f32, b: &R, rad: &[f32; 4]) -> f32 {
    let (cx, cy) = (x - b.cx(), y - b.cy());
    let k = match (cx < 0.0, cy < 0.0) {
        (true, true) => rad[0],
        (false, true) => rad[1],
        (false, false) => rad[2],
        (true, false) => rad[3],
    };
    let (qx, qy) = (cx.abs() - (b.w / 2.0 - k), cy.abs() - (b.h / 2.0 - k));
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    let out = if ox > 0.0 && oy > 0.0 { sqrt(ox * ox + oy * oy) } else { ox + oy };
    out + qx.max(qy).min(0.0) - k
}

impl<'a> Canvas<'a> {
    pub fn new(px: &'a mut [u32], w: i32, h: i32) -> Canvas<'a> {
        Canvas { px, w, h, clip: r(0.0, 0.0, w as f32, h as f32), alpha: 1.0 }
    }

    /// Calls `paint` for each pixel of `b` that may be drawn, with the point at its centre.
    pub(crate) fn each(&mut self, b: &R, mut paint: impl FnMut(f32, f32, &mut u32)) {
        let c = b.both(&self.clip);
        for y in floor(c.y) as i32..(ceil(c.bottom()) as i32).min(self.h) {
            let row = (y * self.w) as usize;
            for x in floor(c.x) as i32..(ceil(c.right()) as i32).min(self.w) {
                paint(x as f32 + 0.5, y as f32 + 0.5, &mut self.px[row + x as usize]);
            }
        }
    }

    pub fn clear(&mut self) {
        self.px.fill(0);
    }

    pub fn fill(&mut self, b: R, rad: f32, rgb: u32, alpha: f32) {
        self.corners(b, [rad; 4], rgb, alpha);
    }

    pub fn corners(&mut self, b: R, rad: [f32; 4], rgb: u32, alpha: f32) {
        let alpha = alpha * self.alpha;
        if alpha <= 0.0 || b.w <= 0.0 || b.h <= 0.0 {
            return;
        }
        let most = b.w.min(b.h) / 2.0;
        let rad = rad.map(|v| v.min(most));
        let solid = ink(rgb, alpha);
        let c = b.both(&self.clip);
        let deep = rad.iter().fold(1.0f32, |m, v| m.max(*v));
        for y in floor(c.y) as i32..(ceil(c.bottom()) as i32).min(self.h) {
            let (row, py) = ((y * self.w) as usize, y as f32 + 0.5);
            let round = py < b.y + deep || py > b.bottom() - deep;
            // Between the corners a row is one colour, but for the first and last pixel.
            let edge = if round { deep } else { 1.0 };
            let (x0, x1) = (floor(c.x) as i32, (ceil(c.right()) as i32).min(self.w));
            let (m0, m1) = ((ceil(b.x + edge) as i32).clamp(x0, x1), (floor(b.right() - edge) as i32).clamp(x0, x1));
            let up = (py - b.y + 0.5).min(b.bottom() - py + 0.5).clamp(0.0, 1.0);
            let paint = |x: i32, px: &mut u32| {
                let a = (0.5 - distance(x as f32 + 0.5, py, &b, &rad)).clamp(0.0, 1.0);
                if a > 0.0 {
                    over(px, if a >= 1.0 { solid } else { ink(rgb, alpha * a) });
                }
            };
            if m1 <= m0 {
                for x in x0..x1 {
                    paint(x, &mut self.px[row + x as usize]);
                }
                continue;
            }
            for x in (x0..m0).chain(m1..x1) {
                paint(x, &mut self.px[row + x as usize]);
            }
            let line = &mut self.px[row + m0 as usize..row + m1 as usize];
            let c = if up >= 1.0 { solid } else { ink(rgb, alpha * up) };
            if c >> 24 == 255 {
                line.fill(c);
            } else {
                line.iter_mut().for_each(|p| over(p, c));
            }
        }
    }

    /// The outline only, `width` inwards from the edge.
    pub fn border(&mut self, b: R, rad: f32, width: f32, rgb: u32, alpha: f32) {
        let alpha = alpha * self.alpha;
        let rad = rad.min(b.w.min(b.h) / 2.0);
        let (inner, ri) = (b.inset(width), [(rad - width).max(0.0); 4]);
        let ring = |c: &mut Self, part: R| {
            c.each(&part, |x, y, p| {
                let o = (0.5 - distance(x, y, &b, &[rad; 4])).clamp(0.0, 1.0);
                let i = (0.5 - distance(x, y, &inner, &ri)).clamp(0.0, 1.0);
                let a = o * (1.0 - i) * alpha;
                if a > 0.0 {
                    over(p, ink(rgb, a));
                }
            })
        };
        let t = ceil(rad.max(width)) + 1.0;
        if b.h <= 2.0 * t || b.w <= 2.0 * t {
            return ring(self, b);
        }
        // Its four sides meet between two pixels: none is painted twice.
        let (x0, y0, x1, y1) = (floor(b.x) + t, floor(b.y) + t, ceil(b.right()) - t, ceil(b.bottom()) - t);
        ring(self, r(b.x, b.y, b.w, y0 - b.y));
        ring(self, r(b.x, y1, b.w, b.bottom() - y1));
        ring(self, r(b.x, y0, x0 - b.x, y1 - y0));
        ring(self, r(x1, y0, b.right() - x1, y1 - y0));
    }

    /// A line that fades out at both ends.
    pub fn rule(&mut self, b: R, rgb: u32, alpha: f32) {
        let alpha = alpha * self.alpha;
        let flat = b.w > b.h;
        self.each(&b, |x, y, p| {
            let t = if flat { (x - b.x) / b.w } else { (y - b.y) / b.h };
            over(p, ink(rgb, alpha * (1.0 - (2.0 * t - 1.0).abs())));
        });
    }

    /// A colour over `b` with round corners, more or less opaque from left to right: (place, opacity) from 0 to 1.
    pub fn veil(&mut self, b: R, rad: f32, rgb: u32, stops: &[(f32, f32)]) {
        let alpha = self.alpha;
        self.each(&b, |x, y, p| {
            let t = (x - b.x) / b.w;
            let n = stops.iter().skip(1).position(|s| t <= s.0).unwrap_or(stops.len() - 2);
            let ((t0, a0), (t1, a1)) = (stops[n], stops[n + 1]);
            let a = a0 + (a1 - a0) * ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
            over(p, ink(rgb, a * alpha * (0.5 - distance(x, y, &b, &[rad; 4])).clamp(0.0, 1.0)));
        });
    }

    /// Lines of values from 0 to 1, old ones at the left, the space under them lightly filled. `slid`: how far the last one
    /// has moved in, 0 to 1.
    pub fn graph(&mut self, b: R, series: &[(&[f32], u32)], slid: f32, line: f32, k: f32) {
        // Room above and below for the thickness and for curves that overshoot.
        let pad = ((line * 0.5 + 2.0 * k.recip().min(1.0) + 1.0) / b.h + 0.04).clamp(0.06, 0.18);
        let half = line * 0.5;
        for &(v, rgb) in series.iter().filter(|s| s.0.len() >= 4) {
            let last = v.len() - 1;
            let lead = (v[last] + (v[last] - v[last - 1]) * 0.5).clamp(0.0, 1.0);
            let get = |i: usize| if i > last { lead } else { v[i] };
            let curve = |x: f32| {
                let i = floor(x).max(1.0);
                let (t, i) = (x - i, i as usize);
                let (y0, y1, y2, y3) = (get(i - 1), get(i), get(i + 1), get(i + 2));
                let (m1, m2, t2) = ((y2 - y0) * 0.25, (y3 - y1) * 0.25, t * t);
                let t3 = t2 * t;
                let y = (2.0 * t3 - 3.0 * t2 + 1.0) * y1 + (t3 - 2.0 * t2 + t) * m1 + (3.0 * t2 - 2.0 * t3) * y2 + (t3 - t2) * m2;
                b.y + b.h * (1.0 - pad - (1.0 - 2.0 * pad) * y)
            };
            let step = (v.len() - 3) as f32 / b.w;
            let w = b.w as usize;
            let mut x = 0;
            // Heights around the column: at its middle, and up to 2 pixels away on each side.
            while x < w {
                let mid = 2.0 + slid + (x as f32 + 0.5) * step;
                let near: [f32; 17] = core::array::from_fn(|n| curve((mid + (n as f32 * 0.25 - 2.0) * step).max(1.0)));
                let (top, low) = near.iter().fold((f32::MAX, f32::MIN), |(a, c), &y| (a.min(y), c.max(y)));
                let (floor_, left) = (b.y + b.h * (1.0 - pad), b.x + x as f32);
                // Under the line: denser higher up.
                let column = r(left, floor(near[8]), 1.0, floor_ - floor(near[8]));
                self.each(&column, |_, y, p| {
                    if y > near[8] {
                        over(p, ink(rgb, 0.15 * (floor_ - y) / (b.h * (1.0 - 2.0 * pad))));
                    }
                });
                let q = r(left, floor(top - 2.0), 1.0, ceil(low + 2.0) - floor(top - 2.0));
                self.each(&q, |_, y, p| {
                    let mut best = f32::MAX;
                    for n in 0..16 {
                        let (x0, y0, y1) = (n as f32 * 0.25 - 2.0, near[n] - y, near[n + 1] - y);
                        let d = y1 - y0;
                        let t = (-(x0 * 0.25 + y0 * d) / (0.0625 + d * d)).clamp(0.0, 1.0);
                        let (px, py) = (x0 + 0.25 * t, y0 + d * t);
                        best = best.min(px * px + py * py);
                    }
                    let a = 1.0 - smoothstep(half, half + 1.0, sqrt(best));
                    if a > 0.0 {
                        over(p, ink(rgb, a));
                    }
                });
                x += 1;
            }
        }
    }

    /// Three quarters of a ring, for what takes time. `turn`: how far around it is, 0 to 1.
    pub fn spinner(&mut self, cx: f32, cy: f32, size: f32, turn: f32, rgb: u32) {
        let (rad, thick) = (size / 2.0, (size / 8.0).max(1.5));
        let a = turn * 2.0 * core::f32::consts::PI;
        let (dx, dy) = (cos(a), sin(a));
        self.each(&r(floor(cx - rad), floor(cy - rad), ceil(size) + 1.0, ceil(size) + 1.0), |x, y, p| {
            let (x, y) = (x - cx, y - cy);
            let d = sqrt(x * x + y * y).max(0.001);
            let ring = (thick / 2.0 + 0.5 - (d - rad + thick / 2.0).abs()).clamp(0.0, 1.0);
            // The gap is a quarter wide, around (dx, dy).
            let gap = (((x * dx + y * dy) / d - 0.707) * d + 0.5).clamp(0.0, 1.0);
            over(p, ink(rgb, ring * (1.0 - gap)));
        });
    }

    /// The soft shadow around `b`, not under it.
    pub fn shadow(&mut self, b: R, rad: [f32; 4], k: f32) {
        let dark = style::shade() * self.alpha;
        let (soft, (side, down)) = (style::SHADOW * k, style::fall());
        let fallen = r(b.x + side * k, b.y + down * k, b.w, b.h);
        let mut paint = |part: R| {
            self.each(&part, |x, y, p| {
                let a = 1.0 - smoothstep(-soft, soft, distance(x, y, &fallen, &rad));
                let hole = smoothstep(-0.85, 0.85, distance(x, y, &b, &rad));
                over(p, ink(0, a * hole * dark));
            })
        };
        let t = rad.iter().fold(2.0f32, |m, v| m.max(*v)) + 1.0;
        let out = fallen.inset(-soft);
        paint(r(out.x, out.y, out.w, b.y + t - out.y));
        paint(r(out.x, b.bottom() - t, out.w, out.bottom() - b.bottom() + t));
        paint(r(out.x, b.y + t, b.x + 2.0 - out.x, b.h - 2.0 * t));
        paint(r(b.right() - 2.0, b.y + t, out.right() - b.right() + 2.0, b.h - 2.0 * t));
    }

    /// A picture stretched over `b`, averaged when it shrinks, with round corners.
    pub fn picture(&mut self, i: &Picture, b: R, rad: f32, alpha: f32) {
        let alpha = alpha * self.alpha;
        if i.w <= 0 || i.h <= 0 || b.w <= 0.0 || b.h <= 0.0 {
            return;
        }
        let (sx, sy) = (i.w as f32 / b.w, i.h as f32 / b.h);
        let k = (alpha * 256.0) as u32;
        let exact = sx == 1.0 && sy == 1.0 && floor(b.x) == b.x && floor(b.y) == b.y;
        self.each(&b, |x, y, p| {
            let (u, v) = ((x - b.x) * sx, (y - b.y) * sy);
            let c = if exact { i.px[(v as i32 * i.w + u as i32) as usize] } else { i.at(u, v, sx, sy) };
            let a = if rad > 0.0 { (0.5 - distance(x, y, &b, &[rad; 4])).clamp(0.0, 1.0) } else { 1.0 };
            let k = (k as f32 * a) as u32;
            over(p, if k >= 256 { c } else { scale(c, k) });
        });
    }

    /// Lines, as one shape: where they cross, the colour is not laid twice.
    pub fn strokes(&mut self, segs: &[Seg], rgb: u32, alpha: f32) {
        const ROWS: i32 = 32;
        let Some(first) = segs.first() else { return };
        let all = segs.iter().fold(first.bounds(), |a, s| a.with(&s.bounds())).both(&self.clip).both(&r(0.0, 0.0, self.w as f32, self.h as f32));
        let (x0, x1, y0, y1) = (floor(all.x) as i32, ceil(all.right()) as i32, floor(all.y) as i32, ceil(all.bottom()) as i32);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let (wide, solid) = ((x1 - x0) as usize, ink(rgb, alpha * self.alpha));
        let mut mask = Vec::new();
        mask.resize(wide * ROWS as usize, 0u8);
        let mut top = y0;
        while top < y1 {
            let end = (top + ROWS).min(y1);
            // What was touched of this band.
            let (mut l, mut e) = (x1, x0);
            for s in segs {
                let b = s.bounds();
                if b.bottom() < top as f32 || b.y > end as f32 {
                    continue;
                }
                for y in (floor(b.y) as i32).max(top)..(ceil(b.bottom()) as i32).min(end) {
                    let (from, to) = s.columns(y as f32, y as f32 + 1.0);
                    let (from, to) = ((floor(from) as i32).max(x0), (ceil(to) as i32).min(x1));
                    if to <= from {
                        continue;
                    }
                    (l, e) = (l.min(from), e.max(to));
                    let row = (y - top) as usize * wide;
                    for x in from..to {
                        let m = &mut mask[row + (x - x0) as usize];
                        if *m < 255 {
                            let a = (0.5 - s.outside(x as f32 + 0.5, y as f32 + 0.5)).clamp(0.0, 1.0);
                            *m = (*m).max((a * 255.0 + 0.5) as u8);
                        }
                    }
                }
            }
            for y in top..end {
                let (row, line) = ((y - top) as usize * wide, (y * self.w) as usize);
                for x in l..e {
                    let m = core::mem::take(&mut mask[row + (x - x0) as usize]) as u32;
                    if m > 0 {
                        over(&mut self.px[line + x as usize], if m == 255 { solid } else { scale(solid, m + (m >> 7)) });
                    }
                }
            }
            top = end;
        }
    }

    /// A picture stretched over `b`, each point between its four nearest ones, as a graphics card does it: fast, for what is
    /// drawn over and over.
    pub fn stretched(&mut self, i: &Picture, b: R, rad: f32) {
        use core::arch::x86_64::*;
        let part = b.both(&self.clip).both(&r(0.0, 0.0, self.w as f32, self.h as f32));
        let (x0, x1, y0, y1) = (floor(part.x) as i32, ceil(part.right()) as i32, floor(part.y) as i32, ceil(part.bottom()) as i32);
        if x1 <= x0 || y1 <= y0 || i.w < 1 || i.h < 1 {
            return;
        }
        if i.w == 1 {
            let px = i.px.iter().flat_map(|p| [*p, *p]).collect();
            return self.stretched(&Picture { w: 2, h: i.h, px }, b, rad);
        }
        let (sx, sy) = (i.w as f32 / b.w, i.h as f32 / b.h);
        let exact = sx == 1.0 && sy == 1.0 && floor(b.x) == b.x && floor(b.y) == b.y;
        // For each column: the pixel at its left, and how far it is towards the next, of 256.
        let place = |at: f32, most: i32| {
            let at = at.clamp(0.0, most as f32);
            let n = (at as i32).min(most - 1).max(0);
            (n, ((at - n as f32) * 256.0 + 0.5) as i32)
        };
        let columns: Vec<(i32, i32)> = if exact { Vec::new() } else { (x0..x1).map(|x| place((x as f32 + 0.5 - b.x) * sx - 0.5, i.w - 1)).collect() };
        let deep = ceil(rad) as i32 + 1;
        // The two lines around a place, mixed, for the columns that are read: four numbers for each pixel.
        let (first, last) = match (columns.first(), columns.last()) {
            (Some(a), Some(b)) => (a.0, b.0 + 2),
            _ => (0, 0),
        };
        let mut mixed: Vec<u64> = alloc::vec![0; (last - first) as usize];
        for y in y0..y1 {
            let line = (y * self.w) as usize;
            let round = rad > 0.0 && ((y as f32) < b.y + rad || y as f32 + 1.0 > b.bottom() - rad);
            let row = &mut self.px[line + x0 as usize..line + x1 as usize];
            // Only near the corners is there anything to cut off, else at the very first and last pixels: `whole` has none.
            let (mut l, mut e) = (floor(b.x) as i32 + 1, floor(b.right()) as i32);
            if round {
                (l, e) = (l.max(b.x as i32 + deep), e.min(b.right() as i32 - deep + 1));
            }
            if (y as f32) < b.y || y as f32 + 1.0 > b.bottom() {
                e = l;
            }
            let l = l.clamp(x0, x1);
            let whole = (l - x0) as usize..(e.clamp(l, x1) - x0) as usize;
            let cut = |n: usize, p: &mut u32, c: u32| {
                let a = (0.5 - distance((x0 + n as i32) as f32 + 0.5, y as f32 + 0.5, &b, &[rad; 4])).clamp(0.0, 1.0);
                over(p, scale(c, (a * 256.0) as u32));
            };
            let put = |p: &mut u32, c: u32| if c >> 24 == 255 { *p = c } else { over(p, c) };
            if exact {
                let from = &i.px[((y - b.y as i32) * i.w + x0 - b.x as i32) as usize..][..row.len()];
                for n in (0..whole.start).chain(whole.end..row.len()) {
                    cut(n, &mut row[n], from[n]);
                }
                let (to, from) = (&mut row[whole.clone()], &from[whole]);
                if from.iter().fold(u32::MAX, |a, c| a & c) >> 24 == 255 {
                    to.copy_from_slice(from);
                } else {
                    to.iter_mut().zip(from).for_each(|(p, c)| put(p, *c));
                }
                continue;
            }
            let (v, down) = if i.h == 1 { (0, 0) } else { place((y as f32 + 0.5 - b.y) * sy - 0.5, i.h - 1) };
            let upper = &i.px[(v * i.w + first) as usize..][..mixed.len()];
            let lower = &i.px[((v + 1).min(i.h - 1) * i.w + first) as usize..][..mixed.len()];
            unsafe {
                let (zero, k0, k1) = (_mm_setzero_si128(), _mm_set1_epi16(256 - down as i16), _mm_set1_epi16(down as i16));
                let mix = |a: __m128i, b: __m128i| _mm_srli_epi16(_mm_add_epi16(_mm_mullo_epi16(a, k0), _mm_mullo_epi16(b, k1)), 8);
                let (mut m, mut a, mut o) = (mixed.chunks_exact_mut(4), upper.chunks_exact(4), lower.chunks_exact(4));
                for ((m, a), o) in (&mut m).zip(&mut a).zip(&mut o) {
                    let (a, o) = (_mm_loadu_si128(a.as_ptr().cast()), _mm_loadu_si128(o.as_ptr().cast()));
                    _mm_storeu_si128(m.as_mut_ptr().cast(), mix(_mm_unpacklo_epi8(a, zero), _mm_unpacklo_epi8(o, zero)));
                    _mm_storeu_si128(m.as_mut_ptr().add(2).cast(), mix(_mm_unpackhi_epi8(a, zero), _mm_unpackhi_epi8(o, zero)));
                }
                for ((m, a), o) in m.into_remainder().iter_mut().zip(a.remainder()).zip(o.remainder()) {
                    let one = |c: u32| _mm_unpacklo_epi8(_mm_cvtsi32_si128(c as i32), zero);
                    _mm_storel_epi64((&raw mut *m).cast(), mix(one(*a), one(*o)));
                }
                // 256 - t for the pixel at the left, t for the other.
                let (flip, more) = (_mm_set_epi64x(0, -1), _mm_set_epi16(0, 0, 0, 0, 257, 257, 257, 257));
                let read = |&(u, t): &(i32, i32)| {
                    let k = _mm_add_epi16(_mm_xor_si128(_mm_set1_epi16(t as i16), flip), more);
                    // `u` is at most the last pixel but one: two of them are read.
                    let two = &mixed[(u - first) as usize..][..2];
                    let both = _mm_mullo_epi16(_mm_loadu_si128(two.as_ptr().cast()), k);
                    let sum = _mm_srli_epi16(_mm_add_epi16(both, _mm_srli_si128(both, 8)), 8);
                    _mm_cvtsi128_si32(_mm_packus_epi16(sum, zero)) as u32
                };
                for n in (0..whole.start).chain(whole.end..row.len()) {
                    cut(n, &mut row[n], read(&columns[n]));
                }
                row[whole.clone()].iter_mut().zip(&columns[whole]).for_each(|(p, at)| put(p, read(at)));
            }
        }
    }

    /// One colour turning into another from left to right, with round corners.
    pub fn slope(&mut self, b: R, rad: f32, from: u32, to: u32) {
        let alpha = self.alpha;
        self.each(&b, |x, y, p| {
            let a = (0.5 - distance(x, y, &b, &[rad; 4])).clamp(0.0, 1.0);
            over(p, ink(style::blend(from, to, ((x - b.x) / b.w).clamp(0.0, 1.0)), a * alpha));
        });
    }

    /// An ellipse that fills `b`.
    pub fn oval(&mut self, b: R, rgb: u32, alpha: f32) {
        let (alpha, rx, ry) = (alpha * self.alpha, (b.w / 2.0).max(0.01), (b.h / 2.0).max(0.01));
        let (cx, cy) = (b.cx(), b.cy());
        self.each(&b.inset(-1.0), |x, y, p| {
            let (nx, ny) = ((x - cx) / rx, (y - cy) / ry);
            let (q, g) = (hypot(nx, ny), hypot(nx / rx, ny / ry).max(1e-6));
            let a = if q == 0.0 { 1.0 } else { (0.5 - q * (q - 1.0) / g).clamp(0.0, 1.0) };
            if a > 0.0 {
                over(p, ink(rgb, a * alpha));
            }
        });
    }

    /// Text with its baseline at `y`. Returns the width.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, f: &mut Fonts, face: Face, size: f32, s: &str, x: f32, y: f32, rgb: u32, alpha: f32) -> f32 {
        let mut at = Vec::new();
        let w = f.walk(face, s, size, |c, dx| at.push((c, dx)));
        let (x, y) = (round(x), round(y));
        for (c, dx) in at {
            if let Some(g) = f.shape(face, c, size) {
                self.stamp(g, (x + dx) as i32 + g.x, y as i32 + g.y, rgb, alpha);
            }
        }
        w
    }

    /// An icon with its ink in the middle of (`cx`, `cy`).
    #[allow(clippy::too_many_arguments)]
    pub fn icon(&mut self, f: &mut Fonts, c: char, size: f32, cx: f32, cy: f32, rgb: u32, alpha: f32) {
        if let Some(g) = f.shape(Face::Icon, c, size) {
            let (x, y) = (round(cx - g.ink.0 / 2.0 - 1.0) as i32, round(cy - g.ink.1 / 2.0 - 1.0) as i32);
            self.stamp(g, x + g.x, y + g.y, rgb, alpha);
        }
    }

    pub(crate) fn stamp(&mut self, g: &crate::font::Shape, x: i32, y: i32, rgb: u32, alpha: f32) {
        let alpha = alpha * self.alpha;
        let c = self.clip;
        let (x0, x1) = ((x).max(ceil(c.x) as i32).max(0), (x + g.w).min(floor(c.right()) as i32).min(self.w));
        let (y0, y1) = ((y).max(ceil(c.y) as i32).max(0), (y + g.h).min(floor(c.bottom()) as i32).min(self.h));
        for py in y0..y1 {
            for px in x0..x1 {
                let v = g.cover[((py - y) * g.w + px - x) as usize];
                if v > 0 {
                    over(&mut self.px[(py * self.w + px) as usize], ink(rgb, v as f32 / 255.0 * alpha));
                }
            }
        }
    }
}

impl Picture {
    fn px(&self, x: i32, y: i32) -> u32 {
        self.px[(y.clamp(0, self.h - 1) * self.w + x.clamp(0, self.w - 1)) as usize]
    }

    /// The colour around (`u`, `v`): between the four nearest pixels, or the mean of a `sx` by `sy` block when shrinking.
    fn at(&self, u: f32, v: f32, sx: f32, sy: f32) -> u32 {
        let (bw, bh) = (sx.max(1.0), sy.max(1.0));
        let (x0, y0) = (u - bw / 2.0, v - bh / 2.0);
        let (mut sum, mut total) = ([0.0f32; 4], 0.0);
        for y in floor(y0) as i32..ceil(y0 + bh) as i32 {
            let wy = (y as f32 + 1.0).min(y0 + bh) - (y as f32).max(y0);
            for x in floor(x0) as i32..ceil(x0 + bw) as i32 {
                let w = wy * ((x as f32 + 1.0).min(x0 + bw) - (x as f32).max(x0));
                let c = self.px(x, y);
                (0..4).for_each(|k| sum[k] += (c >> (8 * k) & 0xFF) as f32 * w);
                total += w;
            }
        }
        (0..4).fold(0, |c, k| c | ((sum[k] / total + 0.5) as u32) << (8 * k))
    }
}
