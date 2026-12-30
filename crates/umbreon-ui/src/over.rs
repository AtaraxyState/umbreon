//! The overview: every workspace of every monitor, half as big, one above the other, with its windows alive in it.
//!
//! This decides what goes where and what a key or the mouse means, and draws the small things: badges, titles, shadows.
//! Pictures of windows and of the desktop are not here. A screen is a list of layers, each a piece of something shown at
//! another place and size, which Windows puts together by itself without ever copying a window to us.
use crate::canvas::*;
use crate::edit::{Key, Mods};
use crate::font::{Face, Fonts};
use crate::num::{ceil, floor};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write;
use strip_core::Rect;
use strip_core::spring::{OMEGA_1000, Spring, exp_neg};

pub type Id = isize;

/// How small everything gets.
const ZOOM: f64 = 0.5;
/// Between two workspaces, as a part of the monitor's height.
const APART: f64 = 0.1;
const KEYS: &str = "1234567890";

const ACCENT: u32 = 0x7AA3FF;
const BORDER: [u32; 3] = [ACCENT, 0x495A85, 0x292933];
const HINT: u32 = 0x7FC8FF;
const RED: u32 = 0xFF6B6B;
const TEXT: u32 = 0xE8E8EA;
const DARK: u32 = 0x141419;
const BADGE: u32 = 0x1D212E;

const ROUND: f32 = 10.0;
/// Of the small things to the edge of their window.
const INSIDE: f32 = 6.0;
const BADGE_SIZE: f32 = 36.0;
const DIGIT: f32 = 25.0;
const DOT: f32 = 14.0;
const PILL: f32 = 25.0;
const TITLE: f32 = 40.0 / 3.0;
/// The shadow's blur, how far it falls, and how far it is still seen.
const SOFT: f32 = 5.0;
const FALL: f32 = 2.0;
const FAR: f32 = 16.0;
/// How opaque a carried window is.
const AIR: f64 = 0.82;
/// The desktop behind everything is kept this many times smaller, since it is blurred.
pub const SMALLER: i32 = 4;
/// How many workspaces can be on the screen at once, with their corners.
const SLOTS: u8 = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: Id,
    /// Where it is on its monitor when its workspace is shown.
    pub r: Rect,
    /// Another tab of its column is in front.
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Row {
    pub key: u32,
    pub focus: Id,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Screen {
    pub at: Rect,
    pub k: f32,
    /// How much the bar takes at the top.
    pub top: i32,
    pub active: usize,
    pub rows: Vec<Row>,
}

/// What there is, as the window manager tells it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Scene {
    pub screens: Vec<Screen>,
    /// The monitor with the keyboard.
    pub focused: usize,
    /// The window being carried and its size.
    pub air: Option<(Id, i32, i32)>,
}

impl Scene {
    pub fn write(&self) -> String {
        let mut s = format!("s {}\n", self.focused);
        if let Some((id, w, h)) = self.air {
            let _ = writeln!(s, "a {id} {w} {h}");
        }
        for m in &self.screens {
            let _ = writeln!(s, "m {} {} {} {} {} {} {}", m.at.l, m.at.t, m.at.w(), m.at.h(), (m.k * 100.0 + 0.5) as i32, m.active, m.top);
            for r in &m.rows {
                let _ = writeln!(s, "r {} {}", r.key, r.focus);
                for c in &r.cards {
                    let _ = writeln!(s, "c {} {} {} {} {} {}", c.id, c.r.l, c.r.t, c.r.w(), c.r.h(), c.hidden as u8);
                }
            }
        }
        s
    }

    pub fn read(s: &str) -> Option<Scene> {
        let mut out = Scene::default();
        for l in s.lines() {
            let (what, rest) = l.split_once(' ')?;
            let mut n = [0isize; 7];
            for (n, w) in n.iter_mut().zip(rest.split(' ')) {
                *n = w.parse().ok()?;
            }
            let i = |k: usize| n[k] as i32;
            match what {
                "s" => out.focused = n[0] as usize,
                "a" => out.air = Some((n[0], i(1), i(2))),
                "m" => out.screens.push(Screen { at: Rect::at(i(0), i(1), i(2), i(3)), k: n[4] as f32 / 100.0, active: n[5] as usize, top: i(6), rows: Vec::new() }),
                "r" => out.screens.last_mut()?.rows.push(Row { key: n[0] as u32, focus: n[1], cards: Vec::new() }),
                "c" => out.screens.last_mut()?.rows.last_mut()?.cards.push(Card { id: n[0], r: Rect::at(i(1), i(2), i(3), i(4)), hidden: n[5] != 0 }),
                _ => return None,
            }
        }
        (out.focused < out.screens.len()).then_some(out)
    }

    fn cards(&self) -> impl Iterator<Item = &Card> {
        self.screens.iter().flat_map(|m| &m.rows).flat_map(|r| &r.cards)
    }
}

/// Where a layer's picture comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Src {
    /// The desktop of this monitor, wallpaper and icons.
    Desk,
    /// The sheet of small things.
    Sheet,
    Win(Id),
}

/// `from` is empty when it is the whole picture.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layer {
    pub src: Src,
    pub from: Rect,
    pub to: Rect,
    pub alpha: u8,
}

/// Something under the pointer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    Close(Id),
    Card(Id),
    /// A workspace of a monitor, beside its windows.
    Row(usize, usize),
    /// Between two workspaces: before this one.
    Gap(usize, usize),
    Edge,
}

/// What the window manager has to do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Say {
    Nothing,
    /// The picture changed, nothing else.
    Draw,
    Shut,
    /// Gives this window the keyboard, and closes the overview.
    Focus(Id),
    /// Shows this workspace, and closes the overview.
    Go(usize, usize),
    Close(Id),
    /// Up or down through the workspaces of a monitor; along the windows of the shown one.
    Step(usize, i32),
    Side(usize, i32),
    Arrow(Key),
    Lift(Id),
    /// The carried window is above this workspace, at this point of the monitor as if it were shown.
    Above(usize, usize, i32, i32),
    /// It is let go there. Also where its top left corner is.
    Drop(usize, usize, (i32, i32), (i32, i32)),
    Between(usize, usize),
    Back,
}

struct Hand {
    /// Where the button went down, and the last place seen.
    from: (i32, i32),
    at: (i32, i32),
    what: Hold,
}

#[derive(Clone, Copy, PartialEq)]
enum Hold {
    /// A window, not moved yet.
    Card(Id),
    Spot(Spot),
    /// A window in the air, with the pointer this far inside.
    Air(i32, i32),
    /// The other buttons: how many steps were already made, across and down.
    Pan(Option<Id>, i32, i32),
}

