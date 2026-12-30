//! What is drawn over a picture: strokes, shapes, words, numbers and blurs, one over the other, and how to go back. The frame
//! that can be put around it too.
//!
//! Places and sizes are in the picture's own measure; a `View` tells where that is among the pixels drawn upon.
//! After Noctalia's annotation editor.
use crate::canvas::*;
use crate::font::{Face, Fonts};
use crate::num::*;
use crate::style::{self, Palette, blend};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub type P = (f32, f32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Move,
    Brush,
    Highlighter,
    Line,
    Arrow,
    Rectangle,
    Circle,
    Text,
    Number,
    Blur,
    Eraser,
    Crop,
}

impl Tool {
    /// With its name and how thick it is at first; text: how high, numbers: how wide their circle.
    pub const ALL: [(Tool, &'static str, f32); 12] = [
        (Tool::Move, "move", 6.0),
        (Tool::Brush, "brush", 6.0),
        (Tool::Highlighter, "highlighter", 24.0),
        (Tool::Line, "line", 6.0),
        (Tool::Arrow, "arrow", 6.0),
        (Tool::Rectangle, "rectangle", 6.0),
        (Tool::Circle, "circle", 6.0),
        (Tool::Text, "text", 24.0),
        (Tool::Number, "numbering", 32.0),
        (Tool::Blur, "blur", 32.0),
        (Tool::Eraser, "eraser", 28.0),
        (Tool::Crop, "crop", 6.0),
    ];

    pub fn n(self) -> usize {
        self as usize
    }

    /// Two points make it: where the button went down and where it goes up.
    pub fn is_shape(self) -> bool {
        matches!(self, Tool::Line | Tool::Arrow | Tool::Rectangle | Tool::Circle | Tool::Blur)
    }

    pub fn has_size(self) -> bool {
        !matches!(self, Tool::Move | Tool::Crop)
    }

    pub fn has_ink(self) -> bool {
        self.has_size() && !matches!(self, Tool::Eraser | Tool::Blur)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Mark {
    pub tool: Tool,
    pub width: f32,
    pub ink: u32,
    /// How opaque the inside of a rectangle or a circle is.
    pub fill: f32,
    pub points: Vec<P>,
    pub text: String,
}

const HIGHLIGHT: f32 = 0.45;
/// Of the font: from its line to the top and to the bottom, in sizes.
const ASCENT: f32 = 1.069;
const DESCENT: f32 = 0.293;

/// How far text of this size goes above its line, and how high it is.
fn tall(size: f32) -> (f32, f32) {
    let up = ceil(ASCENT * size);
    (up, up + ceil(DESCENT * size))
}

/// Where a place is on the pixels drawn upon: `k` pixels for one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub k: f32,
}

impl View {
    pub fn at(&self, p: P) -> P {
        (self.x + p.0 * self.k, self.y + p.1 * self.k)
    }
    pub fn rect(&self, b: &R) -> R {
        r(self.x + b.x * self.k, self.y + b.y * self.k, b.w * self.k, b.h * self.k)
    }
}

/// The rectangle between two points.
pub fn between(a: P, b: P) -> R {
    r(a.0.min(b.0), a.1.min(b.1), (a.0 - b.0).abs(), (a.1 - b.1).abs())
}

fn to_segment(p: P, a: P, b: P) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let long = dx * dx + dy * dy;
    let t = if long <= 0.0001 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / long).clamp(0.0, 1.0) };
    hypot(p.0 - a.0 - t * dx, p.1 - a.1 - t * dy)
}

/// Whether the way from `a` to `b` goes through `b`ox.
fn crosses(a: P, b: P, q: &R) -> bool {
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (from, way, low, high) in [(a.0, b.0 - a.0, q.x, q.right()), (a.1, b.1 - a.1, q.y, q.bottom())] {
        if way.abs() < 0.0001 {
            if from < low || from > high {
                return false;
            }
        } else {
            let (u, v) = ((low - from) / way, (high - from) / way);
            (t0, t1) = (t0.max(u.min(v)), t1.min(u.max(v)));
        }
    }
    t0 <= t1
}

impl Mark {
    fn ends(&self) -> (P, P) {
        (self.points[0], self.points[self.points.len() - 1])
    }

    /// Everything it covers.
    pub fn bounds(&self, f: &Fonts) -> R {
        let Some(&first) = self.points.first() else { return R::default() };
        let half = self.width / 2.0;
        match self.tool {
            Tool::Number => return r(first.0 - half, first.1 - half, self.width, self.width),
            Tool::Text => {
                let (up, high) = tall(self.width);
                return r(first.0, first.1 - up, f.width(Face::Bold, &self.text, self.width), high);
            }
            _ => {}
        }
        let all = self.points.iter().fold(r(first.0, first.1, 0.0, 0.0), |b, p| b.with(&r(p.0, p.1, 0.0, 0.0)));
        match self.tool {
            Tool::Blur => all,
            Tool::Arrow => all.inset(-half - self.head()),
            // Its ends are square, and may be turned.
            Tool::Highlighter => all.inset(-half * 1.5),
            _ => all.inset(-half),
        }
    }

