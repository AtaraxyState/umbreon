//! Notifications received, by application.
use super::*;
use crate::toast::{place, rows};
use alloc::format;

pub const FIRST: u16 = 70;
pub const LAST: u16 = 73;
const AGE: u16 = 70;
/// By place in the list drawn: throw away, unfold; a button by note (upper bits) and place.
const DROP: u16 = 71;
const OPEN: u16 = 72;
const ANSWER: u16 = 73;
pub const CLEAR: Id = Id(8, 0);
pub const QUIET: Id = Id(9, 0);

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    /// "just now", "3 minutes ago".
    pub when: String,
    /// Days ago: 0, 1, more.
    pub age: u32,
    /// What can be answered: a key, and what the button says.
    pub answers: Vec<(String, String)>,
    /// Instead of a picture.
    pub icon: Option<char>,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    One,
    /// Several of the same application, shown as the last one.
    Pile,
    /// Their heading once unfolded, and each of them.
    Head,
    Child,
}

/// What the list shows, from top to bottom: a note by its place in `Info::notes`.
struct Item {
    note: usize,
    kind: Kind,
    count: usize,
}

#[derive(Default)]
pub(super) struct Shown {
    filter: u32,
    was: u32,
    run: Move,
    /// Applications unfolded, and long notes.
    piles: Vec<u32>,
    long: Vec<u32>,
}

/// Height of one line of a card's text.
const LINE: f32 = 21.25;

impl Control {
    fn items(&self, filter: u32) -> Vec<Item> {
        let all = &self.info.notes;
        let grouped = prefs::on(prefs::S::NoteGroup);
        let ok = |n: &Note| filter == 0 || n.age.min(2) + 1 == filter;
        let mut out: Vec<Item> = Vec::new();
        for (i, n) in all.iter().enumerate().filter(|(_, n)| ok(n)) {
            if !grouped {
                out.push(Item { note: i, kind: Kind::One, count: 1 });
                continue;
            }
            if all[..i].iter().any(|o| ok(o) && o.app == n.app) {
                continue;
            }
            let of: Vec<usize> = (i..all.len()).filter(|&j| ok(&all[j]) && all[j].app == n.app).collect();
            let open = self.notes.piles.contains(&crate::search::hash(&n.app));
            let kind = match (of.len(), open) {
                (1, _) => Kind::One,
                (_, false) => Kind::Pile,
                _ => Kind::Head,
            };
            out.push(Item { note: i, kind, count: of.len() });
            if kind == Kind::Head {
                out.extend(of.into_iter().map(|note| Item { note, kind: Kind::Child, count: 1 }));
            }
        }
        out
    }

    pub(super) fn notifications(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures) {
        let ground = u.p.surface_container;
        let names = [(None, "All"), (None, "Today"), (None, "Yesterday"), (None, "Older")];
        u.segments(at(u, &b, 0.0, 0.0, 497.0, 38.0), AGE, &names, self.notes.filter as usize, ground, CAPTION);
        let room = at(u, &b, 0.0, 50.0, 497.0, 398.0);

        // The old list fades out a little to the side, then the new one fades in from the other side. Nothing goes out of the
        // list's room.
        let (half, n) = (lasts(FAST), u.now - self.notes.run.start);
        let going = self.notes.run.ms > 0.0 && n < 2.0 * half;
        let way = if self.notes.filter > self.notes.was { u.s(28.0) } else { -u.s(28.0) };
        let (filter, dx, alpha) = if !going {
            (self.notes.filter, 0.0, 1.0)
        } else if n < half {
            let (t, _) = Move::new(self.notes.run.start, FAST).at(u.now);
            (self.notes.was, -way * t, 1.0 - t)
        } else {
            let (t, _) = Move::new(self.notes.run.start + half, FAST).at(u.now);
            (self.notes.filter, way * (1.0 - t), t)
        };
        u.busy |= going;
        let old = u.c.alpha;
        u.c.alpha = old * alpha;

        let items = self.items(filter);
        if items.is_empty() {
            let (title, body) = if self.info.notes.is_empty() { ("No Notifications", "Recent notifications will show here.") } else { ("Nothing here", "No notifications match this filter.") };
            let q = at(u, &b, 0.0, 50.0, 497.0, 82.0);
            let clip = u.c.clip;
            u.c.clip = room.both(&clip);
            let q = r(q.x + round(dx), q.y, q.w, q.h);
            u.card(q);
            u.label(Face::Bold, BODY, title, q.x + u.s(MD), q.y + u.s(27.0), q.w - u.s(24.0), u.p.on_surface, 1.0);
            u.label(Face::Regular, BODY, body, q.x + u.s(MD), q.y + u.s(55.5), q.w - u.s(24.0), u.p.on_surface_variant, 1.0);
            (u.c.clip, u.c.alpha) = (clip, old);
            return;
        }
        // Texts first: what does not fit scrolls, which leaves less room for them.
        let mut wide = 497.0;
        let mut cards = self.lay(u, &items, wide);
        let tall = |c: &[Card]| c.iter().map(|c| c.high + 12.0).sum::<f32>() - 12.0;
        if u.s(tall(&cards)) > room.h {
            wide = 485.0;
            cards = self.lay(u, &items, wide);
        }
        let (view, down) = self.roll(u, room, u.s(tall(&cards)));
        let mut y = 0.0;
        for (n, (i, c)) in items.iter().zip(&cards).enumerate() {
            let inset = if i.kind == Kind::Child { 16.0 } else { 0.0 };
            let q = at(u, &view, inset, y, wide - inset, c.high);
            let q = r(q.x + round(dx), q.y - down, q.w, q.h);
            y += c.high + 12.0;
            if q.bottom() > room.y && q.y < room.bottom() {
                self.note(u, q, n as u32, i, c, pics, !going);
            }
        }
        u.c.alpha = old;
        self.rolled(u);
    }

