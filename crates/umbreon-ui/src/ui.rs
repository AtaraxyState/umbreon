//! Controls. Nothing is kept between two drawings: each control is drawn where it is asked for and notes where it can be
//! clicked. Positions are whole pixels; `s` turns sizes at 100 % into pixels.
use crate::bar::Form;
use crate::canvas::*;
use crate::edit::{Field, Key, Mods};
use crate::font::{Face, Fonts};
use crate::icons;
use crate::num::*;
use crate::prefs::{self, S};
use crate::style::*;
use alloc::string::String;
use alloc::vec::Vec;

/// Colours of a button: fill, outline, how opaque each is, and contents.
#[derive(Clone, Copy, Debug)]
pub struct Skin {
    pub fill: u32,
    pub fa: f32,
    pub line: u32,
    pub la: f32,
    pub ink: u32,
}

impl Skin {
    pub fn towards(self, o: &Skin, t: f32) -> Skin {
        if t <= 0.0 {
            return self;
        }
        let f = |a: f32, b: f32| a + (b - a) * t;
        Skin { fill: blend(self.fill, o.fill, t), fa: f(self.fa, o.fa), line: blend(self.line, o.line, t), la: f(self.la, o.la), ink: blend(self.ink, o.ink, t) }
    }
}

/// What can be clicked: the kind of thing, then which one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Id(pub u16, pub u32);

pub struct Ui<'a> {
    pub c: Canvas<'a>,
    pub f: &'a mut Fonts,
    pub p: &'a Palette,
    pub k: f32,
    /// Under the pointer, what was there before, and how far the light has gone from one to the other (0 to 1).
    pub hot: Option<Id>,
    pub was: Option<Id>,
    pub turn: f32,
    /// Held down.
    pub held: Option<Id>,
    pub hits: &'a mut Vec<(R, Id)>,
    /// Milliseconds, from anywhere. Whatever moves sets `busy` to be drawn again at once.
    pub now: f32,
    pub busy: bool,
    /// How visible what is inside the panel is, while it opens.
    pub inside: f32,
}

/// From 0 to 1 in a given time.
#[derive(Clone, Copy, Default, Debug)]
pub struct Move {
    pub start: f32,
    pub ms: f32,
}

impl Move {
    /// `ms` at the usual speed.
    pub fn new(now: f32, ms: f32) -> Move {
        Move { start: now, ms: lasts(ms) }
    }
    /// How far it is, and whether it is still going. Quick at first, slow at the end (ease-out-cubic).
    pub fn at(&self, now: f32) -> (f32, bool) {
        if self.ms <= 0.0 || now - self.start >= self.ms {
            return (1.0, false);
        }
        let f = ((now - self.start) / self.ms).clamp(0.0, 1.0) - 1.0;
        (f * f * f + 1.0, true)
    }
}

/// How far down a long list is.
#[derive(Clone, Copy, Default)]
pub struct Roll {
    pub down: f32,
    pub from: f32,
    pub run: Move,
    /// How far it can go, and where it is seen.
    pub reach: f32,
    pub room: R,
}

impl Roll {
    /// `all` high in `room`: where it is seen to be now, and whether it still moves.
    pub fn at(&mut self, room: R, all: f32, now: f32) -> (f32, bool) {
        (self.reach, self.room) = ((all - room.h).max(0.0), room);
        self.down = self.down.min(self.reach);
        let (t, more) = self.run.at(now);
        (round((self.from + (self.down - self.from) * t).min(self.reach)), more)
    }

    pub fn to(&mut self, down: f32, now: f32) -> bool {
        let to = down.clamp(0.0, self.reach);
        if to == self.down {
            return false;
        }
        let (t, _) = self.run.at(now);
        self.from += (self.down - self.from) * t;
        (self.down, self.run) = (to, Move::new(now, ((to - self.from).abs() * 0.45).clamp(80.0, NORMAL)));
        true
    }

    /// `up`: notches of the wheel. A page moves more at once when it is taller.
    pub fn wheel(&mut self, up: f32, now: f32) -> bool {
        let c = cbrt(self.room.h);
        self.to(self.down - up * c * c, now)
    }

    /// Shows what lies from `y` to `y + h`.
    pub fn show(&mut self, y: f32, h: f32, now: f32) -> bool {
        self.to(self.down.min(y).max(y + h - self.room.h), now)
    }

    /// The pointer holds the bar at the height `y`.
    pub fn drag(&mut self, y: f32) {
        self.down = ((y - self.room.y) / self.room.h).clamp(0.0, 1.0) * self.reach;
        (self.from, self.run) = (self.down, Move::default());
    }
}