    /// The caret after a text.
    pub fn caret(&self, f: &Fonts) -> R {
        let b = self.bounds(f);
        r(b.right(), b.y, 2.0, b.h)
    }

    fn head(&self) -> f32 {
        (self.width * 3.0).max(12.0)
    }

    /// Whether something `far` wide on each side, going from `a` to `b`, touches it.
    pub fn touched(&self, f: &Fonts, a: P, b: P, far: f32) -> bool {
        if self.points.is_empty() {
            return false;
        }
        let reach = far + self.width / 2.0;
        let (s, e) = self.ends();
        match self.tool {
            Tool::Text => !self.text.is_empty() && crosses(a, b, &self.bounds(f).inset(-far)),
            Tool::Blur => crosses(a, b, &between(s, e)),
            Tool::Line | Tool::Arrow => to_segment(s, a, b) <= reach || to_segment(e, a, b) <= reach || to_segment(a, s, e) <= reach || to_segment(b, s, e) <= reach,
            Tool::Rectangle => {
                let q = between(s, e);
                let c = [(q.x, q.y), (q.right(), q.y), (q.right(), q.bottom()), (q.x, q.bottom())];
                [a, b].iter().any(|p| self.fill > 0.0 && q.has(p.0, p.1) || (0..4).any(|n| to_segment(*p, c[n], c[(n + 1) % 4]) <= reach))
            }
            Tool::Circle => {
                let q = between(s, e);
                let (rx, ry) = ((q.w / 2.0).max(0.0001), (q.h / 2.0).max(0.0001));
                [a, b].iter().any(|p| {
                    let out = (hypot((p.0 - q.cx()) / rx, (p.1 - q.cy()) / ry) - 1.0) * rx.min(ry);
                    out.abs() <= reach || self.fill > 0.0 && out < 0.0
                })
            }
            // Between two points of a stroke as well: a quick one leaves them far apart.
            _ => (0..self.points.len()).any(|n| {
                let (p, q) = (self.points[n], self.points[(n + 1).min(self.points.len() - 1)]);
                to_segment(p, a, b) <= reach || to_segment(a, p, q) <= reach || to_segment(b, p, q) <= reach
            }),
        }
    }
}

/// The nearest of the eight directions, as far away.
pub fn straight(a: P, b: P) -> P {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let long = hypot(dx, dy);
    let half = core::f32::consts::FRAC_1_SQRT_2;
    let ways = [(1.0, 0.0), (half, half), (0.0, 1.0), (-half, half)];
    let along = |w: &P| w.0 * dx + w.1 * dy;
    let best = ways.iter().fold(ways[0], |b, w| if along(w).abs() > along(&b).abs() { *w } else { b });
    let long = if along(&best) < 0.0 { -long } else { long };
    (a.0 + best.0 * long, a.1 + best.1 * long)
}

/// As wide as high.
pub fn square(a: P, b: P) -> P {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let side = dx.abs().max(dy.abs());
    (a.0 + if dx < 0.0 { -side } else { side }, a.1 + if dy < 0.0 { -side } else { side })
}

/// Leaves out the points of a stroke that are nearly on the way from the one before to the one after.
pub fn simplify(v: &mut Vec<P>) {
    const FAR: f32 = 0.75;
    let mut at = 1;
    for n in 2..v.len() {
        let (a, c, b) = (v[at - 1], v[at], v[n]);
        let (sx, sy) = (b.0 - a.0, b.1 - a.1);
        let long = hypot(sx, sy);
        let ahead = (c.0 - a.0) * (b.0 - c.0) + (c.1 - a.1) * (b.1 - c.1) >= 0.0;
        if !(long > 0.0001 && ahead && (sx * (a.1 - c.1) - (a.0 - c.0) * sy).abs() / long <= FAR) {
            at += 1;
        }
        v[at] = b;
    }
    if v.len() > 2 {
        v.truncate(at + 1);
    }
}

/// The picture under the marks, with `k` of its pixels for one: blurs show what is there.
pub struct Under<'a> {
    pub p: &'a Picture,
    pub k: f32,
}

