//! Taking a colour from the screen: a round magnifier where the pointer is, the colour under it in letters below, and what
//! the keys do at an edge of the screen.
//!
//! One `Loupe` per monitor. It draws on the picture of the screen itself, and puts back what it covered before anything else.
use crate::canvas::*;
use crate::font::{Face, Fonts};
use crate::num::*;
use crate::style::*;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// How many pixels are magnified from one side to the other. One is in the middle.
pub const LEVELS: [i32; 6] = [9, 11, 15, 21, 27, 35];
pub const LEVEL: usize = 2;
/// How wide they are together, about: each is as many whole pixels.
const WIDE: f32 = 150.0;
/// The colour itself, around them.
const RIM: f32 = 5.0;
/// Around the one in the middle.
const FRAME: f32 = 2.0;
/// Lines between them from this size on, else there would be little else.
const LINES: f32 = 9.5;
const HINT: &str = "Click, Enter or Space to copy · Scroll to zoom · Left Up Down Right move one pixel (Shift: 10) · Escape to cancel";

/// Over how much is `text` of this size above its line, and below.
fn tall(size: f32) -> (f32, f32) {
    (ceil(1.069 * size), ceil(0.293 * size))
}

pub fn name(rgb: u32) -> String {
    format!("#{:06X}", rgb & 0xFF_FFFF)
}

/// The colour as a disc, for the notification.
pub fn disc(rgb: u32) -> Picture {
    const SIDE: i32 = 64;
    const MID: f32 = SIDE as f32 / 2.0;
    let edge = MID - 1.0;
    let px = (0..SIDE * SIDE).map(|n| {
        let far = hypot((n % SIDE) as f32 + 0.5 - MID, (n / SIDE) as f32 + 0.5 - MID);
        let ring = (far - (edge - 2.0) + 0.5).clamp(0.0, 1.0) * 0.35;
        ink(blend(rgb & 0xFF_FFFF, on(rgb), ring), (edge - far + 0.5).clamp(0.0, 1.0))
    });
    Picture { w: SIDE, h: SIDE, px: px.collect() }
}

pub struct Loupe {
    w: i32,
    h: i32,
    k: f32,
    /// What the keys cover, and what the loupe does.
    under: [Vec<Cover>; 2],
    /// The keys are at the top: the loupe was in the way.
    top: bool,
    hint: (f32, f32),
}

/// A part of the screen as it was.
struct Cover(R, Vec<u32>);

impl Cover {
    fn new(px: &[u32], w: usize, part: R) -> Cover {
        let lines = part.y as usize..part.bottom() as usize;
        Cover(part, lines.flat_map(|y| &px[y * w + part.x as usize..][..part.w as usize]).copied().collect())
    }

    fn back(&self, px: &mut [u32], w: usize) {
        for (n, line) in self.1.chunks(self.0.w as usize).enumerate() {
            let from = (self.0.y as usize + n) * w + self.0.x as usize;
            px[from..from + line.len()].copy_from_slice(line);
        }
    }
}

/// Where each part goes.
struct Place {
    round: R,
    /// How large a pixel is, and where the first one is.
    cell: f32,
    grid: R,
    pill: R,
    /// How wide the first text in it is.
    hex: f32,
}

impl Loupe {
    pub fn new(w: i32, h: i32, k: f32, f: &Fonts) -> Loupe {
        let (s, (up, down)) = (|v: f32| round(v * k), tall(CAPTION * k));
        let hint = (floor(f.width(Face::Regular, HINT, CAPTION * k)) + 2.0 * s(PADDING + BORDER), up + down + 2.0 * s(PADDING + BORDER));
        Loupe { w, h, k, under: [Vec::new(), Vec::new()], top: false, hint }
    }

    fn all(&self) -> R {
        r(0.0, 0.0, self.w as f32, self.h as f32)
    }

    fn hint(&self) -> R {
        let (m, (w, h)) = (round(MD * self.k), self.hint);
        r(round((self.w as f32 - w) / 2.0), if self.top { m } else { (self.h as f32 - h - m).max(m) }, w, h)
    }