/// A picture the panel does not hold itself.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Pic {
    None,
    App(u32),
    File(u32),
    Emoji(char),
    Window(isize),
    /// The bar's notification icons, and the cover of what plays.
    Tray(u32),
    Cover,
    Wallpaper,
    Avatar,
    /// Of an application that makes sound.
    Sound(u32),
    /// Of a notification: its picture, and a larger one below its text.
    Note(u32),
    Art(u32),
    /// A picture of the wallpaper panel, by the number of its path.
    Tile(u32),
    /// A copied picture in its row, and as a preview.
    Clip(u32),
    Clipped(u32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Session {
    Lock,
    LogOut,
    Suspend,
    Reboot,
    ShutDown,
    /// Not in Noctalia: leaves Umbreon, Windows stays up.
    Quit,
}

/// What a panel asks of the computer.
#[derive(Clone, PartialEq, Debug)]
pub enum What {
    App(String),
    Window(isize),
    Wallpaper(String),
    Panel(&'static str),
    Session(Session),
    Copy(String),
    /// Opened as a double click does, or shown in its folder.
    File(String),
    Folder(String),
    Settings,
    /// Names asked to Cloudflare, or no longer.
    Dns,
    /// This private network on or off.
    Vpn(String, bool),
    /// A request for the agent.
    Ask(String),
    Agent(Agent),
    /// The launcher's own: stays open and shows what this prefix offers.
    Prefix(&'static str),
}

/// How the agent begins: with nothing, where it was, or with a part of the screen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Agent {
    New,
    Resume,
    Screen,
}

#[derive(PartialEq, Debug)]
pub enum Go {
    Stay,
    Draw,
    Close,
    /// And close.
    Do(What),
    /// Ctrl+C, Ctrl+X, Ctrl+V: the clipboard is outside.
    Copy(String),
    Paste,
    /// The control centre's: done with the panel open.
    Act(crate::control::Act),
    /// The wallpaper panel's.
    Wall(crate::wall::Ask),
    /// The clipboard panel's.
    Clip(crate::clip::Ask),
    /// The settings window's.
    Settings(crate::settings::Ask),
    /// The file explorer's.
    Files(crate::explorer::Ask),
}

/// The rail of a slider that has the room `b`.
pub fn rail_of(b: &R, k: f32) -> R {
    r(b.x + 2.0 * k, b.y, b.w - 4.0 * k, b.h)
}

/// Where the pointer is, and what it takes to know what is there.
pub struct At<'a> {
    pub f: &'a Fonts,
    pub now: f32,
    pub x: f32,
    pub y: f32,
    pub id: Option<Id>,
    /// What the button went down on.
    pub held: Option<Id>,
}

/// Something that opens on the screen, takes the keyboard and closes.
pub trait Panel {
    /// In 1/96 inch.
    fn size(&self) -> (f32, f32);
    /// It comes out of the bar, else it opens in the middle of the screen.
    fn hangs(&self) -> bool {
        false
    }
    /// About to be shown. `context`: what follows its name in the command.
    fn open(&mut self, _context: &str, _now: f32) {}
    fn draw(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures);
    fn key(&mut self, k: Key, _: Mods, _now: f32) -> Go {
        if k == Key::Escape { Go::Close } else { Go::Stay }
    }
    fn paste(&mut self, _: &str, _now: f32) {}
    fn press(&mut self, _: &At) -> Go {
        Go::Stay
    }
    fn moved(&mut self, _: &At) -> Go {
        Go::Stay
    }
    /// The button went up. `id` only if it went down there too.
    fn click(&mut self, _: &At, _right: bool) -> Go {
        Go::Stay
    }
    /// `up`: notches away from the user.
    fn wheel(&mut self, _: &At, _up: f32) -> Go {
        Go::Stay
    }
    /// What the pointer explains after a while.
    fn tip(&self, _: Id) -> Option<&'static str> {
        None
    }
    /// It has a caret, to be drawn again twice a second.
    fn blinks(&self) -> bool {
        false
    }
}

/// What the bar says about the thing under the pointer.
#[derive(Clone, PartialEq, Debug)]
pub enum Tip {
    Text(String),
    Rows(Vec<(String, String)>),
}

/// Height of a table's rows, in text sizes.
const TABLE: f32 = 1.618;

impl Tip {
    fn columns(v: &[(String, String)], f: &Fonts, k: f32) -> (f32, f32) {
        let most = |face: Face, side: fn(&(String, String)) -> &str| v.iter().map(|r| f.width(face, side(r), text(CAPTION) * k)).fold(0.0, f32::max);
        let (key, value) = (most(Face::Regular, |r| &r.0), most(Face::Mono, |r| &r.1));
        let room = (280.0 - MD) * k;
        // The shorter column gets what it needs, the longer one the rest.
        let key = key.min((room - value).max(room / 2.0));
        (key, value.min(room - key).min(room - 80.0 * k))
    }

    pub fn size(&self, f: &Fonts, k: f32) -> (f32, f32) {
        let (w, h) = match self {
            Tip::Text(t) => (f.width(Face::Regular, t, text(CAPTION) * k).min(280.0 * k), round(CAPTION * 1.362 * k)),
            Tip::Rows(v) => {
                let (a, b) = Tip::columns(v, f, k);
                (a + b + round(MD * k), v.len() as f32 * round(CAPTION * TABLE * k))
            }
        };
        (ceil(w) + 2.0 * round((MD + 1.0) * k), ceil(h) + 2.0 * round((SM + 1.0) * k))
    }
}