pub fn draw(c: &mut Canvas, f: &mut Fonts, m: &Mark, v: View, under: &Under) {
    if m.points.is_empty() {
        return;
    }
    let half = m.width / 2.0 * v.k;
    let (s, e) = m.ends();
    match m.tool {
        Tool::Move | Tool::Eraser | Tool::Crop => {}
        Tool::Text => {
            let p = v.at(s);
            c.text(f, Face::Bold, m.width * v.k, &m.text, p.0, p.1, m.ink, 1.0);
        }
        Tool::Number => {
            let p = v.at(s);
            c.strokes(&[Seg::round(p, p, half)], m.ink, 1.0);
            let size = m.width * 0.6;
            let (wide, (up, high)) = (ceil(f.width(Face::Bold, &m.text, size)), tall(size));
            // A little less than a half: whole pixels are taken from the top.
            c.text(f, Face::Bold, size * v.k, &m.text, p.0 - wide / 2.0 * v.k, p.1 + (up - high / 2.0 - 0.01) * v.k, style::on(m.ink), 1.0);
        }
        Tool::Blur => blur(c, &between(s, e), m.width, v, under),
        Tool::Highlighter if m.points.len() == 1 => {
            c.fill(v.rect(&r(s.0 - m.width / 4.0, s.1 - m.width / 2.0, m.width / 2.0, m.width)), 0.0, m.ink, HIGHLIGHT);
        }
        Tool::Highlighter => {
            let last = m.points.len() - 2;
            let mut segs: Vec<Seg> = Vec::with_capacity(2 * last + 1);
            for n in 0..=last {
                let (a, b) = (v.at(m.points[n]), v.at(m.points[n + 1]));
                segs.push(Seg { a, b, r: half, cut: Some((if n == 0 { half } else { 0.0 }, if n == last { half } else { 0.0 })) });
                if n < last {
                    segs.push(Seg::round(b, b, half));
                }
            }
            c.strokes(&segs, m.ink, HIGHLIGHT);
        }
        Tool::Line => c.strokes(&[Seg::round(v.at(s), v.at(e), half)], m.ink, 1.0),
        Tool::Arrow => {
            let long = hypot(e.0 - s.0, e.1 - s.1);
            // Without a length it points to the right.
            let (dx, dy) = if long > 0.0001 { ((e.0 - s.0) / long, (e.1 - s.1) / long) } else { (1.0, 0.0) };
            let (cos, sin, head) = (0.866_025_4, 0.5, m.head());
            let side = |sin: f32| (e.0 - head * (dx * cos - dy * sin), e.1 - head * (dy * cos + dx * sin));
            let line = |a: P, b: P| Seg::round(v.at(a), v.at(b), half);
            c.strokes(&[line(s, e), line(e, side(-sin)), line(e, side(sin))], m.ink, 1.0);
        }
        Tool::Rectangle => {
            let q = v.rect(&between(s, e));
            if m.fill > 0.0 {
                c.fill(q, 0.0, m.ink, m.fill);
            }
            let at = [(q.x, q.y), (q.right(), q.y), (q.right(), q.bottom()), (q.x, q.bottom())];
            let segs: [Seg; 4] = core::array::from_fn(|n| Seg::round(at[n], at[(n + 1) % 4], half));
            c.strokes(&segs, m.ink, 1.0);
        }
        Tool::Circle => {
            let q = v.rect(&between(s, e));
            if m.fill > 0.0 {
                c.oval(q, m.ink, m.fill);
            }
            // Enough sides for no one to see them.
            let n = (ceil(sqrt(q.w.max(q.h) + 2.0 * half) * 5.0) as usize).clamp(16, 400);
            let at = |i: usize| {
                let a = (i % n) as f32 / n as f32 * 2.0 * core::f32::consts::PI;
                (q.cx() + cos(a) * q.w / 2.0, q.cy() + sin(a) * q.h / 2.0)
            };
            let segs: Vec<Seg> = (0..n).map(|i| Seg::round(at(i), at(i + 1), half)).collect();
            c.strokes(&segs, m.ink, 1.0);
        }
        Tool::Brush => c.strokes(&curve(&m.points, v, half), m.ink, 1.0),
    }
}

/// A smooth line that passes between the points, starting at the first and ending at the last.
fn curve(p: &[P], v: View, half: f32) -> Vec<Seg> {
    let at = |n: usize| v.at(p[n]);
    match p.len() {
        1 => return Vec::from([Seg::round(at(0), at(0), half)]),
        2 => return Vec::from([Seg::round(at(0), at(1), half)]),
        _ => {}
    }
    let (mut out, mut from) = (Vec::new(), at(0));
    let mut bend = |from: &mut P, by: P, to: P| {
        // As many pieces as it takes to be within a tenth of a pixel.
        let away = hypot(from.0 - 2.0 * by.0 + to.0, from.1 - 2.0 * by.1 + to.1);
        let n = (ceil(sqrt(away * 2.5)) as usize).clamp(1, 64);
        let (a, mut last) = (*from, *from);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let (x, y, z) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
            let next = (a.0 * x + by.0 * y + to.0 * z, a.1 * x + by.1 * y + to.1 * z);
            out.push(Seg::round(last, next, half));
            last = next;
        }
        *from = to;
    };
    for n in 1..p.len() - 1 {
        let (a, b) = (at(n), at(n + 1));
        bend(&mut from, a, ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0));
    }
    let end = at(p.len() - 1);
    bend(&mut from, end, end);
    out
}