    fn place(&self, at: (i32, i32), cells: i32, hex: &str, rgb: &str, f: &Fonts) -> Place {
        let (k, s) = (self.k, |v: f32| round(v * self.k));
        let cell = round(WIDE * k / cells as f32).max(1.0);
        let (wide, rim) = (cell * cells as f32, s(RIM));
        let (cx, cy, side) = (at.0 as f32 + 0.5, at.1 as f32 + 0.5, wide + 2.0 * rim);
        // It goes out of the screen rather than away from the pointer.
        let round_ = r(round(cx - side / 2.0), round(cy - side / 2.0), side, side);
        let (hex, rgb) = (f.width(Face::MonoBold, hex, BODY * k), f.width(Face::Mono, rgb, CAPTION * k));
        let (w, h) = (floor(hex + rgb + (2.0 * MD + SM) * k), round((HIGH + 2.0 * XS) * k));
        let mut y = round_.bottom() + s(XS);
        if y + h > self.h as f32 {
            y = round_.y - s(XS) - h;
        }
        let pill = r(round((cx - w / 2.0).min(self.w as f32 - w).max(0.0)), y, w, h);
        Place { round: round_, cell, grid: r(round_.x + rim, round_.y + rim, wide, wide), pill, hex }
    }

    /// The loupe on this pixel, or none on this monitor. `level`: of `LEVELS`. Gives the parts of `px` that changed, and the
    /// colour.
    pub fn show(&mut self, px: &mut [u32], at: Option<(i32, i32)>, level: usize, f: &mut Fonts, look: &Palette) -> (Vec<R>, u32) {
        let (wide, all) = (self.w as usize, self.all());
        let mut changed: Vec<R> = Vec::new();
        for c in self.under[1].drain(..) {
            c.back(px, wide);
            changed.push(c.0);
        }

        let mut now = 0;
        let mut place = None;
        if let Some((x, y)) = at {
            let hidden = self.under[0].iter().find(|c| c.0.has(x as f32, y as f32));
            now = match hidden {
                Some(Cover(p, was)) => was[((y - p.y as i32) * p.w as i32 + x - p.x as i32) as usize],
                None => px[(y * self.w + x) as usize],
            } & 0xFF_FFFF;
            let (hex, rgb) = (name(now), format!("{} {} {}", now >> 16, now >> 8 & 0xFF, now & 0xFF));
            let p = self.place((x, y), LEVELS[level], &hex, &rgb, f);
            // Only when they are in the way where they are: they do not go up and down as the loupe moves.
            if !p.round.with(&p.pill).inset(-MD * self.k).both(&self.hint()).is_empty() {
                self.top = !self.top;
            }
            place = Some((p, hex, rgb));
        }
        let k = self.k;
        let s = |v: f32| round(v * k);
        let hint = self.hint();
        let edge = s(BORDER).max(1.0);
        if self.under[0].first().is_none_or(|c| c.0 != hint.both(&all)) {
            for c in self.under[0].drain(..) {
                c.back(px, wide);
                changed.push(c.0);
            }
            self.under[0].push(Cover::new(px, wide, hint.both(&all)));
            changed.push(hint.both(&all));
            let mut c = Canvas::new(px, self.w, self.h);
            c.fill(hint, s(RADIUS_XL), look.surface_container, 0.94);
            c.border(hint, s(RADIUS_XL), edge, look.outline_variant, 1.0);
            c.text(f, Face::Regular, CAPTION * k, HINT, hint.x + s(PADDING + BORDER), hint.y + s(PADDING + BORDER) + tall(CAPTION * k).0, look.on_surface, 1.0);
        }
        let Some((p, hex, rgb)) = place else { return (changed, now) };

        // Before anything covers it.
        for part in [p.round, p.pill].iter().map(|p| p.both(&all)).filter(|p| !p.is_empty()) {
            self.under[1].push(Cover::new(px, wide, part));
            changed.push(part);
        }
        let cells = LEVELS[level];
        let seen: Vec<u32> = match at {
            Some((x, y)) => (0..cells * cells)
                .map(|n| (x + n % cells - cells / 2, y + n / cells - cells / 2))
                .map(|(x, y)| if x < 0 || y < 0 || x >= self.w || y >= self.h { look.surface } else { px[(y * self.w + x) as usize] } | 0xFF00_0000)
                .collect(),
            None => Vec::new(),
        };
        let mut c = Canvas::new(px, self.w, self.h);
        c.fill(p.round, p.round.w / 2.0, now, 1.0);
        c.border(p.round, p.round.w / 2.0, edge, look.outline_variant, 1.0);
        let (mid, rad) = ((p.grid.cx(), p.grid.cy()), p.grid.w / 2.0);
        let lines = p.cell / k >= LINES && cells <= 15;
        c.each(&p.grid, |x, y, o| {
            let a = (rad - hypot(x - mid.0, y - mid.1) + 0.5).clamp(0.0, 1.0);
            if a > 0.0 {
                let (dx, dy) = ((x - p.grid.x) as i32, (y - p.grid.y) as i32);
                let cell = p.cell as i32;
                let (col, row) = (dx / cell, dy / cell);
                let mut v = seen[(row * cells + col) as usize] & 0xFF_FFFF;
                // Seen on dark and on light ones. Twice where two of them cross.
                for first in [col > 0 && dx == col * cell, row > 0 && dy == row * cell] {
                    if lines && first {
                        v = blend(v, 0x80_8080, 0.35);
                    }
                }
                over(o, ink(v, a));
            }
        });
        let ring = p.grid.inset(-1.0);
        c.border(ring, ring.w / 2.0, edge, look.outline_variant, 1.0);
        // Around the pixel, which stays whole.
        let (wide, half) = (s(FRAME), (cells / 2) as f32 * p.cell);
        let one = r(p.grid.x + half, p.grid.y + half, p.cell, p.cell).inset(-wide);
        c.border(one, 0.0, wide, on(now), 1.0);

        c.fill(p.pill, p.pill.h / 2.0, now, 1.0);
        c.border(p.pill, p.pill.h / 2.0, edge, look.outline_variant, 1.0);
        let line = |size: f32| {
            let (up, down) = tall(size * k);
            p.pill.y + (p.pill.h - up - down) / 2.0 + up
        };
        c.text(f, Face::MonoBold, BODY * k, &hex, p.pill.x + MD * k, round(line(BODY)), on(now), 1.0);
        c.text(f, Face::Mono, CAPTION * k, &rgb, p.pill.x + round((MD + SM) * k + p.hex), floor(line(CAPTION)), on(now), 0.7);
        (changed, now)
    }
}

