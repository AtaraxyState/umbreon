//! The wallpaper panel: the pictures of a folder, favourites first, and the colours of everything.
//!
//! It is told what is in the folder (`listed`) and what each monitor shows (`current`); `Ask` says what to do.
use crate::canvas::*;
use crate::edit::{Field, Key, Mods};
use crate::font::Face;
use crate::icons;
use crate::num::*;
use crate::prefs::{self, S};
use crate::search::{hash, lower};
use crate::style::*;
use crate::theme::{self, Dots, Listed, MODES, Mode, SCHEMES, SOURCES, Source, Theme};
use crate::ui::*;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::fmt::Write;

mod colour;
mod picker;

pub use picker::{Choice, Picker};
use colour::Colour;

pub const WIDE: f32 = 980.0;
pub const TALL: f32 = 700.0;
/// A place in the grid, at least that wide, and what is between two.
const LEAST: f32 = 180.0;
const HIGH: f32 = 140.4;
/// The name below a picture.
fn caption() -> f32 {
    if prefs::on(S::WallNames) { XS + CAPTION * 1.4 } else { 0.0 }
}

const CLOSE: u16 = 1;
const FIELD: u16 = 2;
const UP: u16 = 3;
const FLAT: u16 = 4;
const MONITOR: u16 = 5;
const PEN: u16 = 6;
const SORT: u16 = 7;
const AGAIN: u16 = 8;
const SOURCE: u16 = 9;
const PALETTE: u16 = 10;
const FAVOURITE: u16 = 11;
const FILL: u16 = 12;
const MODE: u16 = 13;
const TILE: u16 = 14;
const STAR: u16 = 15;
const SCROLL: u16 = 16;
const MONITORS: u16 = 17;
const FILLS: u16 = 18;
/// Anywhere outside of what is open.
const AWAY: u16 = 19;

const SORTS: [(&str, char, &str); 5] = [
    ("name_asc", icons::SORT_A_Z, "Sort by name (A-Z)"),
    ("name_desc", icons::SORT_Z_A, "Sort by name (Z-A)"),
    ("date_asc", icons::SORT_ASCENDING_2, "Sort by date (oldest first)"),
    ("date_desc", icons::SORT_DESCENDING_2, "Sort by date (newest first)"),
    ("random", icons::ARROWS_RANDOM, "Sort by random (shuffle)"),
];
/// How a picture fills the screen, and its name in the settings.
pub const FILLINGS: [(&str, &str); 6] = [("center", "Center"), ("crop", "Crop"), ("fit", "Fit"), ("stretch", "Stretch"), ("repeat", "Repeat"), ("span", "Span")];

/// What the panel wants done.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    /// The content of `folder()`.
    List,
    /// This picture, or "color:#RRGGBB", on `monitor()`.
    Put(String),
    Fill,
    /// The colours in use may be others now. `true`: light or dark was chosen by hand.
    Look(bool),
}

/// What became of a key or a click in a small window.
#[derive(Clone, PartialEq, Debug)]
pub enum Pick {
    Stay,
    Draw,
    Close,
    Copy(String),
    Chosen(String),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Entry {
    pub path: String,
    pub name: String,
    pub folder: bool,
    /// When it was written. The larger the later.
    pub when: u64,
    pub missing: bool,
}

/// A favourite, and the colours that go with it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Star {
    pub path: String,
    pub mode: Option<Mode>,
    pub palette: Option<(Source, String)>,
}

/// What stays from one time to the next.
#[derive(Clone, PartialEq, Debug)]
pub struct Kept {
    pub flat: bool,
    pub sort: usize,
    pub fill: usize,
    pub theme: Theme,
    pub stars: Vec<Star>,
    /// Put on all monitors, and put last.
    pub all: String,
    pub last: String,
}

impl Default for Kept {
    fn default() -> Kept {
        Kept { flat: false, sort: 0, fill: 1, theme: Theme::default(), stars: Vec::new(), all: String::new(), last: String::new() }
    }
}

/// Windows does not tell capitals apart in names of files.
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).all(|(a, b)| a.eq_ignore_ascii_case(&b) || matches!((a, b), (b'/', b'\\') | (b'\\', b'/')))
}

fn parent(path: &str) -> &str {
    path.rfind(['/', '\\']).map_or("", |i| &path[..i])
}

fn is_colour(path: &str) -> Option<u32> {
    path.strip_prefix("color:").and_then(theme::hex)
}

impl Kept {
    pub fn star(&self, path: &str) -> Option<&Star> {
        self.stars.iter().find(|s| same(&s.path, path))
    }

    /// The colours for a wallpaper: a favourite may bring its own.
    pub fn theme_of(&self, path: &str) -> Theme {
        let mut t = self.theme.clone();
        if let Some(s) = self.star(path) {
            t.mode = s.mode.unwrap_or(t.mode);
            if let Some((source, name)) = &s.palette {
                t.source = *source;
                if !name.is_empty() {
                    t.names[*source as usize] = name.clone();
                }
            }
        }
        t
    }

    /// The colours in use.
    pub fn now(&self) -> Theme {
        self.theme_of(if self.last.is_empty() { &self.all } else { &self.last })
    }

