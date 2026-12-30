//! Notifications as they come: a pile of cards at the top right, each with a line that shrinks until it leaves.
use crate::canvas::*;
use crate::edit::{Field, Key, Mods};
use crate::font::{Face, Fonts};
use crate::icons;
use crate::num::*;
use crate::prefs::{self, S};
use crate::style::*;
use crate::ui::*;
use alloc::string::String;
use alloc::vec::Vec;

pub fn width() -> f32 {
    prefs::num(S::NoteWide)
}

/// What the text of a card has of that.
pub fn room() -> f32 {
    width() - LEFT - MD
}

/// Which side of the screen the pile is on, as `osd::side`.
pub fn corner() -> (i32, i32) {
    crate::osd::side(prefs::name(S::NotePlace))
}

const GAP: f32 = 8.0;
/// How long one stays, in milliseconds.
pub const STAY: f32 = 6000.0;
const HIGHEST: f32 = 320.0;
const LINE: f32 = 3.0;
const ICON: f32 = 45.0;
/// Where the text begins.
const LEFT: f32 = MD + ICON + SM;
const CLOSE: f32 = 20.0;
/// The largest height of a picture below the text.
const ART: f32 = 140.0;

const CARD: u16 = 1;
const CROSS: u16 = 2;
const WORDS: u16 = 3;
const SEND: u16 = 4;
/// And one more for each button of the card.
const ANSWER: u16 = 10;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Toast {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    /// What each button says.
    pub answers: Vec<String>,
    /// Or what it shows instead, all of them or none.
    pub icons: Vec<char>,
    /// Which of them asks for a text, and what the empty field says.
    pub reply: Option<(usize, String)>,
    /// Milliseconds. It stays until closed without.
    pub lasts: Option<f32>,
    pub urgent: bool,
    /// Instead of a picture.
    pub icon: Option<char>,
    /// Its picture is cut in a circle.
    pub round: bool,
    /// The size of a picture to show below the text.
    pub art: Option<(f32, f32)>,
}

/// What a click or a key decided.
#[derive(Clone, PartialEq, Debug)]
pub enum Say {
    Nothing,
    /// Something to draw again.
    Draw,
    /// The card at this id is on its way out.
    Closed(u32),
    /// Clicked itself.
    Opened(u32),
    Answered(u32, usize, Option<String>),
    /// Something is typed from now on.
    Typing,
}

/// A value on its way to another.
#[derive(Clone, Copy, Default)]
struct Slide {
    from: f32,
    to: f32,
    run: Move,
}

impl Slide {
    /// Slow at both ends.
    fn at(&self, now: f32) -> (f32, bool) {
        let t = if self.run.ms > 0.0 { ((now - self.run.start) / self.run.ms).clamp(0.0, 1.0) } else { 1.0 };
        let e = if t < 0.5 { 2.0 * t * t } else { 1.0 - 2.0 * (1.0 - t) * (1.0 - t) };
        (self.from + (self.to - self.from) * e, t < 1.0)
    }
}

struct Card {
    t: Toast,
    /// Its texts cut into lines, its buttons in rows, and how high that makes it at 100 %.
    title: Vec<String>,
    body: Vec<String>,
    rows: Vec<Vec<usize>>,
    high: f32,
    /// Where it is in the pile, None while there is no room for it.
    y: Option<f32>,
    slide: Slide,
    enter: Move,
    /// Leaving, since then, from this much of it shown.
    leave: Option<(Move, f32)>,
    /// What is left of its time, from 1 to 0, and when that was true.
    left: f32,
    since: f32,
    typed: Option<Field>,
}

impl Card {
    fn shown(&self, now: f32) -> (f32, bool) {
        match &self.leave {
            None => self.enter.at(now),
            Some((run, from)) => {
                let (v, more) = Slide { from: *from, to: 0.0, run: *run }.at(now);
                (v, more)
            }
        }
    }

    fn still(&self, hot: Option<u32>) -> bool {
        self.t.lasts.is_none() || hot == Some(self.t.id) || self.typed.is_some() || self.y.is_none() || self.leave.is_some()
    }

