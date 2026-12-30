//! A list to choose from by typing, in a small window: the palettes. Those of one family are folded together.
use super::{Pick, centre};
use crate::canvas::*;
use crate::edit::{Field, Key, Mods};
use crate::font::Face;
use crate::icons;
use crate::num::*;
use crate::prefs;
use crate::search::{NO, lower, score};
use crate::style::*;
use crate::theme::Dots;
use crate::ui::*;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

const WIDE: f32 = 420.0;
const TALL: f32 = 380.0;
/// The same with choices on two lines.
const WIDER: f32 = 520.0;
const TALLER: f32 = 420.0;
const LINES: f32 = 49.0;

const CLOSE: u16 = 100;
const FIELD: u16 = 101;
const ROW: u16 = 102;
const SCROLL: u16 = 103;
const BODY_: u16 = 104;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Choice {
    pub value: String,
    pub label: String,
    pub group: String,
    pub dots: Dots,
    /// Shown on two lines with this icon, when there is one.
    pub icon: char,
    pub about: String,
}

struct Group {
    name: String,
    of: Vec<usize>,
    open: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Group(usize),
    /// A choice, maybe inside its group.
    One(usize, bool),
}

pub struct Picker {
    title: &'static str,
    all: Vec<Choice>,
    groups: Vec<Group>,
    rows: Vec<Row>,
    /// Where Enter acts.
    high: usize,
    on: String,
    field: Field,
    blink: f32,
    roll: Roll,
    place: R,
    k: f32,
    /// How high a line is.
    high_: f32,
    /// To be shown first once its place is known.
    first: bool,
}

impl Picker {
    pub fn new(title: &'static str, all: Vec<Choice>, on: &str, now: f32) -> Picker {
        let mut groups: Vec<Group> = Vec::new();
        for (i, c) in all.iter().enumerate().filter(|c| !c.1.group.is_empty()) {
            match groups.iter_mut().find(|g| g.name == c.group) {
                Some(g) => g.of.push(i),
                None => groups.push(Group { name: c.group.clone(), of: [i].into(), open: false }),
            }
        }
        // Alone, it is just a palette.
        groups.retain(|g| g.of.len() > 1);
        for g in &mut groups {
            g.open = g.of.iter().any(|i| all[*i].value == on);
        }
        let tall = all.iter().any(|c| c.icon != '\0');
        let mut p = Picker { title, all, groups, high_: if tall { LINES } else { CONTROL }, rows: Vec::new(), high: 0, on: on.into(), field: Field::default(), blink: now, roll: Roll::default(), place: R::default(), k: 1.0, first: true };
        p.filter();
        p
    }

    fn list(&mut self) {
        let q = lower(self.field.text.trim());
        self.rows.clear();
        if q.is_empty() {
            for i in 0..self.all.len() {
                let Some(n) = self.groups.iter().position(|g| g.of.contains(&i)) else {
                    self.rows.push(Row::One(i, false));
                    continue;
                };
                let g = &self.groups[n];
                if g.of[0] == i {
                    self.rows.push(Row::Group(n));
                    if g.open {
                        self.rows.extend(g.of.iter().map(|i| Row::One(*i, true)));
                    }
                }
            }
            return;
        }
        let mut v: Vec<(f32, usize)> = Vec::new();
        for (i, c) in self.all.iter().enumerate() {
            let mut t = String::new();
            let _ = write!(t, "{} {} {}", c.label, c.value, c.group);
            let s = score(&q, &t);
            if s != NO {
                v.push((s, i));
            }
        }
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        self.rows.extend(v.iter().map(|v| Row::One(v.1, false)));
    }

    fn filter(&mut self) {
        self.list();
        let on = |r: &Row| matches!(r, Row::One(i, _) if self.all[*i].value == self.on);
        self.high = if self.field.text.trim().is_empty() { self.rows.iter().position(on).unwrap_or(0) } else { 0 };
        self.roll = Roll { reach: self.roll.reach, room: self.roll.room, ..Roll::default() };
        self.first = true;
    }

    fn choose(&mut self, n: usize) -> Pick {
        match self.rows.get(n) {
            Some(&Row::Group(g)) => {
                self.groups[g].open = !self.groups[g].open;
                self.list();
                self.high = self.rows.iter().position(|r| *r == Row::Group(g)).unwrap_or(0);
                Pick::Draw
            }
            Some(&Row::One(i, _)) => {
                self.on = self.all[i].value.clone();
                Pick::Chosen(self.on.clone())
            }
            None => Pick::Stay,
        }
    }