    pub fn save(&self) -> String {
        let mut s = String::new();
        let t = &self.theme;
        let _ = write!(
            s,
            "flatten {}\nsort {}\nfill {}\nmode {}\nsource {}\nbuiltin {}\nwallpaper {}\ncommunity {}\nall {}\nlast {}\n",
            self.flat as u8, SORTS[self.sort].0, FILLINGS[self.fill].0, MODES[t.mode as usize], SOURCES[t.source as usize], t.names[0], t.names[1], t.names[2], self.all, self.last
        );
        for f in &self.stars {
            let (source, name) = f.palette.as_ref().map_or(("", ""), |p| (SOURCES[p.0 as usize], p.1.as_str()));
            let _ = writeln!(s, "star {}\t{}\t{source}\t{name}", f.path, f.mode.map_or("", |m| MODES[m as usize]));
        }
        s
    }

    pub fn restore(text: &str) -> Kept {
        let mut k = Kept::default();
        for l in text.lines() {
            let Some((key, v)) = l.split_once(' ') else { continue };
            let t = &mut k.theme;
            match key {
                "flatten" => k.flat = v == "1",
                "sort" => k.sort = SORTS.iter().position(|s| s.0 == v).unwrap_or(k.sort),
                "fill" => k.fill = FILLINGS.iter().position(|s| s.0 == v).unwrap_or(k.fill),
                "mode" => t.mode = Mode::named(v).unwrap_or(t.mode),
                "source" => t.source = Source::named(v).unwrap_or(t.source),
                "builtin" | "wallpaper" | "community" if !v.is_empty() => t.names[Source::named(key).unwrap_or_default() as usize] = v.into(),
                "all" => k.all = v.into(),
                "last" => k.last = v.into(),
                "star" => {
                    let mut p = v.split('\t');
                    let path: String = p.next().unwrap_or("").into();
                    let mode = p.next().and_then(Mode::named);
                    let palette = p.next().and_then(Source::named).map(|s| (s, p.next().unwrap_or("").into()));
                    if !path.is_empty() {
                        k.stars.push(Star { path, mode, palette });
                    }
                }
                _ => {}
            }
        }
        k
    }
}

/// "a2" before "a10", capitals or not.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().flat_map(char::to_lowercase).peekable(), b.chars().flat_map(char::to_lowercase).peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                // Without the zeros in front: the longer number is larger, else the first digit that differs decides.
                while a.next_if_eq(&'0').is_some() {}
                while b.next_if_eq(&'0').is_some() {}
                let mut first = Ordering::Equal;
                loop {
                    match (a.next_if(char::is_ascii_digit), b.next_if(char::is_ascii_digit)) {
                        (None, None) => break,
                        (None, _) => return Ordering::Less,
                        (_, None) => return Ordering::Greater,
                        (Some(x), Some(y)) => first = first.then(x.cmp(&y)),
                    }
                }
                if first != Ordering::Equal {
                    return first;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                (a.next(), b.next());
            }
        }
    }
}

/// A picture that grows under the pointer.
struct Grow {
    of: u32,
    from: f32,
    to: f32,
    run: Move,
}

/// Where the grid's places are.
#[derive(Clone, Copy, Default)]
struct Cells {
    across: usize,
    w: f32,
    h: f32,
    gap: f32,
}

#[derive(Default)]
pub struct Wall {
    pub kept: Kept,
    /// It has to be saved.
    pub changed: bool,
    /// What `folder()` holds, once `ready`.
    pub listed: Vec<Entry>,
    pub ready: bool,
    /// Favourites that are not there any more.
    pub gone: Vec<String>,
    pub monitors: Vec<String>,
    /// What each of them shows.
    pub current: Vec<String>,
    /// Palettes people share.
    pub community: Vec<Listed>,
    /// For what follows the sun.
    pub day: bool,
    /// The pictures drawn last, and those of them that were not there: which, from what file, how wide.
    pub near: Vec<u32>,
    pub wanted: Vec<(u32, String, i32)>,
    /// 0: all of them.
    monitor: usize,
    /// The folders one went into. Empty: the first one.
    stack: Vec<String>,
    field: Field,
    focus: bool,
    blink: f32,
    seen: Vec<Entry>,
    /// How many of them are favourites.
    stars: usize,
    /// The one arrows moved to, and whether it shows.
    at: Option<usize>,
    lit: bool,
    seed: u32,
    roll: Roll,
    cells: Cells,
    growing: Vec<Grow>,
    lever: (bool, Move),
    menu: Option<u16>,
    picker: Option<Picker>,
    colour: Option<Colour>,
    /// The colour chosen last.
    last: Option<u32>,
    /// Since when one waits for the list.
    waiting: f32,
    k: f32,
    box_: R,
}

/// Where a small window goes: a little under the middle.
fn centre(u: &Ui, area: &R, w: f32, h: f32) -> R {
    let (w, h) = (u.s(w), u.s(h));
    r(round(area.cx() - w / 2.0), round(area.cy() + 8.0 * u.k - h / 2.0), w, h)
}

/// How large the picture in a place is, in pixels.
pub fn shape(wide: i32) -> (i32, i32) {
    (wide, ((wide as f32) * (HIGH - 2.0 * XS - caption()) / 218.25 + 0.5) as i32)
}

impl Wall {
    /// Empty: where pictures usually are.
    pub fn folder(&self) -> &str {
        self.stack.last().map_or("", |s| s.as_str())
    }

