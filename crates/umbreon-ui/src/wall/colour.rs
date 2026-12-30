//! Choosing a colour: a plane of its shades, a strip of hues, or by writing it.
use super::{Pick, centre};
use crate::canvas::*;
use crate::edit::{Field, Key, Mods};
use crate::font::Face;
use crate::icons;
use crate::num::*;
use crate::style::*;
use crate::ui::*;
use alloc::string::String;
use core::fmt::Write;

const WIDE: f32 = 340.0;
const TALL: f32 = 368.0;

const CLOSE: u16 = 110;
const PLANE: u16 = 111;
const HUE: u16 = 112;
const FORMAT: u16 = 113;
const FORMATS: u16 = 114;
const FIELD: u16 = 115;
const COPY: u16 = 116;
const APPLY: u16 = 117;
const BODY_: u16 = 118;
const NAMES: [&str; 3] = ["HEX", "RGB", "HSL"];

/// All from 0 to 1.
pub fn hsv(h: f32, s: f32, v: f32) -> u32 {
    let h = (h - floor(h)) * 6.0;
    let i = floor(h);
    let (f, n) = (h - i, i as i32);
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let c = match n {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    };
    c.iter().fold(0, |o, c| o << 8 | (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u32)
}

fn parts(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| (c >> s & 0xFF) as f32 / 255.0)
}

/// Hue, from 0 to 1, the largest and the smallest part.
fn hue(c: u32) -> (f32, f32, f32) {
    let [r, g, b] = parts(c);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let d = hi - lo;
    let h = if d <= 0.0 {
        0.0
    } else if hi == r {
        (g - b) / d
    } else if hi == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    (h - floor(h), hi, lo)
}

pub fn hsl(h: f32, s: f32, l: f32) -> u32 {
    let v = l + s * l.min(1.0 - l);
    hsv(h, if v <= 0.0 { 0.0 } else { 2.0 * (1.0 - l / v) }, v)
}

pub struct Colour {
    h: f32,
    s: f32,
    v: f32,
    format: usize,
    fields: [Field; 3],
    bad: [bool; 3],
    focus: usize,
    blink: f32,
    listing: bool,
    place: R,
    k: f32,
}

impl Colour {
    pub fn new(c: u32, now: f32) -> Colour {
        let mut me = Colour { h: 0.0, s: 0.0, v: 0.0, format: 0, fields: Default::default(), bad: [false; 3], focus: 0, blink: now, listing: false, place: R::default(), k: 1.0 };
        me.set(c);
        me.write();
        me
    }

    pub fn rgb(&self) -> u32 {
        hsv(self.h, self.s, self.v)
    }

    fn set(&mut self, c: u32) {
        let (h, hi, lo) = hue(c);
        (self.s, self.v) = (if hi > 0.0 { (hi - lo) / hi } else { 0.0 }, hi);
        // Greys have no hue: it stays where it was.
        if self.s > 1e-4 && self.v > 1e-4 {
            self.h = h;
        }
    }

    fn numbers(&self) -> [u32; 3] {
        let c = self.rgb();
        if self.format == 1 {
            return [c >> 16 & 0xFF, c >> 8 & 0xFF, c & 0xFF];
        }
        let (h, hi, lo) = hue(c);
        let (l, d) = ((hi + lo) / 2.0, hi - lo);
        let s = if d <= 0.0 { 0.0 } else { d / (1.0 - (2.0 * l - 1.0).abs()) };
        let h = if s <= 1e-4 { self.h } else { h };
        let h = (h * 360.0 + 0.5) as u32;
        [if h >= 360 { 0 } else { h }, (s * 100.0 + 0.5) as u32, (l * 100.0 + 0.5) as u32]
    }