pub struct Over {
    pub scene: Scene,
    /// 0 closed, 1000 open.
    open: Spring,
    /// Of every workspace, how far it is from the middle of its monitor, in thousandths of the way to the next one.
    rows: BTreeMap<(usize, u32), Spring>,
    cards: BTreeMap<Id, (Spring, Spring)>,
    labels: BTreeMap<Id, String>,
    typed: String,
    hand: Option<Hand>,
    /// Where the carried window would go, on a workspace shown.
    hint: Option<(usize, usize, Rect)>,
    gap: Option<(usize, usize)>,
    /// A window just let go, and where its corner was: it slides from there.
    landing: Option<(Id, i32, i32)>,
}

fn near(v: f64) -> i32 {
    if v < 0.0 { (v - 0.5) as i32 } else { (v + 0.5) as i32 }
}

/// The names of `n` cards: one key each, and two when there are more cards than keys, from the last key backwards.
pub fn labels(n: usize) -> Vec<String> {
    let keys: Vec<char> = KEYS.chars().collect();
    let all = keys.len();
    let (mut len, mut whole) = (1, all);
    while whole < n && len < 4 {
        (len, whole) = (len + 1, whole * all);
    }
    // As many short names as possible: each key given up at a level opens `all` longer ones.
    fn fill(prefix: &str, n: usize, room: usize, keys: &[char], out: &mut Vec<String>) {
        let all = keys.len();
        if n <= all {
            out.extend(keys[..n].iter().map(|c| format!("{prefix}{c}")));
            return;
        }
        let each = room / all;
        let mut split = 1;
        while all - split + split * each < n && split < all {
            split += 1;
        }
        let mut left = n - (all - split);
        out.extend(keys[..all - split].iter().map(|c| format!("{prefix}{c}")));
        // The last key first.
        for c in keys[all - split..].iter().rev() {
            let m = left.min(each);
            fill(&format!("{prefix}{c}"), m, each, keys, out);
            left -= m;
        }
    }
    let mut out = Vec::new();
    fill("", n.min(whole), whole, &keys, &mut out);
    out
}

impl Over {
    pub fn new(scene: Scene) -> Over {
        let mut o = Over {
            scene: Scene::default(),
            open: Spring::new(0.0),
            rows: BTreeMap::new(),
            cards: BTreeMap::new(),
            labels: BTreeMap::new(),
            typed: String::new(),
            hand: None,
            hint: None,
            gap: None,
            landing: None,
        };
        o.open.to = 1000.0;
        o.update(scene);
        o
    }

    /// Straight to the end of every movement.
    pub fn settle(&mut self) {
        let all = self.rows.values_mut().chain(self.cards.values_mut().flat_map(|c| [&mut c.0, &mut c.1]));
        all.chain([&mut self.open]).for_each(|s| (s.pos, s.vel) = (s.to, 0.0));
    }

    pub fn open(&mut self, on: bool) {
        self.open.to = if on { 1000.0 } else { 0.0 };
        if !on {
            (self.hint, self.gap, self.hand) = (None, None, None);
            self.typed.clear();
        }
    }

    pub fn has(&self, id: Id) -> bool {
        self.cards.contains_key(&id)
    }

    pub fn opening(&self) -> bool {
        self.open.to > 0.0
    }

    /// Nothing is left of it on the screen.
    pub fn gone(&self) -> bool {
        self.open.to == 0.0 && self.open.pos == 0.0
    }

    /// Advances by `dt` seconds. False once nothing moves.
    pub fn step(&mut self, dt: f64) -> bool {
        let mut more = self.open.step(dt);
        for s in self.rows.values_mut() {
            more |= s.step(dt);
        }
        for (x, y) in self.cards.values_mut() {
            more |= x.step(dt) | y.step(dt);
        }
        more
    }

    /// Takes the new state of things. What is already there slides to its place.
    pub fn update(&mut self, scene: Scene) {
        let air = scene.air.map(|a| a.0);
        self.rows.retain(|(o, key), _| scene.screens.get(*o).is_some_and(|m| m.rows.iter().any(|r| r.key == *key)));
        self.cards.retain(|id, _| scene.cards().any(|c| c.id == *id));
        for (o, m) in scene.screens.iter().enumerate() {
            for (n, r) in m.rows.iter().enumerate() {
                let to = (n as f64 - m.active as f64) * 1000.0;
                self.rows.entry((o, r.key)).or_insert(Spring::with(to, OMEGA_1000)).to = to;
            }
        }
        self.scene = scene;
        let landing = self.landing.take_if(|l| Some(l.0) != air);
        let mut found = Vec::new();
        for (o, m) in self.scene.screens.iter().enumerate() {
            for (n, r) in m.rows.iter().enumerate() {
                for c in &r.cards {
                    // From where it was let go, seen from its new workspace.
                    let from = landing.filter(|l| l.0 == c.id).map(|l| self.back(o, n, l.1, l.2));
                    found.push((c.id, c.r, from));
                }
            }
        }
        for (id, r, from) in found {
            let (x, y) = (r.l as f64, r.t as f64);
            let (sx, sy) = self.cards.entry(id).or_insert((Spring::new(x), Spring::new(y)));
            if let Some((fx, fy)) = from {
                (*sx, *sy) = (Spring::new(fx), Spring::new(fy));
            }
            (sx.to, sy.to) = (x, y);
        }
        if air.is_none() {
            (self.hint, self.gap) = (None, None);
        }
        self.name();
    }

    /// Names every card at first, from the shown workspace of the monitor with the keyboard. They keep it after that,
    /// unless there are not enough for the new ones.
    fn name(&mut self) {
        let air = self.scene.air.map(|a| a.0);
        let ids = self.order();
        self.labels.retain(|id, _| ids.contains(id) || Some(*id) == air);
        let new: Vec<Id> = ids.iter().copied().filter(|id| !self.labels.contains_key(id)).collect();
        if new.is_empty() {
            return;
        }
        let names = labels(ids.len() + air.is_some() as usize);
        let free: Vec<&String> = names.iter().filter(|n| !self.labels.values().any(|l| l == *n)).collect();
        if self.labels.values().all(|l| names.contains(l)) && free.len() >= new.len() {
            new.iter().zip(free).for_each(|(id, n)| _ = self.labels.insert(*id, n.clone()));
        } else {
            self.typed.clear();
            self.labels = ids.into_iter().chain(air).zip(names).collect();
        }
    }

    fn order(&self) -> Vec<Id> {
        let s = &self.scene;
        let screens = core::iter::once(s.focused).chain((0..s.screens.len()).filter(|&o| o != s.focused));
        let mut out = Vec::new();
        for m in screens.map(|o| &s.screens[o]) {
            let rows = core::iter::once(m.active).chain((0..m.rows.len()).filter(|&n| n != m.active));
            out.extend(rows.filter_map(|n| m.rows.get(n)).flat_map(|r| &r.cards).filter(|c| !c.hidden).map(|c| c.id));
        }
        out
    }

    // ---- where things are ----

    /// How far it is open, and how big things are then.
    fn zoom(&self) -> (f64, f64) {
        let p = (self.open.pos / 1000.0).clamp(0.0, 1.0);
        (p, 1.0 - (1.0 - ZOOM) * p)
    }