// ---- blurs ----

fn blur(c: &mut Canvas, part: &R, width: f32, v: View, under: &Under) {
    let shown = v.rect(part);
    if shown.is_empty() {
        return;
    }
    // In the picture's pixels.
    let q = r(part.x * under.k, part.y * under.k, part.w * under.k, part.h * under.k).whole();
    let (small, step) = blurred(under.p, (q.x as i32, q.y as i32, q.w as i32, q.h as i32), width * under.k.max(0.01));
    let k = v.k / under.k;
    let old = c.clip;
    c.clip = old.both(&shown);
    let step = step as f32;
    c.stretched(&small, r(v.x + q.x * k, v.y + q.y * k, small.w as f32 * step * k, small.h as f32 * step * k), 0.0);
    c.clip = old;
}

/// One pass over lines of numbers next to each other (`step`), each becoming the mean of those `rad` around it.
fn pass(from: &[u32], to: &mut [u32], (lines, long): (usize, usize), (next, step): (usize, usize), rad: usize) {
    let share = 0xFFFF_FFFFu64 / (2 * rad as u64 + 1) + 1;
    for line in 0..lines {
        let at = |n: isize| from[line * next + n.clamp(0, long as isize - 1) as usize * step];
        let mut sum = [0u32; 4];
        let part = |c: u32, k: usize| c >> (8 * k) & 0xFF;
        for n in -(rad as isize)..=rad as isize {
            (0..4).for_each(|k| sum[k] += part(at(n), k));
        }
        for n in 0..long as isize {
            to[line * next + n as usize * step] = (0..4).fold(0, |c, k| c | ((sum[k] as u64 * share >> 32) as u32) << (8 * k));
            let (new, old) = (at(n + rad as isize + 1), at(n - rad as isize));
            (0..4).for_each(|k| sum[k] = sum[k] + part(new, k) - part(old, k));
        }
    }
}

/// How far each of three passes looks, together nearly a bell of this deviation.
fn passes(sigma: f32) -> [usize; 3] {
    let v = 12.0 * sigma * sigma;
    let low = floor(sqrt(v / 3.0 + 1.0)) as i32;
    let low = (if low % 2 == 0 { low - 1 } else { low }).max(1);
    let l = low as f32;
    let short = (round((v - 3.0 * l * l - 12.0 * l - 9.0) / (-4.0 * l - 4.0)) as i32).clamp(0, 3);
    core::array::from_fn(|n| ((if (n as i32) < short { low } else { low + 2 }) - 1) as usize / 2)
}

/// A part of the picture, blurred, with one pixel for `step`. What is around that part counts too.
fn blurred(p: &Picture, (x, y, w, h): (i32, i32, i32, i32), strength: f32) -> (Picture, i32) {
    const MOST: i32 = 16;
    let sigma = (strength / 3.0).max(0.8);
    // A blur has no details: fewer pixels do, and a large one costs no more than a small one.
    let mut step = ((sigma / 2.0) as i32).clamp(1, MOST).min((w.min(h) / 8).max(1));
    while step < MOST && w as i64 * h as i64 / (step * step) as i64 > 256 * 256 {
        step += 1;
    }
    let (sw, sh) = (((w + step - 1) / step).max(1), ((h + step - 1) / step).max(1));
    let rads = passes((sigma / step as f32).max(0.8));
    let pad = rads.iter().sum::<usize>() as i32;
    let (ww, wh) = ((sw + 2 * pad) as usize, (sh + 2 * pad) as usize);
    let get = |x: i32, y: i32| p.px[(y.clamp(0, p.h - 1) * p.w + x.clamp(0, p.w - 1)) as usize];
    let (near, far) = (step / 4, step * 3 / 4);
    let mut a = Vec::with_capacity(ww * wh);
    for j in 0..wh as i32 {
        for i in 0..ww as i32 {
            let (bx, by) = (x + (i - pad) * step, y + (j - pad) * step);
            let four = [get(bx + near, by + near), get(bx + far, by + near), get(bx + near, by + far), get(bx + far, by + far)];
            a.push((0..4).fold(0, |c, k| c | (four.iter().map(|q| q >> (8 * k) & 0xFF).sum::<u32>() / 4) << (8 * k)));
        }
    }
    let mut b = Vec::new();
    b.resize(a.len(), 0);
    for rad in rads {
        pass(&a, &mut b, (wh, ww), (ww, 1), rad);
        pass(&b, &mut a, (ww, wh), (1, ww), rad);
    }
    let pad = pad as usize;
    let px = (0..sh as usize).flat_map(|j| &a[(j + pad) * ww + pad..][..sw as usize]).copied().collect();
    (Picture { w: sw, h: sh, px }, step)
}

// ---- all of them ----

/// How many steps back are kept.
const BACK: usize = 50;