    /// None: all of them.
    pub fn monitor(&self) -> Option<usize> {
        self.monitor.checked_sub(1)
    }

    /// Now it is known what the folder holds.
    pub fn fill(&mut self, listed: Vec<Entry>, gone: Vec<String>) {
        (self.listed, self.gone, self.ready) = (listed, gone, true);
        self.refresh();
    }

    fn shown(&self) -> &str {
        match self.monitor {
            0 => &self.kept.all,
            n => self.current.get(n - 1).map_or("", |s| s),
        }
    }

    fn selected(&self) -> &str {
        self.at.and_then(|n| self.seen.get(n)).filter(|e| !e.folder).map_or("", |e| &e.path)
    }

    /// The colours the buttons show: those of the favourite one stands on, else those of everything.
    fn theme(&self) -> Theme {
        self.kept.theme_of(self.selected())
    }

    /// Favourites that belong here, then folders, then pictures.
    pub fn refresh(&mut self) {
        let held = self.at.and_then(|n| self.seen.get(n)).map(|e| e.path.clone());
        let needle = lower(&self.field.text);
        let here = self.folder();
        let fits = |name: &str| needle.is_empty() || lower(name).contains(&needle);
        let mut seen: Vec<Entry> = Vec::new();
        for s in &self.kept.stars {
            let name = match s.path.strip_prefix("color:") {
                Some(c) => c,
                None => s.path.rsplit(['/', '\\']).next().unwrap_or(&s.path),
            };
            let inside = here.is_empty()
                || !s.path.starts_with("color:") && {
                    let up = parent(&s.path);
                    same(up, here) || self.kept.flat && up.len() > here.len() && same(&up[..up.floor_char_boundary(here.len())], here) && up[here.len()..].starts_with(['/', '\\'])
                };
            if inside && fits(name) {
                let known = self.listed.iter().find(|e| same(&e.path, &s.path)).cloned();
                let missing = self.gone.iter().any(|p| same(p, &s.path));
                seen.push(known.unwrap_or(Entry { path: s.path.clone(), name: name.into(), missing, ..Entry::default() }));
            }
        }
        self.stars = seen.len();
        let more = self.listed.iter().filter(|e| (e.folder || self.kept.star(&e.path).is_none()) && fits(&e.name));
        seen.extend(more.cloned());
        let by_name = |a: &Entry, b: &Entry| natural(&a.name, &b.name);
        let seed = self.seed;
        let shuffled = |e: &Entry| {
            let mut h = hash(&e.path) ^ seed;
            h = (h ^ h >> 16).wrapping_mul(0x7FEB_352D);
            h ^ h >> 15
        };
        let sort = self.kept.sort;
        let order = |a: &Entry, b: &Entry| match sort {
            1 => by_name(b, a),
            2 => a.when.cmp(&b.when).then(by_name(a, b)),
            3 => b.when.cmp(&a.when).then(by_name(a, b)),
            4 => shuffled(a).cmp(&shuffled(b)).then(by_name(a, b)),
            _ => by_name(a, b),
        };
        let (stars, rest) = seen.split_at_mut(self.stars);
        stars.sort_by(order);
        rest.sort_by(|a, b| b.folder.cmp(&a.folder).then(order(a, b)));
        self.seen = seen;
        self.at = held.and_then(|p| self.seen.iter().position(|e| same(&e.path, &p)));
    }

    // ---- drawing ----

    fn draw_all(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures) {
        (self.box_, self.k) = (b, u.k);
        u.body(b, self.hangs());
        let theme = self.theme();
        self.first_row(u);
        self.second_row(u, &theme);
        self.grid(u, pics);

        let monitors: Vec<&str> = core::iter::once("ALL").chain(self.monitors.iter().map(|s| s.as_str())).collect();
        if let Some(m) = self.menu {
            let Some(of) = u.hits.iter().find(|h| h.1 == Id(m, 0)).map(|h| h.0) else { return };
            self.alone(u);
            if m == MONITOR {
                u.choices(&of, &b, MONITORS, &monitors, self.monitor, BODY);
            } else {
                u.choices(&of, &b, FILLS, &FILLINGS.map(|f| f.1), self.kept.fill, BODY);
            }
        }
        if self.picker.is_some() || self.colour.is_some() {
            self.alone(u);
        }
        if let Some(p) = &mut self.picker {
            p.draw(u, &b);
        }
        if let Some(c) = &mut self.colour {
            c.draw(u, &b);
        }
    }

    /// Nothing drawn so far can be clicked.
    fn alone(&self, u: &mut Ui) {
        u.hits.clear();
        u.hit(self.box_, Id(AWAY, 0));
    }

    fn line(&self, n: f32) -> f32 {
        let s = |v: f32| round(v * self.k);
        self.box_.y + s(PADDING) + n * (s(CONTROL_SM) + s(SM))
    }

    fn field_at(&self, title: f32) -> R {
        let s = |v: f32| round(v * self.k);
        r(self.box_.x + s(PADDING) + ceil(title) + s(SM), self.line(0.0), s(210.0), s(CONTROL_SM))
    }