    fn lay(&self, u: &Ui, items: &[Item], wide: f32) -> Vec<Card> {
        items
            .iter()
            .map(|i| {
                let n = &self.info.notes[i.note];
                if i.kind == Kind::Head {
                    return Card { high: 60.0, title: Vec::new(), body: Vec::new(), rows: Vec::new(), more: true };
                }
                let room = u.s(wide - 24.0 - if i.kind == Kind::Child { 16.0 } else { 0.0 });
                let open = self.notes.long.contains(&n.id) && i.kind != Kind::Pile;
                let cut = |face, t: &str, lines| {
                    let all = u.f.wrap(face, t, text(BODY) * u.k, room, 500);
                    if open || all.len() <= lines { (all, false) } else { (u.f.wrap(face, t, text(BODY) * u.k, room, lines), true) }
                };
                let (title, a) = cut(Face::Bold, if n.title.is_empty() { "Untitled notification" } else { &n.title }, 2);
                let (body, b) = cut(Face::Regular, &n.body, 3);
                let lines = |v: &[String]| if v.is_empty() { 0.0 } else { 8.0 + LINE + 20.0 * (v.len() - 1) as f32 };
                let rows = rows(u.f, u.k, n.answers.iter().map(|a| a.1.as_str()), room / u.k);
                let high = 60.0 + lines(&title) + lines(&body) + if rows.is_empty() { 0.0 } else { SM - XS + (CONTROL + XS) * rows.len() as f32 };
                Card { high, title, body, rows, more: a || b || open || i.kind == Kind::Pile }
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn note(&self, u: &mut Ui, q: R, at: u32, i: &Item, c: &Card, pics: &mut dyn Pictures, live: bool) {
        let n = &self.info.notes[i.note];
        u.card(q);
        let x = q.x + u.s(MD);
        let icon = r(x, q.y + u.s(MD), u.s(36.0), u.s(36.0));
        let cy = icon.cy();
        match pics.get(Pic::Note(n.id), icon.w as i32) {
            Some(p) => u.c.picture(p, icon, u.rad(RADIUS_MD), 1.0),
            None => u.icon(n.icon.unwrap_or(icons::BELL), 22.0, icon.cx(), cy, u.p.on_surface_variant, 1.0),
        }
        let end = q.right() - u.s(MD);
        let k = u.k;
        let button = |n: f32| r(end - round((32.0 + 36.0 * n) * k), round(cy - 16.0 * k), round(32.0 * k), round(32.0 * k));
        if live {
            u.button(button(0.0), Id(DROP, at), Look::Ghost, Some(icons::TRASH), BODY, "", false, true);
            if c.more {
                let open = i.kind == Kind::Head || self.notes.long.contains(&n.id) && i.kind != Kind::Pile;
                u.button(button(1.0), Id(OPEN, at), Look::Ghost, Some(if open { icons::CHEVRON_UP } else { icons::CHEVRON_DOWN }), BODY, "", false, true);
            }
        }
        let left = icon.right() + u.s(SM);
        let meta = if i.kind == Kind::Head { n.app.clone() } else { format!("{} • {}", n.app, n.when) };
        let w = u.label(Face::Regular, MINI, &meta, left, cy, end - left - u.s(100.0), u.p.on_surface_variant, 1.0);
        if i.count > 1 {
            let (t, size) = (format!("{}", i.count), MINI * 0.9);
            let q = r(round(left + w + u.s(SM)), round(cy - u.s(8.5)), round(u.wide(Face::Bold, size, &t) + u.s(SM)), u.s(17.0));
            let fill = blend(u.p.surface, u.p.tertiary, 0.3);
            u.c.fill(q, u.rad(RADIUS_SM), fill, 1.0);
            u.centred(Face::Bold, size, &t, q.cx(), q.cy(), q.w, readable(u.p.tertiary, fill), 1.0);
        }
        let mut y = icon.bottom();
        for (v, face, ink) in [(&c.title, Face::Bold, u.p.on_surface), (&c.body, Face::Regular, u.p.on_surface_variant)] {
            if v.is_empty() {
                continue;
            }
            for (n, t) in v.iter().enumerate() {
                u.label(face, BODY, t, x, y + u.s(SM + LINE / 2.0 + 20.0 * n as f32), end - x + 2.0, ink, 1.0);
            }
            y += u.s(SM + LINE + 20.0 * (v.len() - 1) as f32);
        }
        y += u.s(SM);
        for row in &c.rows {
            for (at, k) in row.iter().enumerate() {
                let b = place(u, r(x, y, end - x, u.s(CONTROL)), row.len(), at);
                let id = Id(ANSWER, (i.note as u32) << 8 | *k as u32);
                let s = u.skin(Look::Default, id, false, true);
                u.wear(b, u.rad(RADIUS_MD), &s, 1.0);
                u.centred(Face::Regular, CAPTION, &n.answers[*k].1, b.cx(), b.cy(), b.w - u.s(SM), s.ink, 1.0);
                if live {
                    u.hit(b, id);
                }
            }
            y += u.s(CONTROL + XS);
        }
    }

    /// Next to the title: throw everything away, and be left alone.
    pub(super) fn note_buttons(&self, u: &mut Ui, quiet: R, clear: R) {
        let on = self.info.quiet;
        u.button(quiet, QUIET, Look::Default, Some(if on { icons::BELL_OFF } else { icons::BELL }), BODY, "", on, true);
        if !self.info.notes.is_empty() {
            u.button(clear, CLEAR, Look::Danger, Some(icons::TRASH), BODY, "", false, true);
        }
    }

    pub(super) fn click_notes(&mut self, id: Id, a: &At) -> Go {
        let flip = |v: &mut Vec<u32>, k: u32| match v.iter().position(|x| *x == k) {
            Some(n) => {
                v.swap_remove(n);
            }
            None => v.push(k),
        };
        let items = self.items(self.notes.filter);
        let item = items.get(id.1 as usize);
        match id.0 {
            AGE if id.1 != self.notes.filter => {
                let s = &mut self.notes;
                (s.was, s.filter, s.run) = (s.filter, id.1, Move::new(a.now, 2.0 * FAST));
                self.rolls[self.tab] = Roll::default();
                Go::Draw
            }
            DROP => {
                let Some(i) = item else { return Go::Stay };
                let app = self.info.notes[i.note].app.clone();
                let own = self.info.notes[i.note].id;
                let whole = matches!(i.kind, Kind::Pile | Kind::Head);
                let (gone, kept) = core::mem::take(&mut self.info.notes).into_iter().partition(|n: &Note| if whole { n.app == app } else { n.id == own });
                self.info.notes = kept;
                Go::Act(Act::Drop(gone.iter().map(|n| n.id).collect()))
            }
            OPEN => {
                let Some(i) = item else { return Go::Stay };
                let n = &self.info.notes[i.note];
                match i.kind {
                    Kind::Pile | Kind::Head => flip(&mut self.notes.piles, crate::search::hash(&n.app)),
                    _ => flip(&mut self.notes.long, n.id),
                }
                Go::Draw
            }
            ANSWER => match self.info.notes.get((id.1 >> 8) as usize) {
                Some(n) => n.answers.get((id.1 & 0xFF) as usize).map_or(Go::Stay, |k| Go::Act(Act::Answer(n.id, k.0.clone()))),
                None => Go::Stay,
            },
            _ => Go::Stay,
        }
    }

    pub(super) fn clear_notes(&mut self) -> Go {
        Go::Act(Act::Drop(core::mem::take(&mut self.info.notes).iter().map(|n| n.id).collect()))
    }
}

/// A note's texts, cut into lines, and how high it is at 100 %.
struct Card {
    high: f32,
    title: Vec<String>,
    body: Vec<String>,
    /// The buttons of each row.
    rows: Vec<Vec<usize>>,
    /// There is more to see.
    more: bool,
}