/// Whoever holds the pictures. `None`: not there yet, it will ask for another drawing once it is.
pub trait Pictures {
    fn get(&mut self, p: Pic, size: i32) -> Option<&Picture>;
}

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    /// Filled and outlined.
    Default,
    /// Nothing but the icon until the pointer is on it.
    Ghost,
    Primary,
    Danger,
    Outline,
    /// Pale, for what is not the main answer.
    Second,
}

impl Ui<'_> {
    pub fn s(&self, v: f32) -> f32 {
        round(v * self.k)
    }

    /// A radius, as round as chosen.
    pub fn rad(&self, v: f32) -> f32 {
        round(v * prefs::num(S::Corners) * self.k)
    }

    /// How much of an outline there is.
    fn edged(&self, s: S) -> f32 {
        if prefs::on(s) { 1.0 } else { 0.0 }
    }

    pub fn hit(&mut self, area: R, id: Id) {
        let a = area.both(&self.c.clip);
        if a.w > 0.0 && a.h > 0.0 {
            self.hits.push((a, id));
        }
    }

    /// One line of text, its capitals centred on `cy`, cut with "…" at `max`. Returns the width.
    #[allow(clippy::too_many_arguments)]
    pub fn label(&mut self, face: Face, size: f32, t: &str, x: f32, cy: f32, max: f32, rgb: u32, alpha: f32) -> f32 {
        let size = text(size) * self.k;
        let t = self.f.fit(face, t, size, max);
        let y = cy + self.f.face(face).cap_height(size) / 2.0;
        self.c.text(self.f, face, size, &t, x, y, rgb, alpha)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn centred(&mut self, face: Face, size: f32, t: &str, cx: f32, cy: f32, max: f32, rgb: u32, alpha: f32) {
        let w = self.wide(face, size, t).min(max);
        self.label(face, size, t, cx - w / 2.0, cy, max, rgb, alpha);
    }

    pub fn wide(&self, face: Face, size: f32, t: &str) -> f32 {
        self.f.width(face, t, text(size) * self.k)
    }

    pub fn icon(&mut self, i: char, size: f32, cx: f32, cy: f32, rgb: u32, alpha: f32) {
        self.c.icon(self.f, i, size * self.k, cx, cy, rgb, alpha);
    }

    /// The background of a panel, whether it hangs from the bar or floats.
    pub fn body(&mut self, b: R, hangs: bool) {
        if hangs { self.hanging(b) } else { self.panel(b) }
    }

    /// An outline this wide at 100 %: none at all for zero.
    pub fn outline(&self, s: S) -> f32 {
        match prefs::num(s) {
            v if v <= 0.0 => 0.0,
            v => self.s(v).max(1.0),
        }
    }

    /// A panel's body: shadow, fill and thin outline.
    fn panel(&mut self, b: R) {
        let (rad, line) = (self.rad(RADIUS_XL), self.outline(S::PanelLine));
        if prefs::on(S::PanelShadow) {
            self.c.shadow(b, [rad; 4], self.k);
        }
        self.c.fill(b, rad, self.p.surface, glass().0);
        if line > 0.0 {
            self.c.border(b, rad, line, self.p.edge(S::PanelInk), self.edged(S::PanelBorders));
        }
        self.c.alpha = self.inside;
    }

    /// The background of a panel that hangs from the bar; its first row lies on the bar's last one.
    fn hanging(&mut self, b: R) {
        let f = self.rad(RADIUS_XL);
        let out = r(b.x - f, b.y, b.w + 2.0 * f, b.h);
        self.c.alpha = 1.0;
        if prefs::on(S::PanelShadow) {
            crate::bar::shadow(&mut self.c, out, f, Form::Flared, self.k);
        }
        crate::bar::shape(&mut self.c, out, f, Form::Flared, self.p.surface, prefs::num(S::BarAlpha));
        self.c.alpha = self.inside;
    }

    pub fn card(&mut self, b: R) {
        let (rad, line) = (self.rad(RADIUS_XL), self.s(BORDER).max(1.0));
        self.c.fill(b, rad, self.p.surface_container, glass().1);
        self.c.border(b, rad, line, self.p.outline_variant, self.edged(S::CardBorders));
    }

    /// Something that opens over the rest.
    pub fn popup(&mut self, b: R, rad: f32, fill: u32) {
        if prefs::on(S::PopupShadows) {
            self.c.shadow(b, [rad; 4], self.k);
        }
        self.c.fill(b, rad, fill, 1.0);
        self.c.border(b, rad, self.s(BORDER).max(1.0), self.p.outline_variant, self.edged(S::PopupBorders));
    }

    /// How a button looks now, on its way to or from the colours under the pointer.
    pub fn skin(&self, look: Look, id: Id, on: bool, enabled: bool) -> Skin {
        let p = self.p;
        let solid = |fill, ink| Skin { fill, fa: 1.0, line: fill, la: 0.0, ink };
        if enabled && (on || self.held == Some(id) && look != Look::Ghost) {
            return solid(p.primary, p.on_primary);
        }
        let rest = match look {
            Look::Default => Skin { line: p.outline_variant, la: 1.0, ..solid(p.surface_container, p.on_surface) },
            // Disabled, it gets an outline.
            Look::Ghost => Skin { fa: 0.0, line: p.outline_variant, la: if enabled { 0.0 } else { 1.0 }, ..solid(p.hover, p.on_surface) },
            Look::Primary => solid(p.primary, p.on_primary),
            Look::Danger => Skin { line: p.outline_variant, la: 1.0, ..solid(p.error, p.on_error) },
            Look::Outline => Skin { line: p.outline_variant, la: 1.0, ..solid(p.surface, p.on_surface) },
            Look::Second => Skin { line: p.outline_variant, la: 1.0, ..solid(p.secondary_container, p.on_secondary_container) },
        };
        let lit = match enabled {
            true if self.hot == Some(id) => self.turn,
            true if self.was == Some(id) => 1.0 - self.turn,
            _ => 0.0,
        };
        rest.towards(&solid(p.hover, p.on_hover), lit)
    }

    pub fn wear(&mut self, b: R, rad: f32, s: &Skin, alpha: f32) {
        self.c.fill(b, rad, s.fill, s.fa * alpha);
        self.c.border(b, rad, self.s(BORDER).max(1.0), s.line, s.la * self.edged(S::ButtonBorders) * if alpha < 1.0 { 0.5 } else { 1.0 });
    }

    /// A button with an icon, a text or both.
    #[allow(clippy::too_many_arguments)]
    pub fn button(&mut self, b: R, id: Id, look: Look, icon: Option<char>, isize: f32, text: &str, on: bool, enabled: bool) {
        let s = self.skin(look, id, on, enabled);
        let (a, ink) = (if enabled { 1.0 } else { DISABLED }, s.ink);
        self.wear(b, self.rad(RADIUS_MD), &s, a);
        let gap = if icon.is_some() && !text.is_empty() { self.s(SM) } else { 0.0 };
        let iw = if icon.is_some() { self.s(isize) } else { 0.0 };
        let tw = self.wide(Face::Regular, BODY, text);
        let mut x = b.cx() - (iw + gap + tw) / 2.0;
        if let Some(i) = icon {
            self.icon(i, isize, x + iw / 2.0, b.cy(), ink, a);
            x += iw + gap;
        }
        if !text.is_empty() {
            self.label(Face::Regular, BODY, text, x, b.cy(), b.w, ink, a);
        }
        if enabled {
            self.hit(b, id);
        }
    }

    /// Tabs side by side. `Id.1` of a click is the tab's number. `all`: the width to share equally, else each takes what it
    /// needs. An icon '\0' is none. Returns the right end.
    #[allow(clippy::too_many_arguments)]
    pub fn tabs(&mut self, x: f32, y: f32, kind: u16, items: &[(char, &str)], on: usize, all: Option<f32>) -> f32 {
        self.tabs_of(x, y, kind, items, on, all, BODY)
    }

    /// The same, their texts of this size.
    #[allow(clippy::too_many_arguments)]
    pub fn tabs_of(&mut self, x: f32, y: f32, kind: u16, items: &[(char, &str)], on: usize, all: Option<f32>, size: f32) -> f32 {
        let (h, pad, gap, line) = (self.s(CONTROL_SM), self.s(SM), self.s(XS), self.s(BORDER).max(1.0));
        let (iw, n) = (self.s(size), items.len() as f32);
        let need: Vec<f32> = items.iter().map(|(g, t)| 2.0 * pad + if *g == '\0' { self.wide(Face::Regular, size, t) } else { iw + if t.is_empty() { 0.0 } else { gap + self.wide(Face::Regular, size, t) } }).collect();
        let total = all.unwrap_or(need.iter().sum::<f32>() + line * (n - 1.0));
        let rad = self.rad(RADIUS_MD);
        self.c.fill(r(x, y, total, h), rad, self.p.surface_container, 1.0);
        let mut at = x;
        for (i, (g, t)) in items.iter().enumerate() {
            let end = if all.is_some() { x + round((total - line * (n - 1.0)) * (i + 1) as f32 / n) + line * i as f32 } else { at + need[i] };
            let (b, id) = (r(at, y, end - at, h), Id(kind, i as u32));
            let (fill, ink) = match (i == on, self.hot == Some(id)) {
                (true, _) => (Some(self.p.primary), self.p.on_primary),
                (_, true) => (Some(self.p.hover), self.p.on_hover),
                _ => (None, self.p.on_surface),
            };
            if let Some(c) = fill {
                let (l, e) = (if i == 0 { rad } else { 0.0 }, if i + 1 == items.len() { rad } else { 0.0 });
                self.c.corners(b, [l, e, e, l], c, 1.0);
            }
            let inside = need[i].min(b.w) - 2.0 * pad;
            let from = round(b.cx() - inside / 2.0);
            let icon = if *g == '\0' { 0.0 } else { iw + gap };
            if icon > 0.0 {
                self.icon(*g, size, from + iw / 2.0, b.cy(), ink, 1.0);
            }
            if !t.is_empty() {
                self.label(Face::Regular, size, t, from + icon, b.cy(), inside - icon + 1.0, ink, 1.0);
            }
            self.hit(b, id);
            at = end;
            if i + 1 < items.len() {
                // Between equal tabs only a dot is left of it.
                match all {
                    Some(_) => self.c.fill(r(at, y + floor(h / 2.0) - line, line, line), 0.0, self.p.outline_variant, 0.5),
                    None => self.c.rule(r(at, y, line, h), self.p.outline_variant, 1.0),
                }
                at += line;
            }
        }
        x + total
    }

    /// A menu of texts, `Id.1` being the line. Kept inside `room`.
    pub fn menu(&mut self, x: f32, y: f32, width: f32, room: &R, kind: u16, lines: &[&str]) {
        let (pad, h, w) = (self.s(6.0), self.s(CONTROL_SM), self.s(width));
        let all = 2.0 * pad + h * lines.len() as f32;
        let b = r(round(x.min(room.right() - w).max(room.x)), round(y.min(room.bottom() - all).max(room.y)), w, all);
        let rad = self.rad(RADIUS_LG);
        self.popup(b, self.rad(RADIUS_XL), self.p.surface_container);
        self.hit(b, Id(kind, u32::MAX));
        for (n, t) in lines.iter().enumerate() {
            let (q, id) = (r(b.x + pad, b.y + pad + n as f32 * h, w - 2.0 * pad, h), Id(kind, n as u32));
            let mut ink = self.p.on_surface;
            if self.hot == Some(id) {
                self.c.fill(q, (rad - pad).max(0.0), self.p.hover, 1.0);
                ink = self.p.on_hover;
            }
            self.label(Face::Regular, CAPTION, t, q.x + self.s(SM), q.cy(), q.w - 2.0 * self.s(SM), ink, 1.0);
            self.hit(q, id);
        }
    }

    /// How wide a drop-down list is with this in it.
    pub fn drop_width(&self, text: &str, size: f32, pad: f32) -> f32 {
        round((self.wide(Face::Regular, size, text) + self.s(2.0 * pad + BODY + XS)).max(self.s(80.0)))
    }

    /// A closed drop-down list: what is chosen, and an arrow. `open`: its choices are shown under it.
    pub fn drop(&mut self, b: R, id: Id, text: &str, size: f32, pad: f32, open: bool) {
        let rad = self.rad(RADIUS_MD);
        self.c.fill(b, rad, self.p.surface_container, 1.0);
        self.c.border(b, rad, self.s(BORDER).max(1.0), if self.hot == Some(id) || self.held == Some(id) { self.p.hover } else { self.p.outline_variant }, self.edged(S::InputBorders));
        let end = b.right() - self.s(pad) - self.s(BODY);
        self.label(Face::Regular, size, text, b.x + self.s(pad), b.cy() + if size == BODY { 1.0 } else { 0.0 }, end - self.s(XS) - b.x - self.s(pad) + 1.0, self.p.on_surface, 1.0);
        self.icon(if open { crate::icons::CHEVRON_UP } else { crate::icons::CHEVRON_DOWN }, BODY, end + self.s(BODY / 2.0), b.cy(), self.p.on_surface, 1.0);
        self.hit(b, id);
    }

    /// The choices of the list in `of`, the one that is `on` ticked. `Id.1` is the line.
    pub fn choices(&mut self, of: &R, room: &R, kind: u16, lines: &[&str], on: usize, size: f32) {
        let k = size / CAPTION;
        let (pad, h) = (6.0 * k * self.k, CONTROL_SM * k * self.k);
        let most = lines.iter().map(|t| self.wide(Face::Regular, size, t)).fold(0.0, f32::max);
        let w = round((most + (12.0 + 2.0 * SM + CAPTION - 1.0 + XS) * k * self.k).max(of.w));
        let all = round(2.0 * pad + h * lines.len() as f32);
        let below = of.bottom() + self.s(XS);
        let y = if below + all <= room.bottom() { below } else { (of.y - self.s(XS) - all).max(room.y) };
        let b = r(round((of.cx() - w / 2.0).min(room.right() - w).max(room.x)), round(y), w, all);
        self.popup(b, self.rad(RADIUS_LG), self.p.surface_container);
        self.hit(b, Id(kind, u32::MAX));
        for (n, t) in lines.iter().enumerate() {
            let (y0, y1) = (round(b.y + pad + n as f32 * h), round(b.y + pad + (n + 1) as f32 * h));
            let (q, id) = (r(round(b.x + pad), y0, round(b.w - 2.0 * pad), y1 - y0), Id(kind, n as u32));
            let mut ink = self.p.on_surface;
            if self.hot == Some(id) {
                self.c.fill(q, self.rad(RADIUS_MD), self.p.hover, 1.0);
                ink = self.p.on_hover;
            }
            let x = b.x + pad + SM * k * self.k;
            if n == on {
                self.icon(crate::icons::CHECK, (CAPTION - 1.0) * k, x + 6.0 * k * self.k, q.cy(), ink, 1.0);
            }
            self.label(Face::Regular, size, t, x + (CAPTION - 1.0 + XS) * k * self.k, q.cy(), q.w, ink, 1.0);
            self.hit(q, id);
        }
    }

    /// A window over a panel: shadow, fill and thin outline.
    pub fn dialog(&mut self, b: R) {
        self.popup(b, self.rad(RADIUS_XL), self.p.surface);
    }

    /// A palette in four dots.
    pub fn dots(&mut self, x: f32, cy: f32, d: &crate::theme::Dots) -> f32 {
        let (dot, gap, high) = (self.s(12.0), self.s(4.0), self.s(20.0));
        let n = d.dots.len().min(4) as f32;
        let b = r(x, round(cy - high / 2.0), 2.0 * gap + n * dot + (n - 1.0) * gap, high);
        self.c.fill(b, high / 2.0, d.under.unwrap_or(self.p.surface), 1.0);
        self.c.border(b, high / 2.0, self.s(BORDER).max(1.0), self.p.outline_variant, 1.0);
        for (i, c) in d.dots.iter().take(4).enumerate() {
            self.c.fill(r(b.x + gap + i as f32 * (dot + gap), b.y + round((high - dot) / 2.0), dot, dot), dot / 2.0, *c, 1.0);
        }
        b.w
    }

    /// A few words explaining what is under the pointer, below `of` or above it when there is no room.
    /// An explanation in a window of its own, `b` as large as `Tip::size` says.
    pub fn told(&mut self, b: R, t: &Tip) {
        let rad = self.rad(RADIUS_MD);
        self.c.fill(b, rad, self.p.surface, 1.0);
        self.c.border(b, rad, self.s(BORDER).max(1.0), self.p.outline_variant, self.edged(S::PopupBorders));
        let (x, end) = (b.x + self.s(MD + 1.0), b.right() - self.s(MD + 1.0));
        match t {
            Tip::Text(t) => {
                self.label(Face::Regular, CAPTION, t, x, b.cy(), end - x + 1.0, self.p.on_surface, 1.0);
            }
            Tip::Rows(v) => {
                let (key, value) = Tip::columns(v, self.f, self.k);
                let tall = self.s(CAPTION * TABLE);
                for (i, (k, v)) in v.iter().enumerate() {
                    let y = b.y + self.s(SM + 1.0) + (i as f32 + 0.5) * tall;
                    self.label(Face::Regular, CAPTION, k, x, y, key + 0.5, self.p.secondary, 1.0);
                    let wide = self.wide(Face::Mono, CAPTION, v).min(value);
                    self.label(Face::Mono, CAPTION, v, end - wide, y, wide + 0.5, self.p.on_surface, 1.0);
                }
            }
        }
    }

    pub fn tip(&mut self, of: &R, text: &str, room: &R) {
        let b = tip_box(self.f, self.k, of, text, room);
        let w = b.w;
        let rad = self.rad(RADIUS_MD);
        self.c.fill(b, rad, self.p.surface, 1.0);
        self.c.border(b, rad, self.s(BORDER).max(1.0), self.p.outline_variant, self.edged(S::PopupBorders));
        self.label(Face::Regular, CAPTION, text, b.x + self.s(MD + 1.0), b.cy(), w, self.p.on_surface, 1.0);
    }

    /// A handle on a rail, `v` from 0 to 1. `b` is all the room it has.
    pub fn slider(&mut self, b: R, id: Id, v: f32, rail: f32, knob: f32, enabled: bool) {
        let (h, d, line) = (self.s(rail), self.s(knob), self.s(BORDER).max(1.0));
        let t = rail_of(&b, self.k);
        let t = r(t.x, round(b.cy() - h / 2.0), t.w, h);
        self.c.fill(t, h / 2.0, self.p.outline_variant, if enabled { 1.0 } else { 0.5 });
        let x = v.clamp(0.0, 1.0) * t.w;
        if x > 0.0 {
            self.c.fill(r(t.x, t.y, x, h), h / 2.0, self.p.primary, if enabled { 1.0 } else { 0.5 });
        }
        if enabled {
            let q = r(round((t.x + x - d / 2.0).clamp(t.x, t.right() - d)), round(b.cy() - d / 2.0), d, d);
            let lit = self.hot == Some(id) && self.held != Some(id);
            self.c.fill(q, d / 2.0, self.p.on_primary, 1.0);
            self.c.border(q, d / 2.0, line, if lit { self.p.hover } else { self.p.outline_variant }, 1.0);
            self.hit(b, id);
        }
    }

    /// On or off, 40 by 24. `t`: how far on it is.
    pub fn toggle(&mut self, x: f32, cy: f32, id: Id, t: f32, enabled: bool) {
        self.switch(x, cy, (18.0, 3.0, 16.0), id, t, enabled);
    }

    /// The same, 30 by 18.
    pub fn small_toggle(&mut self, x: f32, cy: f32, id: Id, t: f32) {
        self.switch(x, cy, (14.0, 2.0, 12.0), id, t, true);
    }

    fn switch(&mut self, x: f32, cy: f32, (knob, edge, way): (f32, f32, f32), id: Id, t: f32, enabled: bool) {
        let high = knob + 2.0 * edge;
        let b = r(x, round(cy - self.s(high / 2.0)), self.s(high + way), self.s(high));
        let a = if enabled { 1.0 } else { DISABLED };
        let track = blend(self.p.outline_variant, self.p.primary, t);
        self.c.fill(b, b.h / 2.0, track, a);
        let lit = enabled && self.hot == Some(id) && t < 0.5;
        self.c.border(b, b.h / 2.0, self.s(BORDER).max(1.0), if lit { self.p.hover } else { track }, a);
        let d = self.s(knob);
        self.c.fill(r(b.x + self.s(edge) + self.s(way) * t, b.y + self.s(edge), d, d), d / 2.0, self.p.on_primary, a);
        if enabled {
            self.hit(b, id);
        }
    }

    /// Choices side by side, all as wide, over `ground`.
    pub fn segments(&mut self, b: R, kind: u16, items: &[(Option<char>, &str)], on: usize, ground: u32, size: f32) {
        let (rad, line, n) = (self.rad(RADIUS_MD), self.s(BORDER).max(1.0), items.len());
        self.c.fill(b, rad, ground, 1.0);
        let place = |i: usize| b.x + round((b.w - line * (n - 1) as f32) * i as f32 / n as f32) + line * i as f32;
        for (i, (g, t)) in items.iter().enumerate() {
            let q = r(place(i), b.y, place(i + 1) - place(i) - line, b.h);
            let q = if i + 1 == n { r(q.x, q.y, b.right() - q.x, q.h) } else { q };
            let id = Id(kind, i as u32);
            let (fill, ink) = match (i == on, self.hot == Some(id)) {
                (true, _) => (Some(self.p.primary), self.p.on_primary),
                (_, true) => (Some(self.p.hover), self.p.on_hover),
                _ => (None, self.p.on_surface),
            };
            if let Some(c) = fill {
                let (l, e) = (if i == 0 { rad } else { 0.0 }, if i + 1 == n { rad } else { 0.0 });
                self.c.corners(q, [l, e, e, l], c, 1.0);
            }
            let icon = if g.is_some() { self.s(size + XS) } else { 0.0 };
            let x = q.cx() - (icon + self.wide(Face::Regular, size, t)) / 2.0;
            if let Some(g) = g {
                self.icon(*g, size, x + self.s(size / 2.0), q.cy(), ink, 1.0);
            }
            self.label(Face::Regular, size, t, x + icon, q.cy(), q.w, ink, 1.0);
            self.hit(q, id);
            if i + 1 < n {
                self.c.rule(r(q.right(), b.y, line, b.h), self.p.outline_variant, 1.0);
            }
        }
    }

    /// The darker box of a row inside a card.
    pub fn well(&mut self, b: R) {
        self.c.fill(b, self.rad(RADIUS_MD), self.p.surface, 1.0);
    }

    /// A box saying that there is nothing, and why. Its height is 69 at 100 %.
    pub fn nothing(&mut self, x: f32, y: f32, w: f32, title: &str, why: &str) {
        let b = r(x, y, w, self.s(69.0));
        self.well(b);
        let (x, room) = (b.x + self.s(MD), b.w - 2.0 * self.s(MD));
        self.label(Face::Bold, BODY, title, x, b.y + self.s(22.5), room, self.p.on_surface, 1.0);
        self.label(Face::Regular, CAPTION, why, x, b.y + self.s(47.0), room, self.p.on_surface_variant, 1.0);
    }

    /// Text ending at `right`.
    pub fn label_end(&mut self, face: Face, size: f32, t: &str, right: f32, cy: f32, rgb: u32, alpha: f32) {
        let w = self.wide(face, size, t);
        self.label(face, size, t, right - w, cy, w + 1.0, rgb, alpha);
    }


    /// A bar filled up to `v`, from 0 to 1.
    pub fn level(&mut self, b: R, v: f32, ink: u32) {
        let rad = (b.h / 2.0).min(self.rad(RADIUS_SM));
        self.c.fill(b, rad, self.p.surface_container, 1.0);
        let w = round(b.w * v.clamp(0.0, 1.0));
        if w > 0.0 {
            // Round at its end only once full.
            let end = if v >= 1.0 { rad } else { 0.0 };
            self.c.corners(r(b.x, b.y, w, b.h), [rad, end, end, rad], ink, 1.0);
        }
    }

    /// A thin bar showing where a list is scrolled to. `b` is the list's height and the place left for the bar.
    pub fn scrollbar(&mut self, b: R, id: Id, content: f32, at: f32) {
        if content <= b.h + 0.5 {
            return;
        }
        let near = self.hot == Some(id) || self.held == Some(id);
        let w = self.s(if near { 8.0 } else { 3.0 });
        let t = r(b.right() - w, b.y, w, b.h);
        let thumb = round((b.h * b.h / content).max(self.s(32.0)));
        let y = round(b.y + (b.h - thumb) * (at / (content - b.h)).clamp(0.0, 1.0));
        self.c.fill(t, w / 2.0, self.p.outline_variant, 0.5);
        self.c.fill(r(t.x, y, w, thumb), w / 2.0, self.p.on_surface_variant, 0.5);
        let slop = self.s(6.0);
        self.hit(r(b.right() - self.s(3.0) - slop, b.y, slop + self.s(3.0), b.h), id);
    }

    /// Something to type in.
    #[allow(clippy::too_many_arguments)]
    pub fn field(&mut self, b: R, id: Id, f: &Field, focus: bool, lit: bool, hint: &str, clear: Id) {
        let cross = if f.text.is_empty() { 0.0 } else { self.s(CONTROL_SM) };
        self.entry(b, id, f, focus, lit, hint, BODY, MD + 3.0, cross);
        if cross > 0.0 {
            let q = r(b.right() - self.s(CONTROL_SM) - self.s(3.0), b.y + self.s(3.0), self.s(CONTROL_SM), b.h - self.s(6.0));
            self.button(q, clear, Look::Ghost, Some(icons::CLOSE), BODY * 0.85, "", false, true);
        }
    }

    /// The same, smaller, without a cross, and always where one types.
    #[allow(clippy::too_many_arguments)]
    pub fn typed(&mut self, b: R, id: Id, f: &Field, lit: bool, hint: &str, size: f32, pad: f32) {
        self.entry(b, id, f, true, lit, hint, size, pad, 0.0);
    }

    /// The same, where one may type or not.
    #[allow(clippy::too_many_arguments)]
    pub fn entry(&mut self, b: R, id: Id, f: &Field, focus: bool, lit: bool, hint: &str, size: f32, pad: f32, cross: f32) {
        let (rad, pad) = (self.rad(RADIUS_MD), self.s(pad));
        let cy = b.cy() + 1.0;
        self.c.fill(b, rad, if focus { self.p.surface } else { self.p.surface_container }, 1.0);
        if focus {
            self.c.border(b, rad, self.s(RING), self.p.secondary, 1.0);
        } else {
            self.c.border(b, rad, self.s(BORDER).max(1.0), if self.hot == Some(id) { self.p.hover } else { self.p.outline_variant }, self.edged(S::InputBorders));
        }
        self.hit(b, id);
        let text = f.text.as_str();
        let inner = r(b.x + pad, b.y, b.w - 2.0 * pad - cross, b.h);
        let before = self.wide(Face::Regular, size, &text[..f.caret]);
        let slide = (before + 2.0 - inner.w).max(0.0);
        let old = self.c.clip;
        self.c.clip = old.both(&r(inner.x - 1.0, inner.y, inner.w + 3.0, inner.h));
        if text.is_empty() {
            self.label(Face::Regular, size, hint, inner.x, cy, inner.w, self.p.on_surface_variant, 0.68);
        } else {
            let (from, to) = f.selection();
            if from != to && focus {
                let (x0, x1) = (self.wide(Face::Regular, size, &text[..from]), self.wide(Face::Regular, size, &text[..to]));
                let h = self.s(size * 1.362);
                self.c.fill(r(inner.x - slide + x0, round(b.cy() - h / 2.0), x1 - x0, h), 0.0, self.p.primary, 0.3);
            }
            self.label(Face::Regular, size, text, inner.x - slide, cy, 1e6, self.p.on_surface, 1.0);
        }
        if lit && focus {
            let h = round(b.h * 0.5);
            self.c.fill(r(round(inner.x - slide + before), round(b.cy() - h / 2.0), (1.25 * self.k).max(1.25), h), 0.0, self.p.primary, 1.0);
        }
        self.c.clip = old;
    }
}