#[derive(Default)]
pub struct Sheaf {
    pub marks: Vec<Mark>,
    before: Vec<Vec<Mark>>,
    after: Vec<Vec<Mark>>,
    /// What is kept of the picture, if not all. Not something one goes back from.
    pub crop: Option<R>,
    /// The last mark, or whatever is being done, is not finished.
    pub open: bool,
}

impl Sheaf {
    pub fn begin(&mut self) {
        self.before.push(self.marks.clone());
        if self.before.len() > BACK {
            self.before.remove(0);
        }
        self.after.clear();
        self.open = true;
    }

    /// As if it had not begun.
    pub fn drop(&mut self) {
        self.open = false;
        if let Some(m) = self.before.pop() {
            self.marks = m;
        }
    }

    pub fn end(&mut self) {
        self.open = false;
    }

    /// The one being made.
    pub fn active(&mut self) -> Option<&mut Mark> {
        if self.open { self.marks.last_mut() } else { None }
    }

    pub fn can_undo(&self) -> bool {
        !self.before.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.after.is_empty()
    }

    /// One step back, or forward again. Gives what there was.
    pub fn turn(&mut self, back: bool) -> Option<Vec<Mark>> {
        let (from, to) = if back { (&mut self.before, &mut self.after) } else { (&mut self.after, &mut self.before) };
        let had = core::mem::replace(&mut self.marks, from.pop()?);
        to.push(had.clone());
        Some(had)
    }

    /// The one on top there.
    pub fn at(&self, f: &Fonts, p: P, far: f32) -> Option<usize> {
        self.marks.iter().rposition(|m| m.touched(f, p, p, far))
    }

    /// Takes away all that the way from `a` to `b` touches, and gives it.
    pub fn erase(&mut self, f: &Fonts, a: P, b: P, far: f32) -> Vec<Mark> {
        let gone: Vec<Mark> = self.marks.extract_if(.., |m| m.touched(f, a, b, far)).collect();
        if !gone.is_empty() {
            self.count();
        }
        gone
    }

    pub fn numbers(&self) -> usize {
        self.marks.iter().filter(|m| m.tool == Tool::Number).count()
    }

    /// Numbers follow each other again.
    pub fn count(&mut self) {
        self.marks.iter_mut().filter(|m| m.tool == Tool::Number).enumerate().for_each(|(n, m)| m.text = format!("{}", n + 1));
    }
}

// ---- what goes around ----

/// A frame around the picture: its corners round, a shadow under it, colours behind. Lengths are in its pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Backdrop {
    pub on: bool,
    pub gradient: bool,
    /// Which of `GRADIENTS`.
    pub colours: usize,
    /// In degrees: 90 goes to the right, 180 down.
    pub angle: i32,
    pub pad: i32,
    pub round: i32,
    pub shadow: bool,
    pub soft: i32,
    /// Of 100.
    pub dark: i32,
    pub dx: i32,
    pub dy: i32,
}

impl Default for Backdrop {
    fn default() -> Backdrop {
        Backdrop { on: false, gradient: true, colours: 0, angle: 135, pad: 64, round: 12, shadow: true, soft: 40, dark: 50, dx: 16, dy: 16 }
    }
}

/// The first four are the theme's.
pub const GRADIENTS: [&str; 9] = ["Theme", "Theme accent", "Theme soft", "Theme subtle", "Graphite", "Paper", "Sky", "Mint", "Sunset"];

pub fn gradient(n: usize, p: &Palette) -> (u32, u32) {
    match n {
        1 => (p.primary, p.secondary),
        2 => (p.primary_container, blend(p.surface, p.tertiary, 0.3)),
        3 => (p.surface_container, style::raised(p.surface_container, style::on(p.surface) != 0)),
        4 => (0x23_2526, 0x41_4345),
        5 => (0xE0_E0E0, 0xFA_FAFA),
        6 => (0x2F_80ED, 0x56_CCF2),
        7 => (0x00_B09B, 0x96_C93D),
        8 => (0xFF_7E5F, 0xFE_B47B),
        _ => (p.primary, p.tertiary),
    }
}

/// The shadow at one number for `step` pixels.
struct Fog {
    w: usize,
    h: usize,
    step: f32,
    v: Vec<f32>,
}

impl Fog {
    fn new(w: f32, h: f32, b: &R, rad: f32, soft: f32) -> Fog {
        let step = (soft / 8.0).clamp(1.0, 8.0);
        let (gw, gh) = (ceil(w / step) as usize, ceil(h / step) as usize);
        let (small, rad) = (r(b.x / step, b.y / step, b.w / step, b.h / step), [rad / step; 4]);
        let mut v = Vec::with_capacity(gw * gh);
        for y in 0..gh {
            v.extend((0..gw).map(|x| (0.5 - distance(x as f32 + 0.5, y as f32 + 0.5, &small, &rad)).clamp(0.0, 1.0)));
        }
        let sigma = soft / step / 2.0;
        if sigma >= 0.5 {
            let mut other = Vec::new();
            other.resize(v.len(), 0.0);
            for rad in passes(sigma).into_iter().filter(|r| *r > 0) {
                Fog::pass(&v, &mut other, (gh, gw), (gw, 1), rad);
                Fog::pass(&other, &mut v, (gw, gh), (1, gw), rad);
            }
        }
        Fog { w: gw, h: gh, step, v }
    }