/// How high the letters are taken to be.
const HIGH: f32 = 23.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_put_back() {
        let (w, h) = (900, 500);
        let clear: Vec<u32> = (0..w * h).map(|n| 0xFF00_0000 | (n as u32).wrapping_mul(2_654_435_761) >> 8).collect();
        for k in [1.0, 1.5] {
            let (mut px, mut f, look) = (clear.clone(), Fonts::new(), TOKYO_NIGHT_MOON.derive());
            let mut l = Loupe::new(w, h, k, &f);
            let mut before = clear.clone();
            for (n, at) in [(0, 0), (899, 499), (450, 250), (450, 480), (455, 482), (450, 10), (0, 499), (899, 3)].into_iter().enumerate() {
                let (changed, rgb) = l.show(&mut px, Some(at), n % LEVELS.len(), &mut f, &look);
                assert_eq!(rgb, clear[(at.1 * w + at.0) as usize] & 0xFF_FFFF, "{at:?}");
                // Everything that is not as before is in what it said.
                for (n, (a, b)) in px.iter().zip(&before).enumerate() {
                    let (x, y) = ((n as i32 % w) as f32, (n as i32 / w) as f32);
                    assert!(a == b || changed.iter().any(|c| c.has(x, y)), "{at:?}: {x} {y}");
                }
                before.copy_from_slice(&px);
            }
            l.show(&mut px, None, 0, &mut f, &look);
            let hint = l.hint();
            assert!(px.iter().zip(&clear).enumerate().all(|(n, (a, b))| a == b || hint.has((n as i32 % w) as f32, (n as i32 / w) as f32)));
        }
    }

    #[test]
    fn the_name_of_a_colour() {
        assert_eq!(name(0xFF0A_0BFF), "#0A0BFF");
        let d = disc(0xFF_FFFF);
        assert_eq!((d.px[0], d.px[(32 * 64 + 32) as usize]), (0, 0xFFFF_FFFF));
    }
}