/// Where `Ui::tip` explains `of`.
pub fn tip_box(f: &Fonts, k: f32, of: &R, words: &str, room: &R) -> R {
    let s = |v: f32| round(v * k);
    let (w, h) = (ceil(f.width(Face::Regular, words, text(CAPTION) * k)) + 2.0 * s(MD + 1.0), s(CAPTION * 1.362) + 2.0 * s(SM + 1.0));
    let y = if of.bottom() + s(XS) + h <= room.bottom() { of.bottom() + s(XS) } else { of.y - s(XS) - h };
    r(round((of.cx() - w / 2.0).min(room.right() - w).max(room.x)), round(y), w, h)
}

/// The place in the text of a field in `b` under `x`, in bytes.
pub fn caret_at(fonts: &Fonts, k: f32, b: &R, f: &Field, x: f32) -> usize {
    caret_in(fonts, k, b, f, x, BODY, MD + 3.0)
}

pub fn caret_in(fonts: &Fonts, k: f32, b: &R, f: &Field, x: f32, size: f32, pad: f32) -> usize {
    let from = b.x + round(pad * k);
    let (mut at, mut i, mut before, mut last) = (None, 0, 0, 0.0);
    let end = fonts.walk(Face::Regular, &f.text, text(size) * k, |c, dx| {
        if at.is_none() && i > 0 && x - from < (last + dx) / 2.0 {
            at = Some(before);
        }
        (before, last) = (i, dx);
        i += c.len_utf8();
    });
    at.unwrap_or(if x - from < (last + end) / 2.0 { before } else { f.text.len() })
}