    /// The top left corner of a workspace, from its monitor's.
    fn corner(&self, o: usize, n: usize) -> (f64, f64) {
        let (m, (_, z)) = (&self.scene.screens[o], self.zoom());
        let (w, h) = (m.at.w() as f64, m.at.h() as f64);
        let off = self.rows.get(&(o, m.rows[n].key)).map_or(0.0, |s| s.pos / 1000.0);
        ((w - w * z) / 2.0, (h - h * z) / 2.0 + off * h * (1.0 + APART) * z)
    }

    fn row(&self, o: usize, n: usize) -> Rect {
        let (m, (_, z), (x, y)) = (&self.scene.screens[o], self.zoom(), self.corner(o, n));
        Rect::new(near(x), near(y), near(x + m.at.w() as f64 * z), near(y + m.at.h() as f64 * z))
    }

    /// A part of a workspace, on the screen.
    fn shown(&self, o: usize, n: usize, x: f64, y: f64, w: i32, h: i32) -> Rect {
        let ((_, z), (cx, cy)) = (self.zoom(), self.corner(o, n));
        Rect::new(near(cx + x * z), near(cy + y * z), near(cx + (x + w as f64) * z), near(cy + (y + h as f64) * z))
    }

    fn card(&self, o: usize, n: usize, c: &Card) -> Rect {
        let (x, y) = self.cards.get(&c.id).map_or((c.r.l as f64, c.r.t as f64), |s| (s.0.pos, s.1.pos));
        self.shown(o, n, x, y, c.r.w(), c.r.h())
    }

    /// A point of Windows' map, as a place on a workspace shown.
    fn back(&self, o: usize, n: usize, x: i32, y: i32) -> (f64, f64) {
        let (m, (_, z), (cx, cy)) = (&self.scene.screens[o], self.zoom(), self.corner(o, n));
        (((x - m.at.l) as f64 - cx) / z, ((y - m.at.t) as f64 - cy) / z)
    }

    fn at(&self, x: i32, y: i32) -> Option<usize> {
        self.scene.screens.iter().position(|m| m.at.has(x, y))
    }

    /// The workspace at this height, or the space before it.
    fn level(&self, o: usize, y: i32) -> Spot {
        let m = &self.scene.screens[o];
        for n in 0..m.rows.len() {
            let r = self.row(o, n);
            if y - m.at.t < r.t {
                return Spot::Gap(o, n);
            }
            if y - m.at.t < r.b {
                return Spot::Row(o, n);
            }
        }
        // Under the last one, which is always empty.
        Spot::Row(o, m.rows.len() - 1)
    }

    pub fn spot(&self, x: i32, y: i32) -> Spot {
        let Some(o) = self.at(x, y) else { return Spot::Edge };
        let m = &self.scene.screens[o];
        let (px, py) = (x - m.at.l, y - m.at.t);
        for n in 0..m.rows.len() {
            for c in m.rows[n].cards.iter().rev().filter(|c| !c.hidden) {
                let r = self.card(o, n, c);
                if r.has(px, py) {
                    let d = self.dot(&r, m);
                    // A little more than what is seen, it is small.
                    let near = Rect::new(d.l - 3, d.t - 3, d.r + 3, d.b + 3).has(px, py);
                    return if near { Spot::Close(c.id) } else { Spot::Card(c.id) };
                }
            }
        }
        let r = self.row(o, m.active.min(m.rows.len() - 1));
        if px < r.l || px >= r.r { Spot::Edge } else { self.level(o, y) }
    }

    /// The part of a window on which its badge and its dot are: what the bar and the edges leave of it, if that is enough.
    fn clear(&self, r: &Rect, m: &Screen) -> Rect {
        let c = Rect::new(r.l.max(0), r.t.max(m.top), r.r.min(m.at.w()), r.b);
        let (wide, high) = (c.w() > whole(BADGE_SIZE + DOT + 3.0 * INSIDE, m.k), c.h() > whole(BADGE_SIZE + 2.0 * INSIDE, m.k));
        Rect::new(if wide { c.l } else { r.l }, if high { c.t } else { r.t }, if wide { c.r } else { r.r }, r.b)
    }

    fn dot(&self, r: &Rect, m: &Screen) -> Rect {
        let (i, d, r) = (whole(INSIDE, m.k), whole(DOT, m.k), self.clear(r, m));
        Rect::at(r.r - i - d, r.t + i, d, d)
    }

    // ---- keyboard and mouse ----

    /// A digit of a label.
    pub fn digit(&mut self, c: char) -> Say {
        self.typed.push(c);
        if let Some(id) = self.labels.iter().find(|l| *l.1 == self.typed).map(|l| *l.0) {
            self.typed.clear();
            return Say::Focus(id);
        }
        if !self.labels.values().any(|l| l.starts_with(&self.typed)) {
            self.typed.pop();
            return Say::Nothing;
        }
        Say::Draw
    }

    pub fn key(&mut self, k: Key, _: Mods) -> Say {
        match k {
            Key::Escape if self.carries() => {
                self.hand = None;
                Say::Back
            }
            Key::Escape if self.typed.is_empty() => Say::Shut,
            Key::Escape => {
                self.typed.clear();
                Say::Draw
            }
            Key::Back => self.typed.pop().map_or(Say::Nothing, |_| Say::Draw),
            Key::Enter => Say::Shut,
            Key::Left | Key::Right | Key::Up | Key::Down => Say::Arrow(k),
            _ => Say::Nothing,
        }
    }

    pub fn carries(&self) -> bool {
        self.hand.as_ref().is_some_and(|h| matches!(h.what, Hold::Air(..)))
    }

    /// True while a button is down: the mouse is followed wherever it goes.
    pub fn held(&self) -> bool {
        self.hand.is_some()
    }

    pub fn press(&mut self, x: i32, y: i32, left: bool) -> Say {
        if self.hand.is_some() || !self.opening() {
            return Say::Nothing;
        }
        let what = match (self.spot(x, y), left) {
            (Spot::Card(id), true) => Hold::Card(id),
            (s, true) => Hold::Spot(s),
            (Spot::Card(id) | Spot::Close(id), false) => Hold::Pan(Some(id), 0, 0),
            (_, false) => Hold::Pan(None, 0, 0),
        };
        self.hand = Some(Hand { from: (x, y), at: (x, y), what });
        Say::Nothing
    }