    /// Nothing beyond the edges.
    fn pass(from: &[f32], to: &mut [f32], (lines, long): (usize, usize), (next, step): (usize, usize), rad: usize) {
        let share = 1.0 / (2 * rad + 1) as f32;
        for line in 0..lines {
            let at = |n: isize| if n < 0 || n >= long as isize { 0.0 } else { from[line * next + n as usize * step] };
            let mut sum = (0..=rad as isize).map(at).sum::<f32>();
            for n in 0..long as isize {
                to[line * next + n as usize * step] = sum * share;
                sum += at(n + rad as isize + 1) - at(n - rad as isize);
            }
        }
    }

    fn at(&self, x: f32, y: f32) -> f32 {
        let (x, y) = ((x / self.step - 0.5).clamp(0.0, (self.w - 1) as f32), (y / self.step - 0.5).clamp(0.0, (self.h - 1) as f32));
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x - i as f32, y - j as f32);
        let get = |i: usize, j: usize| self.v[j.min(self.h - 1) * self.w + i.min(self.w - 1)];
        let row = |j: usize| get(i, j) * (1.0 - fx) + get(i + 1, j) * fx;
        row(j) * (1.0 - fy) + row(j + 1) * fy
    }
}

/// Steps too small to be seen, so that wide gradients have no stripes.
const DITHER: [[f32; 4]; 4] = [[0.0, 8.0, 2.0, 10.0], [12.0, 4.0, 14.0, 6.0], [3.0, 11.0, 1.0, 9.0], [15.0, 7.0, 13.0, 5.0]];