    fn time(&self, now: f32, hot: Option<u32>) -> f32 {
        match self.t.lasts {
            Some(l) if !self.still(hot) => (self.left - (now - self.since) / l).max(0.0),
            _ => self.left,
        }
    }

    fn measure(&mut self, f: &Fonts, k: f32) {
        let t = &self.t;
        let size = |v: f32| v * k;
        self.title = f.wrap(Face::Bold, &t.title, size(text(TITLE)), size(room() - CLOSE - SM), 2);
        self.body = f.wrap(Face::Regular, &t.body, size(text(BODY)), size(room() - 1.0), 3);
        // Icons are small: four of them hold.
        self.rows = if !prefs::on(S::NoteButtons) { Vec::new() } else if t.icons.is_empty() { rows(f, k, t.answers.iter().map(|a| a.as_str()), room()) } else { Vec::from([(0..t.icons.len()).collect()]) };
        let mut h = LINE + 2.0 * MD + lines(self.title.len(), 24.0, 22.0) + lines(self.body.len(), 21.0, 19.5);
        h += art(t).map_or(0.0, |a| a.1 + 2.0 * XS);
        h += self.answers();
        h += if t.app.is_empty() || !prefs::on(S::NoteApp) { 0.0 } else { 25.0 };
        self.high = h.max(LINE + 2.0 * MD + ICON).min(HIGHEST);
    }

    fn answers(&self) -> f32 {
        match self.rows.len() as f32 {
            0.0 => 0.0,
            n => n * CONTROL + (n - 1.0) * XS + 2.0 * XS,
        }
    }
}

/// Buttons side by side, as many as `room` holds at 100 %.
pub fn rows<'a>(f: &Fonts, k: f32, texts: impl Iterator<Item = &'a str>, room: f32) -> Vec<Vec<usize>> {
    let (mut all, mut x): (Vec<Vec<usize>>, f32) = (Vec::new(), 0.0);
    for (i, t) in texts.enumerate() {
        let w = f.width(Face::Regular, t, text(CAPTION) * k) / k + 2.0 * MD;
        x += XS + w;
        if all.is_empty() || x > room {
            all.push(Vec::new());
            x = w;
        }
        all.last_mut().unwrap().push(i);
    }
    all
}

/// Where button `i` of a row of `n` goes, all as wide as each other.
pub fn place(u: &Ui, room: R, n: usize, i: usize) -> R {
    let gap = u.s(XS);
    let wide = (room.w - gap * (n - 1) as f32) / n as f32;
    let from = round((wide + gap) * i as f32);
    r(room.x + from, room.y, round((wide + gap) * i as f32 + wide) - from, room.h)
}

fn lines(n: usize, first: f32, next: f32) -> f32 {
    if n == 0 { 0.0 } else { (first + next * (n - 1) as f32) * lead() }
}

/// How much further apart lines are when texts are larger.
fn lead() -> f32 {
    text(1.0).max(1.0)
}

/// The size on screen of the picture below the text.
fn art(t: &Toast) -> Option<(f32, f32)> {
    art_size(t.art?)
}

/// The same for a picture of this size.
pub fn art_size((w, h): (f32, f32)) -> Option<(f32, f32)> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let high = room() * h / w;
    Some(if high > ART { (round(ART * w / h), ART) } else { (room(), round(high)) })
}

#[derive(Default)]
pub struct Toasts {
    cards: Vec<Card>,
    /// The height there is for them, at 100 %.
    pub room: f32,
    /// The scale texts were measured at.
    pub k: f32,
    /// The card under the pointer.
    over: Option<u32>,
    /// The caret shows.
    pub lit: bool,
}

/// What moves, and how soon something changes otherwise.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Pace {
    pub moves: bool,
    /// Milliseconds until a line is shorter by a step.
    pub next: Option<f32>,
}

impl Toasts {
    pub fn new(room: f32, k: f32) -> Toasts {
        Toasts { room, k, ..Toasts::default() }
    }