    pub fn moved(&mut self, x: i32, y: i32) -> Say {
        let Some(h) = &mut self.hand else { return Say::Nothing };
        h.at = (x, y);
        let (what, (fx, fy)) = (h.what, h.from);
        let o = self.at(fx, fy).unwrap_or(0);
        let k = self.scene.screens[o].k as f64;
        let (dx, dy) = ((x - fx) as f64 / k, (y - fy) as f64 / k);
        let hand = |s: &mut Self, w: Hold| s.hand = Some(Hand { from: (fx, fy), at: (x, y), what: w });
        match what {
            Hold::Card(id) if dx * dx + dy * dy > 64.0 => {
                let m = &self.scene.screens[o];
                let place = m.rows.iter().enumerate().find_map(|(n, r)| r.cards.iter().find(|c| c.id == id).map(|c| self.card(o, n, c)));
                let Some(r) = place else { return Say::Nothing };
                let (gx, gy) = (fx - m.at.l - r.l, fy - m.at.t - r.t);
                hand(self, Hold::Air(gx, gy));
                Say::Lift(id)
            }
            Hold::Air(..) => self.above(),
            Hold::Pan(_, across, down) => {
                // Content follows the pointer: down shows what is above.
                let turns = |d: f64, first: f64, each: f64| if d.abs() < first { 0 } else { (((d.abs() - first) / each) as i32 + 1) * if d < 0.0 { 1 } else { -1 } };
                let (a, d) = (turns(dx, 60.0, 340.0), turns(dy, 108.0, 108.0));
                if d != down {
                    hand(self, Hold::Pan(None, across, down + (d - down).signum()));
                    Say::Step(o, (d - down).signum())
                } else if a != across && d == 0 {
                    hand(self, Hold::Pan(None, across + (a - across).signum(), down));
                    Say::Side(o, (a - across).signum())
                } else {
                    Say::Nothing
                }
            }
            _ => Say::Nothing,
        }
    }

    /// Says what the carried window is above.
    fn above(&mut self) -> Say {
        let Some(Hand { at: (x, y), what: Hold::Air(..), .. }) = self.hand else { return Say::Nothing };
        let Some(o) = self.at(x, y) else { return Say::Nothing };
        let l = self.level(o, y);
        self.gap = if let Spot::Gap(o, n) = l { Some((o, n)) } else { None };
        match l {
            Spot::Row(o, n) => {
                let (px, py) = self.back(o, n, x, y);
                Say::Above(o, n, near(px), near(py))
            }
            _ => {
                self.hint = None;
                Say::Draw
            }
        }
    }

    /// The window manager's answer: where the carried window would go.
    pub fn hint(&mut self, o: usize, n: usize, r: Option<Rect>) {
        self.hint = r.filter(|_| self.carries() && self.gap.is_none()).map(|r| (o, n, r));
    }

    pub fn release(&mut self, x: i32, y: i32, left: bool) -> Say {
        let Some(h) = self.hand.take() else { return Say::Nothing };
        match h.what {
            Hold::Card(id) if left => Say::Focus(id),
            Hold::Spot(s) if left => match s {
                Spot::Close(id) if self.spot(x, y) == s => Say::Close(id),
                Spot::Row(o, n) if self.spot(x, y) == s => Say::Go(o, n),
                _ => Say::Nothing,
            },
            Hold::Air(gx, gy) if left => {
                let (cx, cy) = (x - gx, y - gy);
                self.landing = self.scene.air.map(|a| (a.0, cx, cy));
                let Some(o) = self.at(x, y) else { return Say::Back };
                match self.level(o, y) {
                    Spot::Gap(o, n) => Say::Between(o, n),
                    Spot::Row(o, n) => {
                        let ((ax, ay), (bx, by)) = (self.back(o, n, x, y), self.back(o, n, cx, cy));
                        Say::Drop(o, n, (near(ax), near(ay)), (near(bx), near(by)))
                    }
                    _ => Say::Back,
                }
            }
            Hold::Pan(Some(id), ..) if !left => Say::Close(id),
            _ => Say::Nothing,
        }
    }

    /// Another program took the mouse.
    pub fn lost(&mut self) -> Say {
        let air = self.carries();
        self.hand = None;
        if air { Say::Back } else { Say::Nothing }
    }

    pub fn wheel(&self, x: i32, y: i32, up: bool, shift: bool) -> Say {
        let by = if up { -1 } else { 1 };
        match self.at(x, y) {
            Some(o) if shift => Say::Side(o, by),
            Some(o) => Say::Step(o, by),
            None => Say::Nothing,
        }
    }

    // ---- the picture ----