    fn first_row(&mut self, u: &mut Ui) {
        let (side, gap, y) = (u.s(CONTROL_SM), u.s(SM), self.line(0.0));
        let cy = y + side / 2.0;
        let title = u.wide(Face::Bold, TITLE, "Wallpaper");
        u.label(Face::Bold, TITLE, "Wallpaper", self.box_.x + u.s(PADDING), cy, title + 2.0, u.p.primary, 1.0);
        let f = self.field_at(title);
        let lit = ((u.now - self.blink) / 530.0) as i32 % 2 == 0;
        u.entry(f, Id(FIELD, 0), &self.field, self.focus && self.picker.is_none() && self.colour.is_none(), lit, "Filter…", BODY, MD + 3.0, 0.0);
        if !self.stack.is_empty() {
            u.button(r(f.right() + gap, y, side, side), Id(UP, 0), Look::Second, Some(icons::ARROW_BIG_UP), BODY, "", false, true);
        }
        let mut x = self.box_.right() - u.s(PADDING);
        for (id, icon) in [(CLOSE, icons::CLOSE), (AGAIN, icons::REFRESH), (SORT, SORTS[self.kept.sort].1), (PEN, icons::COLOR_PICKER)].into_iter().filter(|b| b.0 != CLOSE || prefs::on(S::Crosses)) {
            u.button(r(x - side, y, side, side), Id(id, 0), Look::Default, Some(icon), BODY, "", false, true);
            x -= side + gap;
        }
        let name = match self.monitor {
            0 => "ALL",
            n => self.monitors.get(n - 1).map_or("", |s| s),
        };
        let w = u.drop_width(name, BODY, MD).max(u.s(136.0));
        u.drop(r(x - w, y, w, side), Id(MONITOR, 0), name, BODY, MD, self.menu == Some(MONITOR));
        x -= w + gap + u.s(40.0);
        if self.lever.0 != self.kept.flat {
            self.lever = (self.kept.flat, Move::new(u.now, NORMAL));
        }
        let (t, more) = self.lever.1.at(u.now);
        u.busy |= more;
        u.toggle(x, cy, Id(FLAT, 0), if self.kept.flat { t } else { 1.0 - t }, true);
        u.label_end(Face::Regular, BODY, "Flatten", x - gap, cy, u.p.on_surface_variant, 1.0);
    }

    fn second_row(&mut self, u: &mut Ui, theme: &Theme) {
        let (side, gap, y) = (u.s(CONTROL_SM), u.s(SM), self.line(1.0));
        let x = self.box_.x + u.s(PADDING);
        let end = u.tabs(x, y, SOURCE, &[('\0', "Built-In"), ('\0', "Wallpaper"), ('\0', "Community")], theme.source as usize, None);
        let name = self.name_of(theme);
        let text = u.wide(Face::Regular, BODY, name);
        let q = r(end + gap, y, round((text + 2.0 * u.s(SM)).clamp(96.0 * u.k, 160.0 * u.k)), side);
        let s = u.skin(Look::Default, Id(PALETTE, 0), false, true);
        u.wear(q, u.rad(RADIUS_MD), &s, 1.0);
        u.label(Face::Regular, BODY, name, q.x + u.s(SM), q.cy(), q.w - 2.0 * u.s(SM) + 1.0, s.ink, 1.0);
        u.hit(q, Id(PALETTE, 0));
        let now = self.shown();
        let star = if self.kept.star(now).is_some() { icons::STAR_FILLED } else { icons::STAR };
        u.button(r(q.right() + gap, y, side, side), Id(FAVOURITE, 0), Look::Default, Some(star), BODY, "", false, !now.is_empty());

        let modes = [('\0', "Dark"), ('\0', "Light"), ('\0', "Auto")];
        let w = modes.iter().map(|m| u.wide(Face::Regular, BODY, m.1) + 2.0 * u.s(SM)).sum::<f32>() + 2.0 * u.s(BORDER).max(1.0);
        let x = round(self.box_.right() - u.s(PADDING) - w);
        u.tabs(x, y, MODE, &modes, theme.mode as usize, None);
        let fill = FILLINGS[self.kept.fill].1;
        let w = u.drop_width(fill, BODY, MD);
        u.drop(r(x - gap - w, y, w, side), Id(FILL, 0), fill, BODY, MD, self.menu == Some(FILL));
    }