/// What goes around a picture of `w` by `h`, one pixel for `step` of its own, with the picture in it if given. Without it, what
/// it would hide is left empty.
pub fn framed(inside: Option<&Picture>, w: i32, h: i32, b: &Backdrop, (from, to): (u32, u32), step: f32) -> Picture {
    let pad = b.pad.max(0) as f32;
    let (fw, fh) = (w as f32 + 2.0 * pad, h as f32 + 2.0 * pad);
    let body = r(pad, pad, w as f32, h as f32);
    let rad = (b.round.max(0) as f32).min(body.w.min(body.h) / 2.0);
    let fog = (b.shadow && b.dark > 0).then(|| Fog::new(fw, fh, &r(body.x + b.dx as f32, body.y + b.dy as f32, body.w, body.h), rad, b.soft.max(0) as f32));
    let angle = b.angle as f32 * core::f32::consts::PI / 180.0;
    let (ax, ay) = (sin(angle), -cos(angle));
    let extent = (ax.abs() * fw + ay.abs() * fh).max(1.0);
    let part = |c: u32, k: u32| (c >> (8 * k) & 0xFF) as f32;
    let (ow, oh) = (ceil(fw / step) as i32, ceil(fh / step) as i32);
    let mut px = Vec::with_capacity(ow as usize * oh as usize);
    for y in 0..oh {
        for x in 0..ow {
            let (cx, cy) = ((x as f32 + 0.5) * step, (y as f32 + 0.5) * step);
            let cover = (0.5 - distance(cx, cy, &body, &[rad; 4]) / step).clamp(0.0, 1.0);
            let own = inside.filter(|_| cover > 0.0).map(|p| p.px[((cy as i32 - b.pad.max(0)).clamp(0, h - 1) * w + (cx as i32 - b.pad.max(0)).clamp(0, w - 1)) as usize]);
            if cover >= 1.0 && own.is_none_or(|c| c >> 24 == 255) {
                px.push(own.unwrap_or(0));
                continue;
            }
            // Colours multiplied by the alpha, from the back to the front.
            let (mut c, mut a) = ([0.0f32; 3], 0.0f32);
            if b.gradient {
                let t = (((cx - fw / 2.0) * ax + (cy - fh / 2.0) * ay) / extent + 0.5).clamp(0.0, 1.0);
                let grain = (DITHER[y as usize & 3][x as usize & 3] + 0.5) / 16.0 - 0.5;
                c = core::array::from_fn(|k| part(from, k as u32) + (part(to, k as u32) - part(from, k as u32)) * t + grain);
                a = 1.0;
            }
            if let Some(f) = &fog {
                let s = f.at(cx, cy) * b.dark as f32 / 100.0;
                c.iter_mut().for_each(|v| *v *= 1.0 - s);
                a = s + a * (1.0 - s);
            }
            if let Some(o) = own {
                let k = cover * (o >> 24) as f32 / 255.0;
                (0..3).for_each(|n| c[n] = part(o, n as u32) * cover + c[n] * (1.0 - k));
                a = k + a * (1.0 - k);
            }
            let byte = |v: f32| (v + 0.5).clamp(0.0, 255.0) as u32;
            px.push(byte(a * 255.0) << 24 | byte(c[2]) << 16 | byte(c[1]) << 8 | byte(c[0]));
        }
    }
    Picture { w: ow, h: oh, px }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(tool: Tool, width: f32, points: &[P]) -> Mark {
        Mark { tool, width, ink: 0xF53347, fill: 0.0, points: points.to_vec(), text: String::new() }
    }

    fn drawn(m: &Mark, k: f32) -> Vec<u32> {
        let base = Picture { w: 200, h: 100, px: (0..20_000).map(|n| if (n / 5) % 2 == 0 { 0xFFFF_FFFF } else { 0xFF00_0000 }).collect() };
        let (mut px, mut f) = (alloc::vec![0; 20_000], Fonts::new());
        draw(&mut Canvas::new(&mut px, 200, 100), &mut f, m, View { x: 0.0, y: 0.0, k }, &Under { p: &base, k });
        px
    }

    /// Every tool, some more than once.
    fn all() -> Vec<Mark> {
        let mut v = Vec::from([
            mark(Tool::Brush, 6.0, &[(20.0, 20.0)]),
            mark(Tool::Brush, 6.0, &[(20.0, 20.0), (60.0, 80.0), (100.0, 10.0), (180.0, 90.0)]),
            mark(Tool::Highlighter, 24.0, &[(50.0, 50.0)]),
            mark(Tool::Highlighter, 24.0, &[(40.0, 30.0), (100.0, 70.0), (150.0, 40.0)]),
            mark(Tool::Line, 1.0, &[(10.0, 10.0), (190.0, 90.0)]),
            mark(Tool::Arrow, 6.0, &[(40.0, 50.0), (150.0, 40.0)]),
            mark(Tool::Rectangle, 6.0, &[(150.0, 80.0), (30.0, 20.0)]),
            mark(Tool::Circle, 6.0, &[(30.0, 20.0), (150.0, 80.0)]),
            mark(Tool::Blur, 32.0, &[(30.0, 20.0), (150.0, 80.0)]),
            mark(Tool::Number, 32.0, &[(60.0, 50.0)]),
            mark(Tool::Text, 24.0, &[(30.0, 60.0)]),
        ]);
        v[9].text = "3".into();
        v[10].text = "Bonjour".into();
        let mut full = v[7].clone();
        full.fill = 0.3;
        v.push(full);
        v
    }

    #[test]
    fn nothing_is_drawn_outside_the_bounds() {
        let f = Fonts::new();
        for m in all() {
            let b = m.bounds(&f).inset(-2.0);
            let px = drawn(&m, 1.0);
            assert!(px.iter().any(|p| *p != 0), "{:?} draws nothing", m.tool);
            for (n, p) in px.iter().enumerate().filter(|(_, p)| **p != 0) {
                let (x, y) = ((n % 200) as f32 + 0.5, (n / 200) as f32 + 0.5);
                assert!(b.has(x, y), "{:?} drew {p:x} at {x}, {y}, outside {b:?}", m.tool);
            }
        }
    }

    #[test]
    fn drawing_a_part_gives_the_same_pixels() {
        let base = Picture { w: 200, h: 100, px: alloc::vec![0xFF80_4020; 20_000] };
        for m in all() {
            let whole = drawn(&m, 1.0);
            if m.tool == Tool::Blur {
                continue;
            }
            let (mut px, mut f) = (alloc::vec![0; 20_000], Fonts::new());
            for part in [r(0.0, 0.0, 70.0, 45.0), r(70.0, 0.0, 130.0, 45.0), r(0.0, 45.0, 200.0, 55.0)] {
                let mut c = Canvas::new(&mut px, 200, 100);
                c.clip = part;
                draw(&mut c, &mut f, &m, View { x: 0.0, y: 0.0, k: 1.0 }, &Under { p: &base, k: 1.0 });
            }
            assert!(whole == px, "{:?} is not the same in parts", m.tool);
        }
    }

    #[test]
    fn a_stroke_is_one_colour_even_where_it_crosses_itself() {
        let px = drawn(&mark(Tool::Highlighter, 20.0, &[(30.0, 30.0), (150.0, 30.0), (150.0, 60.0), (30.0, 25.0)]), 1.0);
        let most = px.iter().map(|p| p >> 24).max().unwrap();
        assert_eq!(most, 115);
        let line = drawn(&mark(Tool::Line, 6.0, &[(20.0, 50.0), (180.0, 50.0)]), 1.0);
        assert_eq!((line[46 * 200 + 100], line[47 * 200 + 100], line[52 * 200 + 100], line[53 * 200 + 100]), (0, 0xFFF5_3347, 0xFFF5_3347, 0));
    }

    #[test]
    fn a_blur_hides_what_is_there() {
        let px = drawn(&mark(Tool::Blur, 32.0, &[(30.0, 20.0), (150.0, 80.0)]), 1.0);
        for (x, y) in [(30, 20), (90, 50), (149, 79)] {
            let c = px[y * 200 + x];
            assert!(c >> 24 == 255 && (0x68..0x98).contains(&(c & 0xFF)), "{c:x} at {x}, {y}");
        }
        assert_eq!(px[19 * 200 + 90], 0);
    }

    #[test]
    fn one_can_go_back_and_forth() {
        let mut s = Sheaf::default();
        for n in 0..60 {
            s.begin();
            s.marks.push(mark(Tool::Number, 32.0, &[(n as f32, 0.0)]));
            s.count();
            s.end();
        }
        assert_eq!((s.marks.len(), s.marks[59].text.as_str()), (60, "60"));
        let mut steps = 0;
        while s.turn(true).is_some() {
            steps += 1;
        }
        assert_eq!((steps, s.marks.len()), (50, 10));
        assert!(!s.can_undo() && s.can_redo());
        s.turn(false);
        assert_eq!(s.marks.len(), 11);
        s.begin();
        s.marks.clear();
        s.drop();
        assert_eq!(s.marks.len(), 11);
        assert!(!s.can_redo(), "something new was done since");
    }

    #[test]
    fn the_eraser_takes_what_it_touches() {
        let f = Fonts::new();
        let mut s = Sheaf { marks: all(), ..Sheaf::default() };
        // From the outside into the rectangle: only its edge is there.
        let gone = s.erase(&f, (30.0, 90.0), (30.0, 90.0), 2.0);
        assert!(gone.is_empty(), "{gone:?}");
        let mut one = Sheaf { marks: Vec::from([mark(Tool::Rectangle, 6.0, &[(30.0, 20.0), (150.0, 80.0)]), mark(Tool::Brush, 4.0, &[(0.0, 0.0), (190.0, 0.0)])]), ..Sheaf::default() };
        assert!(one.erase(&f, (90.0, 50.0), (90.0, 50.0), 5.0).is_empty());
        assert_eq!(one.at(&f, (100.0, 1.0), 2.0), Some(1), "between two points of a quick stroke");
        assert_eq!(one.erase(&f, (90.0, 50.0), (31.0, 50.0), 5.0).len(), 1);
        assert_eq!(one.marks.len(), 1);
    }

    #[test]
    fn shift_makes_things_straight() {
        let near = |a: P, b: P| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
        assert!(near(straight((0.0, 0.0), (10.0, 1.0)), (101.0f32.sqrt(), 0.0)));
        assert!(near(straight((0.0, 0.0), (-10.0, -9.0)), (-(181.0f32 / 2.0).sqrt(), -(181.0f32 / 2.0).sqrt())));
        assert!(near(straight((5.0, 5.0), (5.0, 5.0)), (5.0, 5.0)));
        assert_eq!(square((10.0, 10.0), (30.0, 5.0)), (30.0, -10.0));
        let mut v = Vec::from([(0.0, 0.0), (5.0, 0.1), (10.0, 0.0), (10.0, 10.0), (10.2, 20.0)]);
        simplify(&mut v);
        assert_eq!(v, [(0.0, 0.0), (10.0, 0.0), (10.2, 20.0)]);
    }

    #[test]
    fn the_frame_leaves_the_picture_as_it_is() {
        let p = Picture { w: 90, h: 60, px: (0..5400).map(|n| 0xFF00_0000 | n * 977 & 0xFF_FFFF).collect() };
        let b = Backdrop { on: true, pad: 20, round: 8, soft: 10, dx: 4, dy: 4, ..Backdrop::default() };
        let o = framed(Some(&p), p.w, p.h, &b, (0xFF_0000, 0x00_00FF), 1.0);
        assert_eq!((o.w, o.h), (130, 100));
        assert_eq!(o.px[50 * 130 + 60], p.px[30 * 90 + 40]);
        assert!(o.px.iter().all(|c| c >> 24 == 255));
        let red = |x: usize, y: usize| (o.px[y * 130 + x] >> 16 & 0xFF, o.px[y * 130 + x] & 0xFF);
        assert!(red(0, 0).0 > 240 && red(129, 99).1 > 240, "{:?} {:?}", red(0, 0), red(129, 99));
        // Nothing behind: only the shadow, and the corners are empty.
        let bare = framed(Some(&p), p.w, p.h, &Backdrop { gradient: false, ..b }, (0, 0), 1.0);
        assert_eq!(bare.px[0], 0);
        assert!(bare.px[82 * 130 + 60] >> 24 > 40 && bare.px[82 * 130 + 60] & 0xFF_FFFF == 0);
    }
}