    /// Everything on monitor `o`, from back to front. What is out of sight is there too, at 0: the list only changes with the
    /// windows, not while they move.
    pub fn layers(&self, o: usize, s: &Sheet) -> Vec<Layer> {
        let m = &self.scene.screens[o];
        let (p, z) = self.zoom();
        let screen = Rect::at(0, 0, m.at.w(), m.at.h());
        let mut out = Vec::new();
        let mut put = |src: Src, from: Rect, to: Rect, alpha: f64| {
            let alpha = near(alpha * 255.0) as u8;
            let seen = alpha > 0 && to.w() > 0 && to.h() > 0 && to.hits(&screen);
            out.push(if seen { Layer { src, from, to, alpha } } else { Layer { src, from: Rect::default(), to: Rect::default(), alpha: 0 } });
        };
        let back = s.get(Piece::Back);
        put(Src::Desk, screen, screen, if p < 1.0 || back.is_none() { 1.0 } else { 0.0 });
        if let Some(b) = back {
            // Windows may enlarge it without smoothing. Laid four times, a pixel further each time, its squares do not show.
            for (i, by) in [0, -2, -1, 1].into_iter().enumerate() {
                put(Src::Sheet, b, screen.shift(by, by), p / (i + 1) as f64);
            }
        }
        let mut corner = 0;
        for (n, row) in m.rows.iter().enumerate() {
            let r = self.row(o, n);
            if let Some(d) = s.get(Piece::Shade) {
                // Its corners as they are, its sides as long as needed.
                let (far, n) = (near((FAR * m.k) as f64), (d.w() - 2) / 2);
                let cut = |a: i32, b: i32| [(a, a + n), (a + n, b - n), (b - n, b)];
                let (fx, fy) = (cut(d.l, d.r), cut(d.t, d.b));
                let (tx, ty) = (cut(r.l - far, r.r + far), cut(r.t - far, r.b + far));
                for i in [0, 1, 2, 3, 5, 6, 7, 8] {
                    let of = |x: &[(i32, i32); 3], y: &[(i32, i32); 3]| Rect::new(x[i % 3].0, y[i / 3].0, x[i % 3].1, y[i / 3].1);
                    put(Src::Sheet, of(&fx, &fy), of(&tx, &ty), p);
                }
            }
            put(Src::Desk, screen, r, 1.0);
            let there = r.hits(&screen) && corner < SLOTS;
            for (i, to) in self.round(&r, m.k).into_iter().enumerate() {
                let from = s.get(Piece::Corner(if there { corner } else { 0 }, i as u8)).unwrap_or_default();
                put(Src::Sheet, from, to, if there { 1.0 } else { 0.0 });
            }
            corner += r.hits(&screen) as u8;
            for c in row.cards.iter().filter(|c| !c.hidden) {
                let r = self.card(o, n, c);
                let tone = if c.id != row.focus { 2 } else { (n != m.active || o != self.scene.focused) as usize };
                self.window(c.id, &r, tone, m, s, z, 1.0, &mut put);
                let (i, seen) = (whole(INSIDE, m.k), self.clear(&r, m));
                let label = self.labels.get(&c.id).is_some_and(|l| l.starts_with(&self.typed));
                if let Some(b) = s.get(Piece::Badge(c.id)) {
                    put(Src::Sheet, b, Rect::at(seen.l + i, seen.t + i, b.w(), b.h()), if label { p } else { 0.0 });
                }
                if let Some(t) = s.get(Piece::Title(c.id)) {
                    put(Src::Sheet, t, Rect::at((r.l + r.r - t.w()) / 2, r.b - i - t.h(), t.w(), t.h()), p);
                }
                if let Some(d) = s.get(Piece::Dot) {
                    put(Src::Sheet, d, self.dot(&r, m), p);
                }
            }
        }
        if let Some(b) = s.get(Piece::Hint) {
            let hint = self.hint.filter(|h| h.0 == o).map(|(_, n, r)| self.shown(o, n, r.l as f64, r.t as f64, r.w(), r.h()));
            put(Src::Sheet, b, hint.unwrap_or_default(), 1.0);
            let bar = self.gap.filter(|g| g.0 == o).map(|(_, n)| {
                let (r, gap) = (self.row(o, n), m.at.h() as f64 * APART * z);
                let (mid, half) = (r.t as f64 - gap / 2.0, gap / 8.0);
                Rect::new(r.l, near(mid - half), r.r, near(mid + half))
            });
            put(Src::Sheet, b, bar.unwrap_or_default(), 1.0);
        }
        if let (Some(Hand { at, what: Hold::Air(gx, gy), .. }), Some((id, w, h))) = (&self.hand, self.scene.air) {
            let (w, h) = (near(w as f64 * z), near(h as f64 * z));
            let r = Rect::at(at.0 - gx - m.at.l, at.1 - gy - m.at.t, w, h);
            self.window(id, &r, 2, m, s, z, AIR, &mut put);
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn window(&self, id: Id, r: &Rect, tone: usize, m: &Screen, s: &Sheet, z: f64, alpha: f64, put: &mut impl FnMut(Src, Rect, Rect, f64)) {
        if let Some(c) = s.get(Piece::Border(tone as u8)) {
            // Four sides, so that nothing of it shows through the window. A bit under it too: the edge that Windows draws
            // around windows is missing from their miniatures.
            let (b, i) = (near(2.0 * m.k as f64 * z).max(1), near(m.k as f64 * z).max(1));
            let (l, t, e, d) = (r.l - b, r.t - b, r.r + b, r.b + b);
            for side in [Rect::new(l, t, e, r.t + i), Rect::new(l, r.b - i, e, d), Rect::new(l, r.t + i, r.l + i, r.b - i), Rect::new(r.r - i, r.t + i, e, r.b - i)] {
                put(Src::Sheet, c, side, alpha);
            }
        }
        put(Src::Win(id), Rect::default(), *r, alpha);
    }

    /// The corners cut off a workspace: top left, top right, bottom left, bottom right.
    fn round(&self, r: &Rect, k: f32) -> [Rect; 4] {
        let c = whole(ROUND, k);
        [Rect::at(r.l, r.t, c, c), Rect::at(r.r - c, r.t, c, c), Rect::at(r.l, r.b - c, c, c), Rect::at(r.r - c, r.b - c, c, c)]
    }

    /// Makes what the sheet of monitor `o` lacks. `title` finds a window's.
    pub fn furnish(&self, o: usize, s: &mut Sheet, f: &Fonts, title: &mut dyn FnMut(Id) -> String) {
        let (m, k) = (&self.scene.screens[o], self.scene.screens[o].k);
        let c = whole(ROUND, k);
        for i in 0..3 {
            s.want(Piece::Border(i), 4, 4);
        }
        s.want(Piece::Hint, 4, 4);
        s.want(Piece::Dot, whole(DOT, k), whole(DOT, k));
        // Around a workspace just large enough for its sides not to feel each other.
        let shade = 2 * (near((FAR * k) as f64) + whole(FAR + FALL, k)) + 2;
        s.want(Piece::Shade, shade, shade);
        for n in 0..SLOTS {
            for i in 0..4 {
                s.want(Piece::Corner(n, i), c, c);
            }
        }
        let ids: Vec<Id> = m.rows.iter().flat_map(|r| &r.cards).map(|c| c.id).collect();
        s.keep(|p| !matches!(p, Piece::Badge(id) | Piece::Title(id) if !ids.contains(id)));
        for c in m.rows.iter().flat_map(|r| &r.cards).filter(|c| !c.hidden) {
            if let Some(l) = self.labels.get(&c.id) {
                let w = f.width(Face::Digits, l, DIGIT * k) + 16.0 * k;
                let typed = if l.starts_with(&self.typed) { self.typed.len() as u64 } else { 0 };
                s.text(Piece::Badge(c.id), (w as i32).max(whole(BADGE_SIZE, k)), whole(BADGE_SIZE, k), l, typed);
            }
            let most = near(c.r.w() as f64 * ZOOM) - 2 * whole(INSIDE, k);
            let pad = 6.0 * k;
            let t = title(c.id);
            let t = f.fit(Face::Regular, &t, TITLE * k, most as f32 - 2.0 * pad);
            if t.is_empty() || most < whole(PILL, k) {
                s.drop(Piece::Title(c.id));
            } else {
                let w = ceil(f.width(Face::Regular, &t, TITLE * k) + 2.0 * pad) as i32;
                s.text(Piece::Title(c.id), w.min(most), whole(PILL, k), &t, 0);
            }
        }
    }

    /// Draws what is new on the sheet, and the corners, which hide a bit of whatever lies behind them. Returns what changed.
    pub fn draw(&self, o: usize, s: &mut Sheet, f: &mut Fonts, px: &mut [u32]) -> Option<Rect> {
        let m = &self.scene.screens[o];
        let (k, w, h) = (m.k, s.w, s.h);
        let mut all: Option<Rect> = None;
        let mut grow = |r: Rect| all = Some(all.map_or(r, |a| Rect::new(a.l.min(r.l), a.t.min(r.t), a.r.max(r.r), a.b.max(r.b))));
        let fresh = core::mem::take(&mut s.fresh);
        for p in fresh {
            let Some(at) = s.get(p) else { continue };
            let room = Rect::new((at.l - 1).max(0), (at.t - 1).max(0), at.r + 1, at.b + 1);
            for y in room.t..room.b.min(h) {
                px[(y * w + room.l) as usize..(y * w + room.r.min(w)) as usize].fill(0);
            }
            let b = r(at.l as f32, at.t as f32, at.w() as f32, at.h() as f32);
            let mut c = Canvas::new(px, w, h);
            match p {
                Piece::Border(i) => c.fill(b.inset(-1.0), 0.0, BORDER[i as usize], 1.0),
                Piece::Hint => c.fill(b.inset(-1.0), 0.0, HINT, 0.5),
                Piece::Dot => c.fill(b, b.w / 2.0, RED, 0.85),
                Piece::Badge(id) => {
                    let Some(l) = self.labels.get(&id) else { continue };
                    c.fill(b, INSIDE * k, BADGE, 1.0);
                    let size = DIGIT * k;
                    let (x, y) = (b.cx() - f.width(Face::Digits, l, size) / 2.0, b.y + 28.0 * k);
                    let done = if l.starts_with(&self.typed) { self.typed.len() } else { 0 };
                    let dx = c.text(f, Face::Digits, size, &l[..done], x, y, TEXT, 1.0);
                    c.text(f, Face::Digits, size, &l[done..], x + dx, y, ACCENT, 1.0);
                }
                Piece::Title(_) => {
                    let t = s.words.get(&p).map(|t| t.0.clone()).unwrap_or_default();
                    c.fill(b, 5.0 * k, DARK, 1.0);
                    let size = TITLE * k;
                    c.text(f, Face::Regular, size, &t, b.x + 6.0 * k, b.cy() + f.face(Face::Regular).cap_height(size) / 2.0, TEXT, 1.0);
                }
                Piece::Shade => {
                    let far = near((FAR * k) as f64) as f32;
                    let len = b.w - 2.0 * far;
                    let along = |v: f32| bell((v - far - FALL * k) / (SOFT * k)) - bell((v - far - FALL * k - len) / (SOFT * k));
                    c.each(&b, |x, y, p| *p = ink(0, 0.5 * along(x - b.x) * along(y - b.y)));
                }
                Piece::Corner(..) => continue,
                Piece::Back => continue,
            }
            grow(room);
        }
        // The corners, for where the workspaces are now.
        let (screen, mut slot) = (Rect::at(0, 0, m.at.w(), m.at.h()), 0);
        let Some(back) = s.get(Piece::Back) else { return all };
        let (p, _) = self.zoom();
        for n in 0..m.rows.len() {
            let row = self.row(o, n);
            if !row.hits(&screen) {
                continue;
            }
            let key = (row.l, row.t, row.b, near(p * 255.0));
            if slot >= SLOTS as usize || s.cut[slot] == key {
                slot += 1;
                continue;
            }
            s.cut[slot] = key;
            let b = r(row.l as f32, row.t as f32, row.w() as f32, row.h() as f32);
            let rad = ROUND * k * p as f32;
            let along = |v: f32, len: f32| bell((v - FALL * k) / (SOFT * k)) - bell((v - FALL * k - len) / (SOFT * k));
            for (i, to) in self.round(&row, k).into_iter().enumerate() {
                let Some(at) = s.get(Piece::Corner(slot as u8, i as u8)) else { continue };
                for y in 0..to.h() {
                    for x in 0..to.w() {
                        let (gx, gy) = (to.l + x, to.t + y);
                        let (fx, fy) = (gx as f32 + 0.5, gy as f32 + 0.5);
                        let cut = (0.5 + distance(fx, fy, &b, &[rad; 4])).clamp(0.0, 1.0);
                        let dst = ((at.t + y) * w + at.l + x) as usize;
                        px[dst] = if cut <= 0.0 {
                            0
                        } else {
                            // As the four layers show it.
                            let under = [0, 1, 2, 3].map(|i| {
                                let sx = (back.l + (gx + 2 - i) / SMALLER).clamp(back.l, back.r - 1);
                                let sy = (back.t + (gy + 2 - i) / SMALLER).clamp(back.t, back.b - 1);
                                px[(sy * w + sx) as usize]
                            });
                            let dark = (1.0 - 0.5 * along(fx - b.x, b.w) * along(fy - b.y, b.h) * p as f32) / 4.0;
                            let ch = |s: u32| (under.iter().map(|u| u >> s & 255).sum::<u32>() as f32 * dark + 0.5) as u32;
                            ink(ch(16) << 16 | ch(8) << 8 | ch(0), cut)
                        };
                    }
                }
                grow(at);
            }
            slot += 1;
        }
        all
    }
}

fn whole(v: f32, k: f32) -> i32 {
    floor(v * k + 0.5) as i32
}

/// The part of a Gauss curve left of `v`.
pub(crate) fn bell(v: f32) -> f32 {
    // Abramowitz and Stegun 26.2.17.
    let a = if v < 0.0 { -v } else { v } as f64;
    let t = 1.0 / (1.0 + 0.2316419 * a);
    let q = 0.3989423 * exp_neg(a * a / 2.0) * t * (0.3193815 + t * (-0.3565638 + t * (1.7814779 + t * (-1.821256 + t * 1.3302744))));
    (if v < 0.0 { q } else { 1.0 - q }) as f32
}

// ---- the sheet of small things ----

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Piece {
    /// The desktop, blurred.
    Back,
    /// Of the window with the keyboard, of those that had it on another workspace, of the others.
    Border(u8),
    Hint,
    Dot,
    Shade,
    /// The nth workspace on the screen, and which corner.
    Corner(u8, u8),
    Badge(Id),
    Title(Id),
}

/// One picture that holds them all, each at its place. New ones go below: what is there stays where it is.
#[derive(Default)]
pub struct Sheet {
    pub w: i32,
    pub h: i32,
    places: BTreeMap<Piece, Rect>,
    /// What is written on those that have words, to know when it changes.
    words: BTreeMap<Piece, (String, u64)>,
    fresh: Vec<Piece>,
    /// Where the next one goes, and the height of its line.
    x: i32,
    y: i32,
    line: i32,
    cut: [(i32, i32, i32, i32); SLOTS as usize],
}

impl Sheet {
    /// `back`: the size of the blurred desktop, which the caller puts in the top left corner.
    pub fn new(back: Option<(i32, i32)>, w: i32) -> Sheet {
        let mut s = Sheet { w: w.max(back.map_or(0, |b| b.0) + 2), cut: [(i32::MIN, 0, 0, 0); SLOTS as usize], ..Sheet::default() };
        if let Some((w, h)) = back {
            s.places.insert(Piece::Back, Rect::at(1, 1, w, h));
            (s.y, s.h) = (h + 2, h + 2);
        }
        s
    }

    pub fn get(&self, p: Piece) -> Option<Rect> {
        self.places.get(&p).copied()
    }

    /// With an empty line around, so that nothing of the neighbours shows when it is stretched.
    fn want(&mut self, p: Piece, w: i32, h: i32) {
        if self.places.get(&p).is_some_and(|r| (r.w(), r.h()) == (w, h)) {
            return;
        }
        let w = w.min(self.w - 2);
        if self.x + w + 2 > self.w {
            (self.x, self.y, self.line) = (0, self.y + self.line, 0);
        }
        self.places.insert(p, Rect::at(self.x + 1, self.y + 1, w, h));
        (self.x, self.line) = (self.x + w + 2, self.line.max(h + 2));
        self.h = self.h.max(self.y + self.line);
        self.fresh.push(p);
    }

    fn text(&mut self, p: Piece, w: i32, h: i32, t: &str, mark: u64) {
        let same = self.words.get(&p).is_some_and(|o| o.0 == t && o.1 == mark);
        if !same {
            self.words.insert(p, (t.to_string(), mark));
        }
        let before = self.fresh.len();
        self.want(p, w, h);
        if !same && self.fresh.len() == before {
            self.fresh.push(p);
        }
    }

    fn drop(&mut self, p: Piece) {
        self.places.remove(&p);
        self.words.remove(&p);
    }

    fn keep(&mut self, f: impl Fn(&Piece) -> bool) {
        self.places.retain(|p, _| f(p));
        self.words.retain(|p, _| f(p));
    }

    /// Puts the blurred desktop in its corner, its edges repeated around it.
    pub fn lay(&self, back: &Picture, px: &mut [u32]) {
        for y in 0..back.h + 2 {
            let from = ((y - 1).clamp(0, back.h - 1) * back.w) as usize;
            for x in 0..back.w + 2 {
                px[(y * self.w + x) as usize] = back.px[from + (x - 1).clamp(0, back.w - 1) as usize];
            }
        }
    }
}

/// The desktop behind the overview, from a picture of it `SMALLER` times smaller: blurred, a bit darker and tinted.
pub fn backdrop(p: &Picture, k: f32) -> Picture {
    let sigma = 1.52 * k;
    let n = ceil(sigma * 3.0) as i32;
    let mut g: Vec<f32> = (-n..=n).map(|i| exp_neg((i * i) as f64 / (2.0 * sigma as f64 * sigma as f64)) as f32).collect();
    let sum: f32 = g.iter().sum();
    g.iter_mut().for_each(|v| *v /= sum);
    let (w, h) = (p.w, p.h);
    let mut a: Vec<[f32; 3]> = p.px.iter().map(|c| [(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32]).collect();
    let mut line = Vec::new();
    // Across, then down.
    for (count, len, step, next) in [(h, w, 1, w), (w, h, w, 1)] {
        for i in 0..count {
            let at = |j: i32| (i * next + j * step) as usize;
            line.clear();
            line.extend((0..len).map(|j| a[at(j)]));
            for j in 0..len {
                let mut s = [0.0f32; 3];
                for (m, g) in g.iter().enumerate() {
                    let v = &line[(j + m as i32 - n).clamp(0, len - 1) as usize];
                    (0..3).for_each(|c| s[c] += v[c] * g);
                }
                a[at(j)] = s;
            }
        }
    }
    const TINT: [f32; 3] = [16.0, 16.0, 20.0];
    let t = 48.0 / 255.0;
    let px = a.iter().map(|v| {
        // Contrast 0.9 around the middle, brightness 0.9, saturation 1.1.
        let v = v.map(|v| v * 0.9 - 0.05 * 255.0);
        let grey = v[0] * 0.2126 + v[1] * 0.7152 + v[2] * 0.0722;
        let c = |i: usize| (((grey + (v[i] - grey) * 1.1).clamp(0.0, 255.0)) * (1.0 - t) + TINT[i] * t + 0.5) as u32;
        0xFF00_0000 | c(0) << 16 | c(1) << 8 | c(2)
    });
    Picture { w, h, px: px.collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn card(id: Id, l: i32, w: i32) -> Card {
        Card { id, r: Rect::at(l, 44, w, 1386), hidden: false }
    }

    /// The desk of the photograph: three workspaces and the empty one.
    fn scene(active: usize) -> Scene {
        let rows = vec![
            Row { key: 1, focus: 3, cards: vec![card(1, -1266, 1264), card(2, 10, 1264), card(3, 1286, 1264)] },
            Row { key: 2, focus: 4, cards: vec![card(4, 648, 1264)] },
            Row { key: 3, focus: 6, cards: vec![card(5, 10, 1264), card(6, 1286, 1264)] },
            Row { key: 4, focus: 0, cards: vec![] },
        ];
        Scene { screens: vec![Screen { at: Rect::at(0, 0, 2560, 1440), k: 1.0, top: 34, active, rows }], focused: 0, air: None }
    }

    fn open(active: usize) -> Over {
        let mut o = Over::new(scene(active));
        o.settle();
        o
    }

    #[test]
    fn the_scene_survives_the_trip() {
        let mut s = scene(1);
        (s.air, s.screens[0].k, s.screens[0].active) = (Some((9, 800, 600)), 1.5, 2);
        s.screens[0].rows[0].cards[0].hidden = true;
        assert_eq!(Scene::read(&s.write()), Some(s));
        assert_eq!(Scene::read("s 0\n"), None);
        assert_eq!(Scene::read("s 0\nm a b"), None);
    }

    #[test]
    fn it_is_where_the_photograph_shows_it() {
        let o = open(1);
        assert_eq!(o.row(0, 1), Rect::new(640, 360, 1920, 1080));
        assert_eq!(o.row(0, 2).t, 1152);
        assert_eq!(o.row(0, 0).b, 288);
        let c = o.scene.screens[0].rows[1].cards[0].clone();
        assert_eq!(o.card(0, 1, &c), Rect::new(964, 382, 1596, 1075));
        // Closed, the shown workspace is the screen itself.
        let o = Over::new(scene(1));
        assert_eq!((o.row(0, 1), o.card(0, 1, &c)), (Rect::at(0, 0, 2560, 1440), c.r));
        assert!(!o.row(0, 2).hits(&Rect::at(0, 0, 2560, 1440)));
    }

    #[test]
    fn names_start_with_the_shown_workspace() {
        let o = open(1);
        let of = |id: Id| o.labels[&id].clone();
        assert_eq!([4, 1, 2, 3, 5, 6].map(of), ["1", "2", "3", "4", "5", "6"]);
        assert_eq!(labels(3), ["1", "2", "3"]);
        // Twelve windows for ten keys: the last key starts the longer names.
        assert_eq!(labels(12)[8..], ["9", "01", "02", "03"]);
        assert_eq!(labels(19).len(), 19);
        assert_eq!(labels(20)[7..10], ["8", "01", "02"]);
        for n in [1, 10, 11, 19, 20, 55, 100, 130] {
            let l = labels(n);
            assert_eq!(l.len(), n);
            // None is the beginning of another.
            assert!(l.iter().enumerate().all(|(i, a)| l.iter().enumerate().all(|(j, b)| i == j || !b.starts_with(a.as_str()))), "{l:?}");
        }
    }

    #[test]
    fn names_stay_when_things_move() {
        let mut o = open(1);
        let mut s = scene(2);
        s.screens[0].rows[2].cards.push(card(7, 2562, 1264));
        s.screens[0].rows[0].cards.remove(0);
        o.update(s);
        assert_eq!((o.labels[&4].as_str(), o.labels[&6].as_str(), o.labels[&7].as_str()), ("1", "6", "2"));
    }

    #[test]
    fn typing_a_name_gives_the_window() {
        let mut o = open(1);
        assert_eq!(o.digit('9'), Say::Nothing);
        assert_eq!(o.digit('5'), Say::Focus(5));
        let mut s = scene(1);
        s.screens[0].rows[3].cards = (20..28).map(|i| card(i, 0, 500)).collect();
        let mut o = Over::new(s);
        assert_eq!(o.digit('0'), Say::Draw);
        assert_eq!(o.key(Key::Escape, Mods::default()), Say::Draw);
        assert_eq!(o.key(Key::Escape, Mods::default()), Say::Shut);
        o.digit('0');
        assert!(matches!(o.digit('2'), Say::Focus(_)));
    }

    #[test]
    fn clicks() {
        let mut o = open(1);
        let mut click = |x, y| {
            o.press(x, y, true);
            o.release(x, y, true)
        };
        assert_eq!(click(1200, 700), Say::Focus(4));
        assert_eq!(click(1583, 395), Say::Close(4));
        assert_eq!(click(700, 700), Say::Go(0, 1));
        assert_eq!(click(200, 700), Say::Nothing);
        assert_eq!(click(1200, 1116), Say::Nothing);
        // A window that hangs out of its workspace, on the left.
        assert_eq!(click(100, 100), Say::Focus(1));
        assert_eq!(o.spot(1200, 1116), Spot::Gap(0, 2));
        o.press(1200, 700, false);
        assert_eq!(o.release(1200, 700, false), Say::Close(4));
    }

    #[test]
    fn the_other_buttons_pan() {
        let mut o = open(1);
        o.press(1200, 700, false);
        assert_eq!(o.moved(1200, 630), Say::Nothing);
        assert_eq!(o.moved(1200, 500), Say::Step(0, 1));
        assert_eq!(o.moved(1200, 500), Say::Nothing);
        assert_eq!(o.moved(1200, 400), Say::Step(0, 1));
        assert_eq!(o.moved(1200, 600), Say::Step(0, -1));
        assert_eq!(o.release(1200, 600, false), Say::Nothing);
        o.press(800, 700, false);
        assert_eq!(o.moved(900, 700), Say::Side(0, -1));
        assert_eq!(o.moved(1100, 700), Say::Nothing);
        assert_eq!(o.moved(1250, 700), Say::Side(0, -1));
    }

    #[test]
    fn a_window_is_carried() {
        let mut o = open(1);
        o.press(1000, 700, true);
        assert_eq!(o.moved(1003, 702), Say::Nothing);
        assert_eq!(o.moved(1100, 600), Say::Lift(4));
        let mut s = scene(1);
        s.screens[0].rows[1].cards.clear();
        s.air = Some((4, 1264, 1386));
        o.update(s);
        // 160 is on the first workspace, 128 px above its bottom.
        assert_eq!(o.moved(1300, 160), Say::Above(0, 0, 1320, 1184));
        o.hint(0, 0, Some(Rect::at(1000, 44, 300, 1386)));
        assert!(o.hint.is_some());
        assert_eq!(o.moved(1300, 320), Say::Draw);
        assert_eq!((o.gap, o.hint), (Some((0, 1)), None));
        o.moved(1300, 160);
        // Its corner stays as far from the pointer as when it was taken: 36 and 318.
        assert_eq!(o.release(1300, 160, true), Say::Drop(0, 0, (1320, 1184), (1248, 548)));
        let mut s = scene(0);
        s.screens[0].rows[1].cards.clear();
        s.screens[0].rows[0].cards.push(card(4, 2562, 1264));
        o.update(s);
        assert_eq!((near(o.cards[&4].0.pos), near(o.cards[&4].1.pos), near(o.cards[&4].0.to)), (1248, 548, 2562));
        assert_eq!(o.labels[&4], "1");
    }

    #[test]
    fn letting_go_of_nothing_is_harmless() {
        let mut o = open(1);
        o.press(1000, 700, true);
        o.moved(1100, 600);
        assert_eq!(o.key(Key::Escape, Mods::default()), Say::Back);
        assert_eq!(o.release(1100, 600, true), Say::Nothing);
        assert_eq!(o.moved(1100, 600), Say::Nothing);
    }

    #[test]
    fn the_sheet_keeps_what_it_has() {
        let (o, f) = (open(1), Fonts::new());
        let mut s = Sheet::new(Some((640, 360)), 640);
        o.furnish(0, &mut s, &f, &mut |id| format!("Window {id}"));
        let (n, before) = (s.fresh.len(), s.places.clone());
        assert!(n == s.places.len() - 1 && s.h > 360);
        for (a, ra) in &s.places {
            assert!(ra.l > 0 && ra.t > 0 && ra.r < s.w && ra.b < s.h, "{a:?} {ra:?}");
            assert!(s.places.iter().all(|(b, rb)| a == b || !ra.hits(rb)), "{a:?} covers something");
        }
        let mut px = vec![0; (s.w * s.h) as usize];
        assert!(o.draw(0, &mut s, &mut Fonts::new(), &mut px).is_some());
        o.furnish(0, &mut s, &f, &mut |id| format!("Window {id}"));
        assert!(s.fresh.is_empty() && o.draw(0, &mut s, &mut Fonts::new(), &mut px).is_none());
        o.furnish(0, &mut s, &f, &mut |id| if id == 5 { "Other".into() } else { format!("Window {id}") });
        assert_eq!(s.fresh, [Piece::Title(5)]);
        assert!(before.iter().all(|(p, r)| *p == Piece::Title(5) || s.places[p] == *r));
    }

    #[test]
    fn moving_does_not_change_the_list() {
        let (mut o, mut f) = (Over::new(scene(1)), Fonts::new());
        let mut s = Sheet::new(Some((640, 360)), 640);
        o.furnish(0, &mut s, &f, &mut |id| format!("Window {id}"));
        let mut px = vec![0; (s.w * s.h) as usize];
        let of = |o: &Over, s: &Sheet| o.layers(0, s).iter().map(|l| l.src).collect::<Vec<_>>();
        let first = of(&o, &s);
        // Closed, only the desktop and the shown workspace are seen.
        assert_eq!(o.layers(0, &s).iter().filter(|l| l.alpha > 0 && matches!(l.src, Src::Win(_))).count(), 1);
        for _ in 0..40 {
            o.step(0.01);
            o.draw(0, &mut s, &mut f, &mut px);
            assert_eq!(of(&o, &s), first);
        }
        o.update(scene(3));
        o.step(0.02);
        assert_eq!(of(&o, &s), first);
        o.settle();
        assert!(o.layers(0, &s).iter().all(|l| l.alpha > 0 || l.to == Rect::default()));
    }

    #[test]
    fn half_of_a_bell() {
        assert!((bell(0.0) - 0.5).abs() < 1e-4 && (bell(1.0) - 0.8413).abs() < 1e-4 && (bell(-2.0) - 0.02275).abs() < 1e-4);
    }
}