    /// The name of a palette as people read it.
    fn name_of<'a>(&self, t: &'a Theme) -> &'a str {
        let n = t.name();
        SCHEMES.iter().find(|s| t.source == Source::Wallpaper && s.0 == n).map_or(n, |s| s.1)
    }

    fn view(&self) -> R {
        let (s, y) = (round(PADDING * self.k), self.line(2.0));
        r(self.box_.x + s, y, self.box_.w - 2.0 * s, self.box_.bottom() - s - y)
    }

    fn grid(&mut self, u: &mut Ui, pics: &mut dyn Pictures) {
        let v = self.view();
        self.near.clear();
        self.wanted.clear();
        if !self.ready {
            if u.now - self.waiting > 150.0 {
                let size = TITLE * 1.6;
                let turn = u.now / 1000.0;
                u.c.spinner(v.cx(), v.cy() - 15.0 * u.k, size * u.k, turn - floor(turn), u.p.primary);
                u.centred(Face::Regular, BODY, "Loading wallpapers…", v.cx(), v.cy() + 19.0 * u.k, v.w, u.p.on_surface_variant, 1.0);
            }
            u.busy = true;
            return;
        }
        let gap = MD * u.k;
        let set = |w: f32| {
            let across = (((w + gap) / (LEAST * u.k + gap)) as usize).max(1);
            Cells { across, w: (w - gap * (across - 1) as f32) / across as f32, h: HIGH * u.k, gap }
        };
        let high = |c: &Cells| self.seen.len().div_ceil(c.across) as f32 * (c.h + c.gap) - c.gap;
        let mut c = set(v.w);
        if high(&c) > v.h + 0.5 {
            c = set(v.w - u.s(SM) - u.s(3.0));
        }
        let all = high(&c).max(0.0);
        self.cells = c;
        let (down, more) = self.roll.at(v, all, u.now);
        u.busy |= more;
        let old = u.c.clip;
        u.c.clip = old.both(&v);
        let first = (down / (c.h + c.gap)) as usize * c.across;
        for n in first..self.seen.len() {
            let y = v.y + (n / c.across) as f32 * (c.h + c.gap) - down;
            if y >= v.bottom() {
                break;
            }
            let x = v.x + (n % c.across) as f32 * (c.w + c.gap);
            self.tile(u, r(x, y, c.w, c.h), n, pics);
        }
        u.c.clip = old;
        u.scrollbar(v, Id(SCROLL, 0), all, down);
        self.growing.retain(|g| g.to != 1.0 || g.run.at(u.now).1);
    }

    /// How large a picture is now, on its way to `to`.
    fn size(&mut self, u: &mut Ui, of: u32, to: f32) -> f32 {
        let i = match self.growing.iter().position(|g| g.of == of) {
            Some(i) => i,
            None if to == 1.0 => return 1.0,
            None => {
                self.growing.push(Grow { of, from: 1.0, to, run: Move::new(u.now, FAST) });
                self.growing.len() - 1
            }
        };
        let g = &mut self.growing[i];
        let (t, _) = g.run.at(u.now);
        if g.to != to {
            *g = Grow { of, from: g.from + (g.to - g.from) * t, to, run: Move::new(u.now, FAST) };
        }
        let (t, more) = g.run.at(u.now);
        u.busy |= more;
        g.from + (g.to - g.from) * t
    }

    fn tile(&mut self, u: &mut Ui, cell: R, n: usize, pics: &mut dyn Pictures) {
        let e = &self.seen[n];
        let of = hash(&e.path);
        let on_star = u.hot == Some(Id(STAR, n as u32));
        let hot = on_star || u.hot == Some(Id(TILE, n as u32));
        let chosen = self.lit && self.at == Some(n);
        let current = !e.folder && same(&e.path, self.shown());
        let hot = hot && !chosen;
        let k = self.size(u, of, if chosen || current { 1.04 } else if hot { 1.025 } else { 1.0 });
        let e = &self.seen[n];

        let pad = XS * u.k;
        let (w, h) = shape(round((cell.w - 2.0 * pad).max(1.0)) as i32);
        let (w, h) = (w as f32, h as f32);
        let rest = r(round(cell.x + pad), round(cell.y + pad), w, h);
        // Where it would be if pixels could be cut.
        let real = r(cell.x + pad, cell.y + pad, cell.w - 2.0 * pad, cell.h - 2.0 * pad - caption() * u.k);
        let b = if k == 1.0 { rest } else { r(real.cx() - real.w * k / 2.0, real.cy() - real.h * k / 2.0, real.w * k, real.h * k) };
        let old = u.c.alpha;
        u.c.alpha *= if e.missing { 0.45 } else { 1.0 };
        let rad = u.rad(RADIUS_LG) * k;
        let line = if chosen || current || hot { 3.0 * u.k * k } else { u.s(BORDER).max(1.0) };
        let edge = if chosen {
            u.p.secondary
        } else if current {
            u.p.primary
        } else if hot {
            u.p.hover
        } else {
            u.p.outline_variant
        };
        let small = w.min(h) * k / u.k;
        if let Some(c) = is_colour(&e.path) {
            u.c.fill(b, rad, c, 1.0);
        } else if e.folder {
            u.c.fill(b, rad, u.p.surface_container, 1.0);
            u.icon(icons::FOLDER, small * 0.45, b.cx(), b.cy(), u.p.primary, 1.0);
        } else {
            let picture = if e.missing { None } else { pics.get(Pic::Tile(of), w as i32) };
            let none = picture.is_none() && !e.missing;
            match picture {
                Some(p) => u.c.picture(p, b, rad, 1.0),
                None => {
                    u.c.fill(b, rad, u.p.surface_container, 1.0);
                    u.icon(if e.missing { icons::PHOTO_OFF } else { icons::HOURGLASS_EMPTY }, small * 0.32, b.cx(), b.cy(), u.p.on_surface, 0.5);
                }
            }
            self.near.push(of);
            if none {
                self.wanted.push((of, e.path.clone(), w as i32));
            }
        }
        u.c.border(b, rad, line, edge, 1.0);
        u.hit(cell, Id(TILE, n as u32));
        if !e.folder {
            let star = self.kept.star(&e.path);
            let q = CONTROL_SM * u.k * k;
            let (cx, cy) = if k == 1.0 { (real.x + w - q / 2.0, real.y + q / 2.0) } else { (b.right() - q / 2.0, b.y + q / 2.0) };
            let icon = if star.is_some() { icons::STAR_FILLED } else { icons::STAR };
            u.icon(icon, BODY * k, cx, cy + u.s(1.0), 0, 0.58);
            let (ink, a) = if star.is_some() || on_star { (u.p.primary, 1.0) } else { (0xFF_FFFF, 0.94) };
            u.icon(icon, BODY * k, cx, cy, ink, a);
            u.hit(r(rest.right() - u.s(CONTROL_SM), rest.y, u.s(CONTROL_SM), u.s(CONTROL_SM)), Id(STAR, n as u32));
            if let Some(m @ (Mode::Dark | Mode::Light)) = star.and_then(|s| s.mode) {
                let side = (CAPTION + 2.0 * XS) * u.k * k;
                let q = r(b.x + 6.0 * u.k * k, b.bottom() - side - 5.5 * u.k * k, side, side);
                u.c.fill(q, u.rad(RADIUS_SM) * k, u.p.primary, 1.0);
                u.icon(if m == Mode::Light { icons::SUN } else { icons::MOON }, CAPTION * k, q.cx(), q.cy(), u.p.on_primary, 1.0);
            }
        }
        let ink = if current { u.p.primary } else { u.p.on_surface_variant };
        if prefs::on(S::WallNames) {
            u.centred(Face::Regular, CAPTION, &e.name, real.cx() - 0.5, real.bottom() + (XS + CAPTION * 0.681) * u.k + 1.5, real.w, ink, 1.0);
        }
        u.c.alpha = old;
    }

    // ---- what the user does ----

    fn select(&mut self, n: usize, now: f32) -> Go {
        (self.at, self.lit) = (Some(n), true);
        let c = &self.cells;
        self.roll.show((n / c.across.max(1)) as f32 * (c.h + c.gap), c.h, now);
        Go::Draw
    }

    /// A key that moves in the grid.
    fn walk(&mut self, k: Key, now: f32) -> Option<Go> {
        let (n, across) = (self.seen.len(), self.cells.across.max(1));
        if n == 0 {
            return None;
        }
        let to = match (k, self.at) {
            (Key::Left, None) => return Some(Go::Stay),
            (Key::Left, Some(i)) => i.saturating_sub(1),
            (Key::Right, Some(i)) => (i + 1).min(n - 1),
            (Key::Up, Some(i)) => i.checked_sub(across).unwrap_or(i),
            (Key::Down, Some(i)) => if i + across < n { i + across } else { i },
            (Key::Right | Key::Up | Key::Down, None) => 0,
            (Key::Enter, Some(i)) => return Some(self.activate(i)),
            _ => return None,
        };
        Some(self.select(to, now))
    }

    fn activate(&mut self, n: usize) -> Go {
        let Some(e) = self.seen.get(n).cloned() else { return Go::Stay };
        if e.folder {
            self.stack.push(e.path);
            return self.enter();
        }
        self.put(e.path)
    }

    /// Another folder is shown now.
    fn enter(&mut self) -> Go {
        (self.at, self.lit, self.ready) = (None, false, false);
        (self.listed, self.seen, self.roll) = (Vec::new(), Vec::new(), Roll::default());
        self.waiting = self.blink;
        Go::Wall(Ask::List)
    }

    fn put(&mut self, path: String) -> Go {
        self.lit = false;
        match self.monitor {
            0 => {
                self.kept.all = path.clone();
                self.current.iter_mut().for_each(|c| *c = path.clone());
            }
            n => {
                if let Some(c) = self.current.get_mut(n - 1) {
                    *c = path.clone();
                }
            }
        }
        self.kept.last = path.clone();
        self.changed = true;
        Go::Wall(Ask::Put(path))
    }

    fn star(&mut self, path: &str) -> Go {
        if path.is_empty() {
            return Go::Stay;
        }
        match self.kept.stars.iter().position(|s| same(&s.path, path)) {
            Some(i) => drop(self.kept.stars.remove(i)),
            None => {
                let mut s = Star { path: path.into(), ..Star::default() };
                // The one on the screen keeps the colours it has.
                if same(path, self.shown()) {
                    let t = self.kept.theme_of(path);
                    (s.mode, s.palette) = (Some(t.mode), Some((t.source, t.name().into())));
                }
                self.kept.stars.push(s);
            }
        }
        self.changed = true;
        self.refresh();
        Go::Wall(Ask::Look(false))
    }

    /// Changes the colours of the favourite one stands on, which is put on the screen, or those of everything.
    fn recolour(&mut self, mode: Option<Mode>, palette: Option<(Source, String)>) -> Go {
        self.changed = true;
        let path: String = self.selected().into();
        if let Some(s) = self.kept.stars.iter_mut().find(|s| same(&s.path, &path)) {
            s.mode = mode.or(s.mode);
            s.palette = palette.or(s.palette.take());
            return self.put(path);
        }
        let t = &mut self.kept.theme;
        t.mode = mode.unwrap_or(t.mode);
        if let Some((source, name)) = palette {
            t.source = source;
            t.names[source as usize] = name;
        }
        Go::Wall(Ask::Look(mode.is_some()))
    }

    fn choose_palette(&mut self, now: f32) {
        let t = self.theme();
        let (title, all) = self.palettes(t.source);
        self.picker = Some(Picker::new(title, all, t.name(), now));
    }

    /// The palettes there are, and what they are together.
    pub fn palettes(&self, source: Source) -> (&'static str, Vec<Choice>) {
        let light = self.theme().mode.light(self.day);
        match source {
            Source::Builtin => ("Built-In Palette", theme::builtin::ALL.iter().map(|p| Choice { value: p.0.into(), label: p.0.into(), dots: theme::dots(p.0, light), ..Choice::default() }).collect()),
            Source::Wallpaper => ("Wallpaper Generation Scheme", SCHEMES.iter().map(|s| Choice { value: s.0.into(), label: s.1.into(), ..Choice::default() }).collect()),
            Source::Community => {
                let mut v: Vec<Choice> = self
                    .community
                    .iter()
                    .map(|l| Choice { value: l.name.clone(), label: l.name.clone(), group: l.base.clone(), dots: if light && !l.light.dots.is_empty() { l.light.clone() } else { l.dark.clone() }, ..Choice::default() })
                    .collect();
                if v.is_empty() {
                    v.push(Choice { value: theme::FIRST.into(), label: theme::FIRST.into(), dots: Dots { under: Some(TOKYO_NIGHT_MOON.surface), dots: [TOKYO_NIGHT_MOON.primary, TOKYO_NIGHT_MOON.secondary, TOKYO_NIGHT_MOON.tertiary, TOKYO_NIGHT_MOON.error].into() }, ..Choice::default() });
                }
                ("Community Palette", v)
            }
        }
    }

    fn picked(&mut self, p: Pick) -> Go {
        match p {
            Pick::Stay => Go::Stay,
            Pick::Draw => Go::Draw,
            Pick::Copy(s) => Go::Copy(s),
            Pick::Close => {
                (self.picker, self.colour) = (None, None);
                Go::Draw
            }
            Pick::Chosen(s) if self.colour.is_some() => {
                self.colour = None;
                self.last = is_colour(&s);
                self.put(s)
            }
            // It stays open, to try one after the other.
            Pick::Chosen(s) => {
                let source = self.theme().source;
                self.recolour(None, Some((source, s)))
            }
        }
    }

    fn typed(&mut self) -> Go {
        self.at = None;
        self.lit = false;
        self.refresh();
        Go::Draw
    }
}