    /// How many there are, those that leave left out.
    pub fn len(&self) -> usize {
        self.cards.iter().filter(|c| c.leave.is_none()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    pub fn has(&self, id: u32) -> bool {
        self.cards.iter().any(|c| c.t.id == id && c.leave.is_none())
    }

    /// Down to where cards are, at 100 %, those that slide included.
    pub fn height(&self) -> f32 {
        self.cards.iter().filter(|c| c.y.is_some()).map(|c| c.slide.from.max(c.slide.to) + c.high).fold(0.0, f32::max)
    }

    /// Shows this one. `old`: the one it takes the place of.
    pub fn add(&mut self, t: Toast, old: Option<u32>, f: &Fonts, now: f32) {
        if let Some(c) = self.cards.iter_mut().find(|c| (Some(c.t.id) == old || c.t.id == t.id) && c.leave.is_none()) {
            (c.t, c.left, c.since, c.typed) = (t, 1.0, now, None);
            c.measure(f, self.k);
            // Its size changed, whatever becomes of holes.
            self.tighten(now);
            return self.seat(now);
        }
        let mut c = Card {
            t,
            title: Vec::new(),
            body: Vec::new(),
            rows: Vec::new(),
            high: 0.0,
            y: None,
            slide: Slide::default(),
            enter: Move::new(now, NORMAL),
            leave: None,
            left: 1.0,
            since: now,
            typed: None,
        };
        c.measure(f, self.k);
        self.cards.push(c);
        self.seat(now);
    }

    /// Gives a place to those that have none, if there is room.
    fn seat(&mut self, now: f32) {
        let most = prefs::num(S::NoteMost) as usize;
        // Against the edge the others make room, unless one of them is held where it is.
        let pushes = prefs::on(S::NoteNewest) && self.over.is_none() && !self.typing();
        let mut pushed = false;
        for i in 0..self.cards.len() {
            if self.cards[i].y.is_some() {
                continue;
            }
            let high = self.cards[i].high;
            if pushes {
                let seated = self.cards.iter().filter(|c| c.y.is_some() && c.leave.is_none());
                let (n, all) = seated.fold((0, 0.0), |(n, all), c| (n + 1, all + c.high + GAP));
                if (all + high <= self.room + 0.5 || n == 0) && (most == 0 || n < most) {
                    let c = &mut self.cards[i];
                    // Before all others, and before those that came just now.
                    (c.y, c.slide, c.enter, c.since) = (Some(-1.0 - i as f32), Slide::default(), Move::new(now, NORMAL), now);
                    pushed = true;
                }
                continue;
            }
            let mut taken: Vec<(f32, f32)> = self.cards.iter().filter(|c| c.leave.is_none()).filter_map(|c| c.y.map(|y| (y, y + c.high))).collect();
            taken.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut y = 0.0f32;
            for (top, end) in taken {
                if y + high <= top - GAP + 0.5 {
                    break;
                }
                y = y.max(end + GAP);
            }
            let seated = self.cards.iter().filter(|c| c.y.is_some() && c.leave.is_none()).count();
            if (y + high <= self.room + 0.5 || y == 0.0) && (most == 0 || seated < most) {
                let c = &mut self.cards[i];
                (c.y, c.slide, c.enter, c.since) = (Some(y), Slide { from: y, to: y, run: Move::default() }, Move::new(now, NORMAL), now);
            }
        }
        if pushed {
            self.tighten(now);
        }
    }

    /// Closes the gaps, then seats those that wait.
    fn pack(&mut self, now: f32) {
        if prefs::on(S::NoteClose) {
            self.tighten(now);
        }
        self.seat(now);
    }

    /// The one under the pointer does not move.
    fn tighten(&mut self, now: f32) {
        let mut order: Vec<usize> = (0..self.cards.len()).filter(|i| self.cards[*i].y.is_some() && self.cards[*i].leave.is_none()).collect();
        order.sort_by(|a, b| self.cards[*a].y.partial_cmp(&self.cards[*b].y).unwrap());
        let mut y = 0.0f32;
        for i in order {
            let c = &mut self.cards[i];
            let at = c.y.unwrap_or(0.0);
            if self.over == Some(c.t.id) || c.typed.is_some() {
                y = y.max(at + c.high + GAP);
                continue;
            }
            if (at - y).abs() > 0.5 {
                c.slide = Slide { from: c.slide.at(now).0, to: y, run: Move::new(now, NORMAL) };
                c.y = Some(y);
            }
            y += c.high + GAP;
        }
    }

    /// Texts are measured again: another scale, other fonts.
    pub fn measure(&mut self, f: &Fonts, now: f32) {
        for c in &mut self.cards {
            c.measure(f, self.k);
        }
        self.tighten(now);
        self.seat(now);
    }

    /// Sends one away.
    pub fn close(&mut self, id: u32, now: f32) {
        if let Some(c) = self.cards.iter_mut().find(|c| c.t.id == id && c.leave.is_none()) {
            c.left = c.time(now, self.over);
            c.leave = Some((Move::new(now, NORMAL), if c.y.is_some() { c.enter.at(now).0 } else { 0.0 }));
        }
    }

    pub fn clear(&mut self, now: f32) {
        let all: Vec<u32> = self.cards.iter().map(|c| c.t.id).collect();
        all.into_iter().for_each(|id| self.close(id, now));
    }

    /// Lets time pass: those that are over leave, those that left are gone. `k`: the largest scale.
    pub fn step(&mut self, now: f32, k: f32) -> Pace {
        let over: Vec<u32> = self.cards.iter().filter(|c| !c.still(self.over) && c.time(now, self.over) <= 0.0).map(|c| c.t.id).collect();
        over.into_iter().for_each(|id| self.close(id, now));
        let n = self.cards.len();
        self.cards.retain(|c| c.leave.is_none() || c.y.is_some() && c.shown(now).1);
        if self.cards.len() < n {
            self.pack(now);
        }
        let mut p = Pace::default();
        for c in self.cards.iter().filter(|c| c.y.is_some()) {
            p.moves |= c.shown(now).1 || c.slide.at(now).1;
            if !c.still(self.over) {
                // A pixel less at each end.
                let step = c.t.lasts.unwrap_or(STAY) * 2.0 / ((width() - 2.0 * MD) * k);
                p.next = Some(p.next.map_or(step, |n: f32| n.min(step)));
            }
        }
        p
    }

    /// The pointer is on this card now, and its time stands still.
    pub fn hover(&mut self, id: Option<Id>, now: f32) {
        let over = id.map(|i| i.1);
        if over != self.over {
            for c in &mut self.cards {
                (c.left, c.since) = (c.time(now, self.over), now);
            }
            self.over = over;
            if over.is_none() {
                self.pack(now);
            }
        }
    }

    pub fn typing(&self) -> bool {
        self.cards.iter().any(|c| c.typed.is_some() && c.leave.is_none())
    }

    fn typed(&mut self) -> Option<&mut Card> {
        self.cards.iter_mut().find(|c| c.typed.is_some() && c.leave.is_none())
    }

    /// Nobody types any more.
    pub fn leave(&mut self, now: f32) {
        for c in self.cards.iter_mut().filter(|c| c.typed.is_some()) {
            (c.typed, c.since) = (None, now);
        }
    }

    pub fn paste(&mut self, s: &str) {
        if let Some(f) = self.typed().and_then(|c| c.typed.as_mut()) {
            f.insert(s);
        }
    }

    pub fn selected(&mut self) -> String {
        self.typed().and_then(|c| c.typed.as_ref()).map_or(String::new(), |f| f.selected().into())
    }

    fn sent(&mut self, now: f32) -> Say {
        let Some(c) = self.typed() else { return Say::Nothing };
        let text = c.typed.as_ref().map_or(String::new(), |f| f.text.clone());
        if text.trim().is_empty() {
            return Say::Nothing;
        }
        let (id, n) = (c.t.id, c.t.reply.as_ref().map_or(0, |r| r.0));
        self.close(id, now);
        Say::Answered(id, n, Some(text))
    }

    pub fn key(&mut self, k: Key, m: Mods, now: f32) -> Say {
        match k {
            Key::Enter => self.sent(now),
            Key::Escape => {
                self.leave(now);
                Say::Draw
            }
            _ => match self.typed().and_then(|c| c.typed.as_mut()).and_then(|f| f.key(k, m)) {
                Some(_) => Say::Draw,
                None => Say::Nothing,
            },
        }
    }

    pub fn click(&mut self, id: Id, right: bool, now: f32) -> Say {
        let Some(c) = self.cards.iter_mut().find(|c| c.t.id == id.1 && c.leave.is_none()) else { return Say::Nothing };
        if right || id.0 == CROSS {
            self.close(id.1, now);
            return Say::Closed(id.1);
        }
        match id.0 {
            CARD => {
                self.close(id.1, now);
                Say::Opened(id.1)
            }
            WORDS => Say::Typing,
            SEND => self.sent(now),
            n => {
                let n = (n - ANSWER) as usize;
                if c.t.reply.as_ref().is_some_and(|r| r.0 == n) {
                    (c.left, c.typed) = (c.time(now, self.over), Some(Field::default()));
                    return Say::Typing;
                }
                self.close(id.1, now);
                Say::Answered(id.1, n, None)
            }
        }
    }

    /// The rows of pixels covered by the lines, in a picture `h` high.
    pub fn shrinking(&self, k: f32, h: i32) -> Vec<(i32, i32)> {
        let top = |c: &Card| c.y.map(|y| at(y, c.high, k, h as f32) as i32);
        self.cards.iter().filter_map(top).map(|y| (y.max(0), (y + line(k) as i32).min(h))).filter(|r| r.0 < r.1).collect()
    }

    /// The pile, from the top of `b`, or from its bottom at the bottom of a screen. `lines`: only what shrinks.
    pub fn draw(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures, lines: bool) {
        for c in &self.cards {
            if c.y.is_none() {
                continue;
            }
            let (y, _) = c.slide.at(u.now);
            let q = r(b.x, b.y + at(y, c.high, u.k, b.h), b.w, round(c.high * u.k));
            let left = c.time(u.now, self.over);
            card(c, u, q, pics, left, lines, self.lit);
        }
    }
}

/// Where a card's top is in a picture `h` high.
fn at(y: f32, high: f32, k: f32, h: f32) -> f32 {
    if corner().1 > 0 { h - round(y * k) - round(high * k) } else { round(y * k) }
}

/// What the line of a card covers.
pub fn line(k: f32) -> f32 {
    ceil(LINE * k) + 1.0
}

fn card(c: &Card, u: &mut Ui, q: R, pics: &mut dyn Pictures, left: f32, only: bool, lit: bool) {
    let (t, k) = (&c.t, u.k);
    let (shown, _) = c.shown(u.now);
    if shown <= 0.0 {
        return;
    }
    let (clip, alpha) = (u.c.clip, u.c.alpha);
    // It comes from the side it is on: more and more of it shows.
    let (sx, sy) = corner();
    let (wide, high) = if sx == 0 { (q.w, round(q.h * shown)) } else { (round(q.w * shown), q.h) };
    let mut part = r(if sx > 0 { q.right() - wide } else { q.x }, if sx == 0 && sy > 0 { q.bottom() - high } else { q.y }, wide, high);
    if only {
        part.h = line(k);
    }
    u.c.clip = clip.both(&part);
    let rad = u.rad(RADIUS_XL);
    let (edge, ink) = if t.urgent { (u.s(3.0), u.p.error) } else { (u.outline(S::NoteEdge), u.p.edge(S::NoteInk)) };
    u.c.fill(q, rad, u.p.surface, prefs::num(S::NoteAlpha));
    if prefs::on(S::NoteBorder) && edge > 0.0 {
        u.c.border(q, rad, edge, ink, 1.0);
    }

    // What is on it slides a little less far, and gets clearer.
    let far = round(12.0 * k * (1.0 - shown));
    let (slid, down) = if sx == 0 { (0.0, far * sy as f32) } else { (far * sx as f32, 0.0) };
    let at = |x: f32, y: f32| (q.x + slid + round(x * k), q.y + down + round(y * k));
    u.c.alpha = alpha * ((shown - 0.15) / 0.85).clamp(0.0, 1.0);
    if (t.lasts.is_some() || t.urgent) && prefs::on(S::NoteLine) {
        let (all, h) = (u.s(width() - 2.0 * MD), u.s(LINE));
        let w = if t.lasts.is_some() { round(all * left / 2.0) * 2.0 } else { all };
        u.c.fill(r(q.x + slid + u.s(MD) + round((all - w) / 2.0), q.y, w, h), h / 2.0, if t.urgent { u.p.error } else { u.p.primary }, 1.0);
    }
    if only {
        (u.c.clip, u.c.alpha) = (clip, alpha);
        return;
    }
    u.hit(part, Id(CARD, t.id));

    let (x, y) = at(MD, LINE + MD);
    let icon = r(x, y, u.s(ICON), u.s(ICON));
    let pic = if t.icon.is_none() { pics.get(Pic::Note(t.id), icon.w as i32) } else { None };
    match pic {
        Some(p) => u.c.picture(p, icon, if t.round { icon.w / 2.0 } else { u.rad(RADIUS_MD * ICON / 36.0) }, 1.0),
        None => u.icon(t.icon.unwrap_or(icons::BELL), 24.0, icon.cx() + 0.5 * k, icon.cy(), u.p.on_surface_variant, 1.0),
    }

    let mut top = LINE + MD;
    for (i, l) in c.title.iter().enumerate() {
        let (x, y) = at(LEFT, top + (12.0 + 23.0 * i as f32) * lead());
        u.label(Face::Bold, TITLE, l, x, y, u.s(room() + SM), u.p.on_surface, 1.0);
    }
    top += lines(c.title.len(), 24.0, 22.0);
    for (i, l) in c.body.iter().enumerate() {
        let (x, y) = at(LEFT, top + (10.5 + 20.0 * i as f32) * lead());
        // Already cut into lines, which may be longer by a space: not to be cut again.
        u.label(Face::Regular, BODY, l, x, y, u.s(room() + SM), u.p.on_surface_variant, 1.0);
    }
    top += lines(c.body.len(), 21.0, 19.5);
    if let Some((w, h)) = art(t) {
        let (x, y) = at(LEFT, top + XS);
        if let Some(p) = pics.get(Pic::Art(t.id), u.s(w) as i32) {
            u.c.picture(p, r(x, y, u.s(w), u.s(h)), u.rad(RADIUS_MD), 1.0);
        }
        top += h + 2.0 * XS;
    }
    if let Some(f) = &c.typed {
        let (x, y) = at(LEFT + XS, top + XS);
        let room = u.s(room() - 2.0 * XS);
        let send = u.s(CONTROL_SM);
        let hint = t.reply.as_ref().map_or("", |r| r.1.as_str());
        u.typed(r(x, y, room - send - u.s(SM), send), Id(WORDS, t.id), f, lit, hint, CAPTION, SM + 3.0);
        u.button(r(x + room - send, y, send, send), Id(SEND, t.id), Look::Default, Some(icons::SEND), BODY, "", false, true);
    } else {
        for (n, row) in c.rows.iter().enumerate() {
            let (x, y) = at(LEFT + XS, top + XS + (CONTROL + XS) * n as f32);
            let room = r(x, y, u.s(room() - 2.0 * XS), u.s(CONTROL));
            for (i, a) in row.iter().enumerate() {
                let b = place(u, room, row.len(), i);
                let id = Id(ANSWER + *a as u16, t.id);
                let s = u.skin(Look::Default, id, false, true);
                u.wear(b, u.rad(RADIUS_MD), &s, 1.0);
                match t.icons.get(*a) {
                    Some(i) => u.icon(*i, BODY, b.cx(), b.cy(), s.ink, 1.0),
                    None => u.centred(Face::Regular, CAPTION, &t.answers[*a], b.cx(), b.cy(), b.w - u.s(SM), s.ink, 1.0),
                }
                u.hit(b, id);
            }
        }
    }
    top += if c.typed.is_some() { CONTROL_SM + 2.0 * XS } else { c.answers() };
    if !t.app.is_empty() && prefs::on(S::NoteApp) {
        let (x, y) = at(LEFT + room() - XS, top + 12.5);
        let w = u.wide(Face::Regular, MINI, &t.app).min(u.s(room() - 2.0 * XS));
        u.label(Face::Regular, MINI, &t.app, x - w, y, w + 1.0, u.p.on_surface_variant, 1.0);
    }
    u.c.alpha = alpha;
    if prefs::on(S::Crosses) {
        let cross = r(q.right() - u.s(MD) - u.s(CLOSE), q.y + u.s(MD), u.s(CLOSE), u.s(CLOSE));
        u.button(cross, Id(CROSS, t.id), Look::Ghost, Some(icons::CLOSE), MD, "", false, true);
    }
    u.c.clip = clip;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pile(n: u32) -> (Toasts, Fonts) {
        let f = Fonts::new();
        let mut t = Toasts::new(1000.0, 1.0);
        for id in 1..=n {
            t.add(Toast { id, app: "a".into(), title: "Titre".into(), body: "Texte".into(), lasts: Some(STAY), ..Toast::default() }, None, &f, 0.0);
        }
        (t, f)
    }

    #[test]
    fn piles_and_packs() {
        let (mut t, f) = pile(3);
        let ys = |t: &Toasts| t.cards.iter().map(|c| (c.t.id, c.y.unwrap() as i32)).collect::<Vec<_>>();
        assert_eq!(ys(&t), [(1, 0), (2, 105), (3, 210)]);
        t.close(2, 300.0);
        assert!(t.step(400.0, 1.0).moves);
        assert_eq!(t.cards.len(), 3);
        t.step(501.0, 1.0);
        assert_eq!(ys(&t), [(1, 0), (3, 105)]);
        // The same notification changes: it stays where it is.
        t.add(Toast { id: 9, title: "Autre".into(), body: "Texte".into(), ..Toast::default() }, Some(1), &f, 600.0);
        assert_eq!(ys(&t), [(9, 0), (3, 80)]);
    }

    #[test]
    fn pushes_and_leaves_holes() {
        let (mut t, f) = pile(2);
        prefs::with(&[(S::NoteNewest, prefs::Value::On(true)), (S::NoteClose, prefs::Value::On(false))], || {
            t.add(Toast { id: 3, app: "a".into(), title: "Titre".into(), body: "Texte".into(), ..Toast::default() }, None, &f, 0.0);
            let ys = |t: &Toasts| t.cards.iter().map(|c| (c.t.id, c.y.unwrap() as i32)).collect::<Vec<_>>();
            assert_eq!(ys(&t), [(1, 105), (2, 210), (3, 0)]);
            t.close(1, 300.0);
            t.step(501.0, 1.0);
            assert_eq!(ys(&t), [(2, 210), (3, 0)]);
        });
    }

    #[test]
    fn time_stands_still_under_the_pointer() {
        let (mut t, _) = pile(2);
        t.hover(Some(Id(CARD, 1)), 3000.0);
        t.step(6001.0, 1.0);
        assert!(t.has(1) && !t.has(2));
        t.hover(None, 10_000.0);
        t.step(12_900.0, 1.0);
        assert!(t.has(1));
        t.step(13_001.0, 1.0);
        assert!(!t.has(1));
        t.step(13_300.0, 1.0);
        assert!(t.is_empty());
    }

    #[test]
    fn waits_for_room() {
        let (mut t, _) = pile(12);
        assert_eq!(t.cards.iter().filter(|c| c.y.is_none()).count(), 3);
        t.step(6001.0, 1.0);
        assert!(!t.has(1) && t.has(12));
        t.step(6300.0, 1.0);
        assert_eq!(t.cards.len(), 3);
        assert_eq!(t.cards[0].y, Some(0.0));
        assert!(t.step(12_000.0, 1.0).next.is_some());
    }

    #[test]
    fn answers() {
        let (mut t, f) = pile(1);
        t.add(Toast { id: 5, title: "?".into(), answers: ["Oui".into(), "Répondre".into()].into(), reply: Some((1, "Message".into())), ..Toast::default() }, None, &f, 0.0);
        assert_eq!(t.click(Id(ANSWER + 1, 5), false, 300.0), Say::Typing);
        t.key(Key::Char('o'), Mods::default(), 300.0);
        t.key(Key::Char('k'), Mods::default(), 300.0);
        assert_eq!(t.key(Key::Enter, Mods::default(), 300.0), Say::Answered(5, 1, Some("ok".into())));
        assert_eq!(t.click(Id(CARD, 1), true, 300.0), Say::Closed(1));
    }
}
