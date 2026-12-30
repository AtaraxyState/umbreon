//! Choosing a part of the screen: the screen as it was, dark except for what is chosen, an edge around that and its size.
//!
//! One `Shade` per monitor. Everything is in the monitor's own pixels.
use crate::canvas::*;
use crate::font::{Face, Fonts};
use crate::num::*;
use crate::prefs::{self, S};
use crate::style::*;
use alloc::format;
use alloc::vec::Vec;
use strip_core::Rect;

/// Between what is chosen and its size, and between that and the edges of the screen.
const GAP: f32 = 8.0;
const MARGIN: f32 = 4.0;
const SIZE: f32 = 14.0;
const PAD: (f32, f32) = (6.0, 4.0);
/// The height of a line of that size.
const LINE: f32 = 21.0;

/// What is left of the light where nothing is chosen, of 256: 65 % darker at first.
fn left() -> u32 {
    round((1.0 - prefs::num(S::ShotDim)) * 256.0) as u32
}

fn dark(c: u32, k: u32) -> u32 {
    let (a, b) = ((c & 0x00FF_00FF) * k >> 8, (c >> 8 & 0x00FF_00FF) * k);
    a & 0x00FF_00FF | b & 0xFF00_FF00 | 0xFF00_0000
}

/// What two points of the desktop hold between them, the monitors given. The pointer never gets past the last pixel of a
/// monitor: there, it means its edge.
pub fn between(a: (i32, i32), b: (i32, i32), mons: &[Rect]) -> Rect {
    let edge = |p: (i32, i32)| {
        let m = mons.iter().find(|m| m.has(p.0, p.1));
        m.map_or(p, |m| (if p.0 == m.r - 1 { m.r } else { p.0 }, if p.1 == m.b - 1 { m.b } else { p.1 }))
    };
    let (a, b) = (edge(a), edge(b));
    Rect::new(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

/// Too small to have been meant.
pub fn is_nothing(r: &Rect) -> bool {
    r.w() < 2 || r.h() < 2
}

fn both(a: &Rect, b: &Rect) -> Option<Rect> {
    let r = Rect::new(a.l.max(b.l), a.t.max(b.t), a.r.min(b.r), a.b.min(b.b));
    (r.w() > 0 && r.h() > 0).then_some(r)
}

/// What is in `a` and not in `b`.
fn without(a: Option<Rect>, b: Option<Rect>, out: &mut Vec<Rect>) {
    let Some(a) = a else { return };
    let Some(b) = b.and_then(|b| both(&a, &b)) else { return out.push(a) };
    let parts = [Rect::new(a.l, a.t, a.r, b.t), Rect::new(a.l, b.b, a.r, a.b), Rect::new(a.l, b.t, b.l, b.b), Rect::new(b.r, b.t, a.r, b.b)];
    out.extend(parts.into_iter().filter(|r| r.w() > 0 && r.h() > 0));
}

pub struct Shade {
    all: Rect,
    k: f32,
    left: u32,
    chosen: Option<Rect>,
    /// Where the edge and the size were drawn.
    marks: Vec<Rect>,
    /// It waits for a key: the size says which.
    pub asks: bool,
}

impl Shade {
    /// `out` gets the whole screen, dark.
    pub fn new(w: i32, h: i32, k: f32, clear: &[u32], out: &mut [u32]) -> Shade {
        let left = left();
        out.iter_mut().zip(clear).for_each(|(o, c)| *o = dark(*c, left));
        Shade { all: Rect::at(0, 0, w, h), k, left, chosen: None, marks: Vec::new(), asks: false }
    }

    /// Shows this as chosen. `size`: what to write next to it, on the monitor where the pointer is. Gives the parts of `out`
    /// that changed.
    pub fn choose(&mut self, part: Option<Rect>, size: Option<(i32, i32)>, clear: &[u32], out: &mut [u32], fonts: &mut Fonts, look: &Palette) -> Vec<Rect> {
        let part = part.and_then(|p| both(&p, &self.all));
        let mut changed = core::mem::take(&mut self.marks);
        without(self.chosen, part, &mut changed);
        without(part, self.chosen, &mut changed);
        self.chosen = part;
        for c in &changed {
            self.restore(c, clear, out);
        }
        let Some(p) = part else { return joined(changed) };

        let e = round(prefs::num(S::ShotBorder) * self.k) as i32;
        let around = p.inset(-e);
        let mut edges = Vec::new();
        without(Some(around), Some(p), &mut edges);
        self.marks.extend(edges.iter().filter_map(|r| both(r, &self.all)));
        for r in &self.marks {
            for y in r.t..r.b {
                let row = (y * self.all.r) as usize;
                out[row + r.l as usize..row + r.r as usize].fill(0xFF00_0000 | look.primary);
            }
        }
        let hint = self.asks && prefs::on(S::ShotHint);
        if let Some((w, h)) = size.filter(|_| hint || prefs::on(S::ShotSize)) {
            let mut text = if prefs::on(S::ShotSize) { format!("{w}x{h}") } else { Default::default() };
            if hint {
                text += if text.is_empty() { "Enter: capture   Esc: cancel" } else { "   Enter: capture   Esc: cancel" };
            }
            let s = |v: f32| round(v * self.k);
            let (bw, bh) = (ceil(fonts.width(Face::Bold, &text, SIZE * self.k)) + s(2.0 * PAD.0), s(LINE + 2.0 * PAD.1));
            let (x, y) = self.place(&around, bw, bh);
            let b = r(round(x), round(y), bw, bh);
            let mut c = Canvas::new(out, self.all.r, self.all.b);
            c.fill(b, s(RADIUS_SM), look.surface, 0.94);
            c.border(b, s(RADIUS_SM), s(1.0).max(1.0), look.primary, 1.0);
            // On the line the letters stand on, as every label.
            let line = round(b.y + s(PAD.1) + (LINE / 2.0 + SIZE * 0.36) * self.k);
            c.text(fonts, Face::Bold, SIZE * self.k, &text, b.x + s(PAD.0), line, look.primary, 1.0);
            self.marks.extend(both(&Rect::at(b.x as i32, b.y as i32, bw as i32, bh as i32), &self.all));
        }
        changed.extend(&self.marks);
        joined(changed)
    }

    /// Above what is chosen if there is room, else below, right, left, or in it.
    fn place(&self, of: &Rect, w: f32, h: f32) -> (f32, f32) {
        let (gap, m) = (GAP * self.k, MARGIN * self.k);
        let (l, t, r, b) = (of.l as f32, of.t as f32, of.r as f32, of.b as f32);
        let (sw, sh) = (self.all.r as f32, self.all.b as f32);
        let x = |v: f32| v.min((sw - w - m).max(m)).max(m);
        let y = |v: f32| v.min((sh - h - m).max(m)).max(m);
        if t - gap - h >= m {
            (x(l), t - gap - h)
        } else if b + gap + h + m <= sh {
            (x(l), b + gap)
        } else if r + gap + w + m <= sw {
            (r + gap, y(t))
        } else if l - gap - w >= m {
            (l - gap - w, y(t))
        } else {
            (x(l + gap), y(t + gap))
        }
    }

    fn restore(&self, part: &Rect, clear: &[u32], out: &mut [u32]) {
        for y in part.t..part.b {
            let row = (y * self.all.r) as usize;
            // Dark, chosen, dark again.
            let (l, r) = match self.chosen.filter(|c| y >= c.t && y < c.b) {
                Some(c) => (c.l.clamp(part.l, part.r), c.r.clamp(part.l, part.r)),
                None => (part.r, part.r),
            };
            let at = |x: i32| row + x as usize;
            for (from, to) in [(part.l, l), (r, part.r)] {
                out[at(from)..at(to)].iter_mut().zip(&clear[at(from)..at(to)]).for_each(|(o, c)| *o = dark(*c, self.left));
            }
            out[at(l)..at(r)].iter_mut().zip(&clear[at(l)..at(r)]).for_each(|(o, c)| *o = c | 0xFF00_0000);
        }
    }
}

/// One rectangle for all when that is hardly more, or when they are many.
fn joined(v: Vec<Rect>) -> Vec<Rect> {
    let Some(first) = v.first() else { return v };
    let all = v.iter().fold(*first, |a, r| Rect::new(a.l.min(r.l), a.t.min(r.t), a.r.max(r.r), a.b.max(r.b)));
    let area = |r: &Rect| r.w() as i64 * r.h() as i64;
    if area(&all) <= 200_000 || area(&all) < 2 * v.iter().map(area).sum::<i64>() { Vec::from([all]) } else { v }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: i32 = 300;
    const H: i32 = 200;

    struct Screen {
        clear: Vec<u32>,
        out: Vec<u32>,
        shade: Shade,
        fonts: Fonts,
        /// What the window would show, copied part by part.
        seen: Vec<u32>,
    }

    fn screen() -> Screen {
        let clear: Vec<u32> = (0..W * H).map(|n| (n as u32).wrapping_mul(2_654_435_761) & 0xFF_FFFF).collect();
        let mut out = alloc::vec![0; clear.len()];
        let shade = Shade::new(W, H, 1.0, &clear, &mut out);
        Screen { seen: out.clone(), clear, out, shade, fonts: Fonts::new() }
    }

    impl Screen {
        fn choose(&mut self, p: Option<Rect>, size: Option<(i32, i32)>) {
            let look = TOKYO_NIGHT_MOON.derive();
            for c in self.shade.choose(p, size, &self.clear, &mut self.out, &mut self.fonts, &look) {
                for y in c.t..c.b {
                    let (a, b) = ((y * W + c.l) as usize, (y * W + c.r) as usize);
                    self.seen[a..b].copy_from_slice(&self.out[a..b]);
                }
            }
        }

        fn at(&self, x: i32, y: i32) -> u32 {
            self.seen[(y * W + x) as usize]
        }
    }

    #[test]
    fn however_it_moves_it_looks_as_if_drawn_at_once() {
        let mut s = screen();
        let all = [Rect::new(50, 60, 120, 130), Rect::new(80, 20, 200, 90), Rect::new(82, 22, 198, 88), Rect::new(0, 0, 300, 200), Rect::new(-40, 150, 30, 260), Rect::new(10, 160, 11, 161)];
        for p in all {
            s.choose(Some(p), Some((p.w(), p.h())));
            assert!(s.seen == s.out, "{p:?}: something changed and was not said");
            let mut fresh = screen();
            fresh.choose(Some(p), Some((p.w(), p.h())));
            assert!(s.seen == fresh.seen, "{p:?}: something is left of the one before");
        }
        s.choose(None, None);
        assert!(s.seen == screen().out);
    }

    #[test]
    fn what_is_chosen_is_clear_and_its_edge_outside() {
        let mut s = screen();
        s.choose(Some(Rect::new(50, 60, 120, 130)), None);
        let clear = |x: i32, y: i32| s.clear[(y * W + x) as usize] | 0xFF00_0000;
        for (x, y) in [(50, 60), (119, 129), (80, 100)] {
            assert_eq!(s.at(x, y), clear(x, y));
        }
        for (x, y) in [(48, 58), (49, 100), (120, 60), (121, 131)] {
            assert_eq!(s.at(x, y), 0xFF00_0000 | TOKYO_NIGHT_MOON.derive().primary);
        }
        assert_eq!(s.at(47, 100), dark(clear(47, 100), 90));
        assert_eq!(dark(0xFFFF_8000, 90), 0xFF59_2D00);
    }

    #[test]
    fn the_size_goes_where_there_is_room() {
        let s = screen().shade;
        let at = |l, t, r, b| s.place(&Rect::new(l, t, r, b), 60.0, 29.0);
        assert_eq!(at(50, 60, 120, 130), (50.0, 23.0));
        assert_eq!(at(280, 60, 298, 130), (236.0, 23.0));
        assert_eq!(at(50, 30, 120, 130), (50.0, 138.0));
        assert_eq!(at(50, 30, 120, 190), (128.0, 30.0));
        assert_eq!(at(100, 2, 290, 190), (32.0, 4.0));
        assert_eq!(at(0, 0, 300, 200), (8.0, 8.0));
    }

    #[test]
    fn the_last_pixel_of_a_monitor_is_its_edge() {
        let mons = [Rect::new(0, 0, 300, 200), Rect::new(300, -50, 700, 250)];
        assert_eq!(between((299, 199), (10, 20), &mons), Rect::new(10, 20, 300, 200));
        assert_eq!(between((10, 20), (350, 249), &mons), Rect::new(10, 20, 350, 250));
        assert_eq!(between((300, 20), (300, 20), &mons), Rect::new(300, 20, 300, 20));
        assert!(is_nothing(&Rect::new(5, 5, 6, 50)) && !is_nothing(&Rect::new(5, 5, 7, 7)));
    }
}