    pub fn draw(&mut self, u: &mut Ui, area: &R) {
        let tall = self.high_ > CONTROL;
        let b = if tall { centre(u, &r(area.x, area.y - 8.0 * u.k, area.w, area.h), WIDER, TALLER) } else { centre(u, area, WIDE, TALL) };
        let step = self.high_ + XS;
        (self.place, self.k) = (b, u.k);
        u.dialog(b);
        u.hit(b, Id(BODY_, 0));
        let edge = u.s(20.0);
        let (x, w, side) = (b.x + edge, b.w - 2.0 * edge, u.s(CONTROL_SM));
        let y = b.y + edge;
        u.label(Face::Bold, BODY, self.title, x, y + side / 2.0, w - side - u.s(SM), u.p.on_surface, 1.0);
        if prefs::on(prefs::S::Crosses) {
            u.button(r(x + w - side, y, side, side), Id(CLOSE, 0), Look::Default, Some(icons::CLOSE), BODY, "", false, true);
        }
        let lit = ((u.now - self.blink) / 530.0) as i32 % 2 == 0;
        u.field(self.field_at(), Id(FIELD, 0), &self.field, true, lit, if tall { "Search widgets…" } else { "Search…" }, Id(CLOSE, 1));

        let top = self.field_at().bottom() + u.s(SM);
        let v = r(x, top, w, b.bottom() - edge - top);
        if self.rows.is_empty() {
            u.label(Face::Regular, BODY, "No results", x, top + u.s(10.0), w, u.p.on_surface_variant, 1.0);
            return;
        }
        let all = self.rows.len() as f32 * step * u.k - XS * u.k;
        if self.first {
            self.first = false;
            self.roll.at(v, all, u.now);
            self.roll.down = (self.high as f32 * step * u.k).min(self.roll.reach);
            self.roll.from = self.roll.down;
        }
        let (down, more) = self.roll.at(v, all, u.now);
        u.busy |= more;
        let wide = v.w - if self.roll.reach > 0.0 { u.s(SM) + u.s(3.0) } else { 0.0 };
        let old = u.c.clip;
        u.c.clip = old.both(&v);
        for n in (down / (step * u.k)) as usize..self.rows.len() {
            let y = v.y + round(n as f32 * step * u.k) - down;
            if y >= v.bottom() {
                break;
            }
            self.row(u, r(x, y, wide, u.s(self.high_)), n);
        }
        u.c.clip = old;
        u.scrollbar(v, Id(SCROLL, 0), all, down);
    }

    fn row(&self, u: &mut Ui, b: R, n: usize) {
        let (id, row, high) = (Id(ROW, n as u32), self.rows[n], n == self.high);
        let is = |i: &usize| self.all[*i].value == self.on;
        let on = match row {
            Row::Group(g) => !self.groups[g].open && self.groups[g].of.iter().any(is),
            Row::One(i, _) => is(&i),
        };
        let p = u.p;
        let (fill, ink) = match (on, high, u.hot == Some(id)) {
            (true, ..) => (Some(p.primary_container), p.on_primary_container),
            (_, true, _) => (Some(p.secondary_container), p.on_secondary_container),
            (_, _, true) => (Some(p.hover), p.on_hover),
            _ => (None, p.on_surface),
        };
        let rad = u.rad(RADIUS_MD);
        if let Some(c) = fill {
            u.c.fill(b, rad, c, 1.0);
        }
        if high {
            u.c.border(b, rad, u.s(RING), p.secondary, 1.0);
        }
        u.hit(b, id);
        let second = if fill.is_some() { ink } else { p.on_surface_variant };
        let mut x = b.x + u.s(SM);
        let (first, name, face) = match row {
            Row::Group(g) => (self.groups[g].of[0], self.groups[g].name.as_str(), Face::Bold),
            Row::One(i, child) => {
                let c = &self.all[i];
                if child {
                    x += u.s(LG);
                }
                // "Catppuccin Mocha" under "Catppuccin" is just "Mocha".
                let short = c.label.strip_prefix(c.group.as_str()).and_then(|s| s.strip_prefix(' ')).filter(|s| child && !s.is_empty());
                (i, short.unwrap_or(&c.label), Face::Regular)
            }
        };
        if !self.all[first].dots.dots.is_empty() {
            x += u.dots(x, b.cy(), &self.all[first].dots) + u.s(SM);
        }
        if self.high_ > CONTROL {
            let c = &self.all[first];
            u.icon(c.icon, TITLE, x + u.s(8.0), b.cy(), ink, 1.0);
            let (x, w) = (b.x + u.s(LG * 2.0), b.w - u.s(LG * 2.0 + SM));
            u.label(Face::Bold, BODY, &c.label, x, b.y + u.s(14.5), w, ink, 1.0);
            u.label(Face::Regular, CAPTION, &c.about, x, b.y + u.s(35.0), w, second, 1.0);
            return;
        }
        let mut end = b.right() - u.s(SM);
        if let Row::Group(g) = row {
            let g = &self.groups[g];
            u.icon(if g.open { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT }, 16.0, end - u.s(8.0), b.cy(), second, 1.0);
            end -= u.s(16.0) + u.s(SM);
            let mut t = String::new();
            let _ = write!(t, "{}", g.of.len());
            u.label_end(Face::Regular, CAPTION, &t, end, b.cy(), second, 1.0);
            end -= u.wide(Face::Regular, CAPTION, &t) + u.s(SM);
        }
        u.label(face, BODY, name, x, b.cy(), end - x, ink, 1.0);
    }