    /// The colour into the fields.
    fn write(&mut self) {
        let n = self.numbers();
        for (i, f) in self.fields.iter_mut().enumerate() {
            let mut t = String::new();
            if self.format > 0 {
                let _ = write!(t, "{}", n[i]);
            } else if i == 0 {
                let _ = write!(t, "#{:06X}", hsv(self.h, self.s, self.v));
            }
            f.set(&t);
        }
        self.bad = [false; 3];
    }

    /// The fields into the colour, once they make one.
    fn read(&mut self) {
        if self.format == 0 {
            let f = &mut self.fields[0];
            let mut t: String = f.text.chars().filter(char::is_ascii_hexdigit).take(6).map(|c| c.to_ascii_uppercase()).collect();
            if !t.is_empty() || f.text.starts_with('#') {
                t.insert(0, '#');
            }
            if t != f.text {
                // Behind the same digit as before.
                let at = (1 + f.text[..f.caret].bytes().filter(u8::is_ascii_hexdigit).count()).min(t.len());
                f.set(&t);
                (f.caret, f.anchor) = (at, at);
            }
            if let Some(c) = crate::theme::hex(&t) {
                self.set(c);
            }
            return;
        }
        let most = if self.format == 1 { [255, 255, 255] } else { [359, 100, 100] };
        let mut n = [0; 3];
        let mut whole = true;
        for i in 0..3 {
            let v = self.fields[i].text.parse::<u32>().ok().filter(|v| *v <= most[i]);
            self.bad[i] = v.is_none() && !self.fields[i].text.is_empty();
            whole &= v.is_some();
            n[i] = v.unwrap_or(0);
        }
        if whole && self.format == 1 {
            self.set(n[0] << 16 | n[1] << 8 | n[2]);
        } else if whole {
            if n[1] == 0 {
                self.h = n[0] as f32 / 360.0;
            }
            self.set(hsl(n[0] as f32 / 360.0, n[1] as f32 / 100.0, n[2] as f32 / 100.0));
        }
    }

    /// As one writes it in a style sheet.
    fn text(&self) -> String {
        let (mut t, n) = (String::new(), self.numbers());
        let _ = match self.format {
            0 => write!(t, "#{:06X}", self.rgb()),
            1 => write!(t, "rgb({}, {}, {})", n[0], n[1], n[2]),
            _ => write!(t, "hsl({}, {}%, {}%)", n[0], n[1], n[2]),
        };
        t
    }

    fn part(&self, x: f32, y: f32, w: f32, h: f32) -> R {
        let s = |v: f32| round(v * self.k);
        r(self.place.x + s(x), self.place.y + s(y), s(x + w) - s(x), s(y + h) - s(y))
    }
    fn plane(&self) -> R {
        self.part(20.0, 64.0, 300.0, 180.0)
    }
    fn strip(&self) -> R {
        self.part(20.0, 252.0, 300.0, 12.0)
    }
    fn field_at(&self, i: usize) -> R {
        // 4 between them, and after the format; the last leaves room for a button.
        if self.format == 0 {
            return self.part(100.0, 272.0, 184.0, 32.0);
        }
        let w = (184.0 - 8.0) / 3.0;
        self.part(100.0 + i as f32 * (w + 4.0), 272.0, w, 32.0)
    }