impl Panel for Wall {
    fn size(&self) -> (f32, f32) {
        (WIDE, TALL)
    }

    fn hangs(&self) -> bool {
        prefs::pick(S::WallAt) == 0
    }

    fn open(&mut self, _: &str, now: f32) {
        self.field.set("");
        (self.stack, self.seen, self.growing) = Default::default();
        (self.focus, self.blink, self.at, self.lit, self.menu, self.picker, self.colour) = (true, now, None, false, None, None, None);
        (self.roll, self.waiting) = (Roll::default(), now);
        self.lever = (self.kept.flat, Move::default());
        self.seed = self.seed.wrapping_mul(0x915F_77F5) ^ hash(&self.kept.last) ^ 0x9E37_79B9;
        if self.monitor > self.monitors.len() {
            self.monitor = 0;
        }
        self.refresh();
    }

    fn draw(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures) {
        self.draw_all(u, b, pics);
    }

    fn blinks(&self) -> bool {
        self.focus || self.picker.is_some() || self.colour.is_some()
    }

    fn tip(&self, id: Id) -> Option<&'static str> {
        Some(match id {
            Id(CLOSE, _) => "Close wallpaper panel",
            Id(UP, _) => "Go to parent folder",
            Id(PEN, _) => "Choose wallpaper color",
            Id(SORT, _) => SORTS[self.kept.sort].2,
            Id(AGAIN, _) => "Refresh wallpapers",
            Id(FAVOURITE, _) if self.kept.star(self.shown()).is_some() => "Remove current wallpaper from favorites",
            Id(FAVOURITE, _) => "Add current wallpaper to favorites",
            Id(STAR, n) if self.kept.star(&self.seen.get(n as usize)?.path).is_some() => "Remove from favorites",
            Id(STAR, _) => "Add to favorites",
            _ => return None,
        })
    }

    fn key(&mut self, k: Key, m: Mods, now: f32) -> Go {
        self.blink = now;
        if self.menu.take().is_some() {
            return Go::Draw;
        }
        // Copying and pasting is the same wherever one types.
        let field = match (&mut self.picker, &mut self.colour) {
            (Some(p), _) => p.field(),
            (_, Some(c)) => c.field(),
            _ => &mut self.field,
        };
        match k {
            Key::Char(c @ ('c' | 'x')) if m.ctrl && !m.alt => {
                let s: String = field.selected().into();
                if s.is_empty() {
                    return Go::Stay;
                }
                if c == 'x' {
                    self.paste("", now);
                }
                return Go::Copy(s);
            }
            Key::Char('v') if m.ctrl && !m.alt => return Go::Paste,
            _ => {}
        }
        if let Some(p) = &mut self.picker {
            let p = p.key(k, m, now);
            return self.picked(p);
        }
        if let Some(c) = &mut self.colour {
            let p = c.key(k, m, now);
            return self.picked(p);
        }
        if k == Key::Escape {
            return Go::Close;
        }
        if let Some(g) = self.walk(k, now) {
            return g;
        }
        match self.field.key(k, m) {
            Some(true) => {
                self.focus = true;
                self.typed()
            }
            Some(false) => Go::Draw,
            None => Go::Stay,
        }
    }

    fn paste(&mut self, t: &str, now: f32) {
        if let Some(p) = &mut self.picker {
            p.field().insert(t);
            p.typed(now);
        } else if let Some(c) = &mut self.colour {
            c.field().insert(t);
            c.typed(now);
        } else {
            self.field.insert(t);
            self.typed();
        }
    }

    fn press(&mut self, a: &At) -> Go {
        if self.menu.is_some() && a.id.is_none_or(|i| i.0 == AWAY) {
            self.menu = None;
            return Go::Draw;
        }
        if a.id.is_none_or(|i| i.0 == AWAY) && self.colour.as_ref().is_none_or(|c| !c.lists()) {
            return if self.picker.is_some() || self.colour.is_some() { self.picked(Pick::Close) } else { Go::Stay };
        }
        if let Some(p) = &mut self.picker {
            let p = p.press(a);
            return self.picked(p);
        }
        if let Some(c) = &mut self.colour {
            let p = c.press(a);
            return self.picked(p);
        }
        match a.id {
            Some(Id(FIELD, _)) => {
                let f = self.field_at(a.f.width(Face::Bold, "Wallpaper", text(TITLE) * self.k));
                self.field.caret = caret_in(a.f, self.k, &f, &self.field, a.x, BODY, MD + 3.0);
                (self.field.anchor, self.focus, self.blink) = (self.field.caret, true, a.now);
            }
            Some(Id(SCROLL, _)) => self.roll.drag(a.y),
            Some(_) => self.focus = false,
            None => return Go::Stay,
        }
        Go::Draw
    }

    fn moved(&mut self, a: &At) -> Go {
        if let Some(p) = &mut self.picker {
            let p = p.moved(a);
            return self.picked(p);
        }
        if let Some(c) = &mut self.colour {
            let p = c.moved(a);
            return self.picked(p);
        }
        match a.held {
            Some(Id(FIELD, _)) => {
                let f = self.field_at(a.f.width(Face::Bold, "Wallpaper", text(TITLE) * self.k));
                self.field.caret = caret_in(a.f, self.k, &f, &self.field, a.x, BODY, MD + 3.0);
                Go::Draw
            }
            Some(Id(SCROLL, _)) => {
                self.roll.drag(a.y);
                Go::Draw
            }
            _ => Go::Stay,
        }
    }

    fn click(&mut self, a: &At, right: bool) -> Go {
        if right {
            return Go::Stay;
        }
        self.blink = a.now;
        if let Some(p) = &mut self.picker {
            let p = p.click(a);
            return self.picked(p);
        }
        if let Some(c) = &mut self.colour {
            let p = c.click(a);
            return self.picked(p);
        }
        let Some(Id(kind, n)) = a.id else { return Go::Stay };
        match kind {
            CLOSE => return Go::Close,
            UP => {
                self.stack.pop();
                return self.enter();
            }
            FLAT => {
                (self.kept.flat, self.changed) = (!self.kept.flat, true);
                return self.enter();
            }
            MONITOR | FILL => self.menu = Some(kind),
            MONITORS if n != u32::MAX => {
                (self.menu, self.monitor) = (None, n as usize);
                if self.stack.is_empty() {
                    (self.at, self.lit) = (None, false);
                } else {
                    self.stack.clear();
                    return self.enter();
                }
            }
            FILLS if n != u32::MAX => {
                (self.menu, self.kept.fill, self.changed) = (None, n as usize, true);
                return Go::Wall(Ask::Fill);
            }
            PEN => {
                let c = is_colour(self.shown()).or(self.last).unwrap_or(0x7A88CF);
                self.colour = Some(Colour::new(c, a.now));
            }
            SORT => {
                self.kept.sort = (self.kept.sort + 1) % SORTS.len();
                self.seed = self.seed.wrapping_add(a.now as u32 | 1);
                self.changed = true;
                self.refresh();
            }
            AGAIN => {
                return self.enter();
            }
            SOURCE => {
                let source = Source::from(n as usize);
                let name = self.theme().names[n as usize].clone();
                return self.recolour(None, Some((source, name)));
            }
            PALETTE => self.choose_palette(a.now),
            FAVOURITE => {
                let p: String = self.shown().into();
                return self.star(&p);
            }
            MODE => return self.recolour(Some(Mode::from(n as usize)), None),
            STAR => {
                let Some(p) = self.seen.get(n as usize).map(|e| e.path.clone()) else { return Go::Stay };
                return self.star(&p);
            }
            TILE => {
                self.at = Some(n as usize);
                return self.activate(n as usize);
            }
            _ => return Go::Stay,
        }
        Go::Draw
    }

    fn wheel(&mut self, a: &At, up: f32) -> Go {
        if let Some(p) = &mut self.picker {
            let p = p.wheel(a, up);
            return self.picked(p);
        }
        if self.colour.is_some() || self.menu.is_some() || !self.roll.room.has(a.x, a.y) || !self.roll.wheel(up, a.now) {
            return Go::Stay;
        }
        Go::Draw
    }
}

#[cfg(test)]
mod tests;