    fn field_at(&self) -> R {
        let (b, s) = (&self.place, |v: f32| round(v * self.k));
        r(b.x + s(20.0), b.y + s(20.0) + s(CONTROL_SM) + s(SM), b.w - 2.0 * s(20.0), s(CONTROL))
    }

    fn step(&mut self, by: isize, now: f32) -> Pick {
        let n = self.rows.len() as isize;
        if n == 0 {
            return Pick::Stay;
        }
        self.high = (self.high as isize + by).rem_euclid(n) as usize;
        self.roll.show(self.high as f32 * (self.high_ + XS) * self.k, self.high_ * self.k, now);
        Pick::Draw
    }

    pub fn key(&mut self, k: Key, m: Mods, now: f32) -> Pick {
        self.blink = now;
        match k {
            Key::Escape => Pick::Close,
            Key::Enter => self.choose(self.high),
            Key::Down => self.step(1, now),
            Key::Up => self.step(-1, now),
            _ => match self.field.key(k, m) {
                Some(true) => {
                    self.filter();
                    Pick::Draw
                }
                Some(false) => Pick::Draw,
                None => Pick::Stay,
            },
        }
    }

    pub fn field(&mut self) -> &mut Field {
        &mut self.field
    }

    pub fn typed(&mut self, now: f32) {
        self.blink = now;
        self.filter();
    }

    pub fn press(&mut self, a: &At) -> Pick {
        match a.id {
            Some(Id(SCROLL, _)) => {
                self.roll.drag(a.y);
                Pick::Draw
            }
            Some(Id(FIELD, _)) => {
                self.field.caret = caret_at(a.f, self.k, &self.field_at(), &self.field, a.x);
                (self.field.anchor, self.blink) = (self.field.caret, a.now);
                Pick::Draw
            }
            _ => Pick::Stay,
        }
    }

    pub fn moved(&mut self, a: &At) -> Pick {
        match a.held {
            Some(Id(SCROLL, _)) => self.roll.drag(a.y),
            Some(Id(FIELD, _)) => self.field.caret = caret_at(a.f, self.k, &self.field_at(), &self.field, a.x),
            _ => return Pick::Stay,
        }
        Pick::Draw
    }

    pub fn click(&mut self, a: &At) -> Pick {
        match a.id {
            Some(Id(CLOSE, 0)) => Pick::Close,
            Some(Id(CLOSE, _)) => {
                self.field.set("");
                self.typed(a.now);
                Pick::Draw
            }
            Some(Id(ROW, n)) => {
                self.high = n as usize;
                self.choose(n as usize)
            }
            _ => Pick::Stay,
        }
    }

    pub fn wheel(&mut self, a: &At, up: f32) -> Pick {
        if self.roll.wheel(up, a.now) { Pick::Draw } else { Pick::Stay }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families() {
        let one = |l: &str, g: &str| Choice { value: l.into(), label: l.into(), group: g.into(), ..Default::default() };
        let all: Vec<Choice> = [one("Aura", ""), one("Cat Latte", "Cat"), one("Cat Mocha", "Cat"), one("Lone", "Solo"), one("Moon", "Tokyo"), one("Storm", "Tokyo")].into();
        let mut p = Picker::new("", all, "Storm", 0.0);
        assert_eq!(p.rows, [Row::One(0, false), Row::Group(0), Row::One(3, false), Row::Group(1), Row::One(4, true), Row::One(5, true)]);
        assert_eq!(p.high, 5);
        // The first after the last.
        p.key(Key::Down, Mods::default(), 0.0);
        assert_eq!(p.key(Key::Enter, Mods::default(), 0.0), Pick::Chosen("Aura".into()));
        p.key(Key::Down, Mods::default(), 0.0);
        assert_eq!(p.key(Key::Enter, Mods::default(), 0.0), Pick::Draw);
        assert_eq!((p.rows.len(), p.high), (8, 1));
        "moch".chars().for_each(|c| drop(p.key(Key::Char(c), Mods::default(), 0.0)));
        assert_eq!(p.rows, [Row::One(2, false)]);
        assert_eq!(p.key(Key::Enter, Mods::default(), 0.0), Pick::Chosen("Cat Mocha".into()));
        assert_eq!(p.key(Key::Escape, Mods::default(), 0.0), Pick::Close);
    }
}