    pub fn draw(&mut self, u: &mut Ui, area: &R) {
        let b = centre(u, area, WIDE, TALL);
        (self.place, self.k) = (b, u.k);
        u.dialog(b);
        u.hit(b, Id(BODY_, 0));
        let head = self.part(20.0, 20.0, 300.0, 32.0);
        u.label(Face::Bold, TITLE, "Wallpaper color", head.x, head.cy(), head.w - u.s(40.0), u.p.primary, 1.0);
        u.button(self.part(288.0, 20.0, 32.0, 32.0), Id(CLOSE, 0), Look::Default, Some(icons::CLOSE), BODY, "", false, true);

        let q = self.plane();
        let (alpha, rad, h) = (u.c.alpha, u.rad(RADIUS_MD), self.h);
        u.c.each(&q, |x, y, p| {
            let a = (0.5 - distance(x, y, &q, &[rad; 4])).clamp(0.0, 1.0);
            over(p, ink(hsv(h, (x - q.x) / q.w, 1.0 - (y - q.y) / q.h), a * alpha));
        });
        u.c.border(q, rad, u.s(BORDER).max(1.0), u.p.outline_variant, 1.0);
        u.hit(q, Id(PLANE, 0));
        let t = self.strip();
        u.c.each(&t, |x, y, p| {
            let a = (0.5 - distance(x, y, &t, &[rad.min(t.h / 2.0); 4])).clamp(0.0, 1.0);
            over(p, ink(hsv(((x - t.x) / t.w).min(0.9999), 1.0, 1.0), a * alpha));
        });
        u.hit(t.inset(-u.s(4.0)), Id(HUE, 0));
        let ring = |u: &mut Ui, cx: f32, cy: f32, d: f32, line: f32, fill: Option<u32>| {
            let d = d * u.k;
            let c = r(cx - d / 2.0, cy - d / 2.0, d, d);
            if let Some(f) = fill {
                u.c.fill(c, d / 2.0, f, 1.0);
            }
            u.c.border(c, d / 2.0, line * u.k, 0xFF_FFFF, 1.0);
        };
        ring(u, q.x + self.s * q.w, q.y + (1.0 - self.v) * q.h, 18.0, 2.5, None);
        let half = 8.0 * u.k;
        ring(u, (t.x + h * t.w).clamp(t.x + half, t.right() - half), t.cy(), 16.0, 2.0, Some(hsv(h, 1.0, 1.0)));

        let format = self.part(20.0, 272.0, 76.0, 32.0);
        u.drop(format, Id(FORMAT, 0), NAMES[self.format], CAPTION, SM, self.listing);
        let lit = ((u.now - self.blink) / 530.0) as i32 % 2 == 0;
        for i in 0..if self.format == 0 { 1 } else { 3 } {
            let f = self.field_at(i);
            u.entry(f, Id(FIELD, i as u32), &self.fields[i], self.focus == i, lit, ["R", "G", "B", "H", "S", "L"][i + if self.format == 2 { 3 } else { 0 }], CAPTION, SM + 3.0, 0.0);
            if self.bad[i] {
                u.c.border(f, u.rad(RADIUS_MD), u.s(RING), u.p.error, 1.0);
            }
        }
        u.button(self.part(288.0, 272.0, 32.0, 32.0), Id(COPY, 0), Look::Ghost, Some(icons::COPY), CAPTION, "", false, true);
        u.button(self.part(128.0, 316.0, 92.0, 38.0), Id(CLOSE, 1), Look::Second, None, 0.0, "Cancel", false, true);
        u.button(self.part(228.0, 316.0, 92.0, 38.0), Id(APPLY, 0), Look::Primary, None, 0.0, "Apply", false, true);
        if self.listing {
            u.hits.clear();
            u.hit(*area, Id(BODY_, 1));
            u.choices(&format, area, FORMATS, &NAMES, self.format, CAPTION);
        }
    }

    /// Its list of formats is open.
    pub fn lists(&self) -> bool {
        self.listing
    }

    pub fn field(&mut self) -> &mut Field {
        &mut self.fields[self.focus]
    }

    pub fn typed(&mut self, now: f32) {
        self.blink = now;
        self.read();
    }

    pub fn key(&mut self, k: Key, m: Mods, now: f32) -> Pick {
        self.blink = now;
        match k {
            Key::Escape if self.listing => self.listing = false,
            Key::Escape => return Pick::Close,
            Key::Enter => return Pick::Chosen(self.path()),
            Key::Tab if self.format > 0 => {
                self.focus = (self.focus + if m.shift { 2 } else { 1 }) % 3;
                let f = self.field();
                (f.anchor, f.caret) = (0, f.text.len());
            }
            _ => match self.field().key(k, m) {
                Some(true) => self.read(),
                Some(false) => {}
                None => return Pick::Stay,
            },
        }
        Pick::Draw
    }

    fn path(&self) -> String {
        let mut t = String::new();
        let _ = write!(t, "color:#{:06X}", self.rgb());
        t
    }

    fn drag(&mut self, a: &At) -> Pick {
        match a.held {
            Some(Id(PLANE, _)) => {
                let q = self.plane();
                (self.s, self.v) = (((a.x - q.x) / q.w).clamp(0.0, 1.0), (1.0 - (a.y - q.y) / q.h).clamp(0.0, 1.0));
                self.write();
            }
            Some(Id(HUE, _)) => {
                let t = self.strip();
                self.h = ((a.x - t.x) / t.w).clamp(0.0, 0.9999);
                self.write();
            }
            Some(Id(FIELD, i)) => {
                let i = i as usize;
                self.fields[i].caret = caret_in(a.f, self.k, &self.field_at(i), &self.fields[i], a.x, CAPTION, SM + 3.0);
            }
            _ => return Pick::Stay,
        }
        Pick::Draw
    }

    pub fn press(&mut self, a: &At) -> Pick {
        if self.listing && a.id.is_none_or(|i| i.0 != FORMATS) {
            self.listing = false;
            return Pick::Draw;
        }
        if let Some(Id(FIELD, i)) = a.id {
            (self.focus, self.blink) = (i as usize, a.now);
            self.drag(a);
            self.fields[i as usize].anchor = self.fields[i as usize].caret;
            return Pick::Draw;
        }
        self.drag(a)
    }

    pub fn moved(&mut self, a: &At) -> Pick {
        self.drag(a)
    }

    pub fn click(&mut self, a: &At) -> Pick {
        match a.id {
            Some(Id(CLOSE, _)) => Pick::Close,
            Some(Id(APPLY, _)) => Pick::Chosen(self.path()),
            Some(Id(COPY, _)) => Pick::Copy(self.text()),
            Some(Id(FORMAT, _)) => {
                self.listing = true;
                Pick::Draw
            }
            Some(Id(FORMATS, n)) if n < 3 => {
                (self.format, self.focus, self.listing) = (n as usize, 0, false);
                self.write();
                Pick::Draw
            }
            _ => Pick::Stay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours() {
        for c in [0x7A88CF, 0, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0x123456, 0x808080, 0xFFFF00] {
            let mut p = Colour::new(c, 0.0);
            assert_eq!(p.rgb(), c, "{c:06x}");
            p.format = 1;
            assert_eq!(p.numbers(), [c >> 16, c >> 8 & 0xFF, c & 0xFF]);
        }
        assert_eq!((hsl(0.0, 1.0, 0.5), hsl(240.0 / 360.0, 0.5, 0.25), hsl(0.3, 0.0, 1.0)), (0xFF0000, 0x202060, 0xFFFFFF));
        let mut p = Colour::new(0x202060, 0.0);
        p.format = 2;
        p.write();
        assert_eq!((p.numbers(), p.text()), ([240, 50, 25], "hsl(240, 50%, 25%)".into()));
        p.fields[1].set("200");
        p.read();
        assert_eq!((p.bad, p.rgb()), ([false, true, false], 0x202060));
        p.fields[1].set("0");
        p.read();
        // Grey now, and it still knows its hue.
        assert_eq!((p.rgb(), p.numbers()[0]), (0x404040, 240));
    }

    #[test]
    fn writing_one() {
        let mut p = Colour::new(0, 0.0);
        p.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, 0.0);
        "ff8x000".chars().for_each(|c| drop(p.key(Key::Char(c), Mods::default(), 0.0)));
        assert_eq!((p.fields[0].text.as_str(), p.rgb()), ("#FF8000", 0xFF8000));
        assert_eq!(p.key(Key::Enter, Mods::default(), 0.0), Pick::Chosen("color:#FF8000".into()));
    }
}
