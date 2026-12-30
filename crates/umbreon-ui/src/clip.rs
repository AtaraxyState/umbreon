//! What was copied before: the list, what is in the chosen one, and pinned ones that stay.
use crate::canvas::*;
use crate::edit::{Field, Key, Mods};
use crate::font::Face;
use crate::icons;
use crate::num::*;
use crate::prefs::{self, S};
use crate::search::lower;
use crate::style::*;
use crate::ui::*;
use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};

const WIDE: f32 = 720.0;
const TALL: f32 = 560.0;
const ROW: f32 = 49.0;
const LEAD: f32 = 40.0;
/// Height of a line of text in the preview.
const LINE: f32 = 20.0;
/// How much of it is shown.
const LETTERS: usize = 8000;
const LINES: usize = 200;

/// Pinned ones do not count.
pub const MOST_BYTES: u64 = 256 << 20;

const ROWS: u16 = 1;
const FIELD: u16 = 2;
const CROSS: u16 = 3;
const SCROLL: u16 = 4;
const PAGE: u16 = 5;
const CLEAR: u16 = 6;
const COPY: u16 = 7;
const PIN: u16 = 8;
const DELETE: u16 = 9;
const CLOSE: u16 = 10;
const CANCEL: u16 = 11;
const KEEP: u16 = 12;
const SURE: u16 = 13;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Kind {
    #[default]
    Text,
    /// Files: their paths, one per line.
    Files,
    /// Kept as a png.
    Image,
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Entry {
    pub id: u32,
    pub kind: Kind,
    /// Its beginning, on one line.
    pub title: String,
    /// In bytes, and what tells it from the others.
    pub size: u64,
    pub hash: u64,
    /// In pixels.
    pub shape: (u32, u32),
    /// Seconds since 1970.
    pub when: u64,
    pub pinned: bool,
}

/// What it asks of the computer.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    /// Copies this one, and pastes it where one was typing if so asked.
    Put(u32, bool),
    /// The list changed and these are gone from it. Then the panel closes, if so asked.
    Keep(Vec<u32>, bool),
}

/// What one must say twice.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Sure {
    Clear,
    Delete(u32),
}

#[derive(Default)]
pub struct Clip {
    /// The pinned ones first, then from the newest to the oldest.
    pub all: Vec<Entry>,
    /// Seconds since 1970, and what to add to get the time of this place.
    pub time: u64,
    pub shift: i64,
    /// The text of the one shown, and whether there is more of it.
    pub body: Option<(u32, String, bool)>,
    /// Pictures shown that are not there: which, how wide and how high.
    pub wanted: Vec<(Pic, i32, i32)>,
    /// Those that match, by their place.
    seen: Vec<usize>,
    selected: usize,
    field: Field,
    focus: bool,
    blink: f32,
    roll: Roll,
    page: Roll,
    ask: Option<Sure>,
    /// The body cut into lines, and for which width.
    lines: (u32, f32, Vec<String>),
    k: f32,
    at: R,
}

/// On one line, its first 200 bytes.
pub fn title(text: &str) -> String {
    let end = (0..=text.len().min(200)).rev().find(|n| text.is_char_boundary(*n)).unwrap_or(0);
    let mut out = String::new();
    for w in text[..end].split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

/// What of it is shown, and whether that is not all.
pub fn body(text: &str) -> (String, bool) {
    let mut out = String::new();
    let (mut letters, mut lines) = (0, 1);
    for c in text.chars() {
        if letters == LETTERS || c == '\n' && lines == LINES {
            return (out, true);
        }
        letters += 1;
        match c {
            '\n' => {
                lines += 1;
                out.push(c);
            }
            '\t' => out.push_str("    "),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    (out, false)
}

fn bytes(n: u64) -> String {
    let (mut v, mut unit) = (n as f64, "B");
    for u in ["KB", "MB", "GB"] {
        if v >= 1024.0 {
            (v, unit) = (v / 1024.0, u);
        }
    }
    if unit == "B" { format!("{n} B") } else { format!("{v:.1} {unit}") }
}

/// The day of a number of days since 1970: month (from 0) and day.
fn day(days: i64) -> (usize, i64) {
    // From 1 March 0000, so that the leap day is a year's last.
    let z = days + 719_468;
    let of = z.rem_euclid(146_097);
    let year = (of - of / 1460 + of / 36_524 - of / 146_096) / 365;
    let d = of - (365 * year + year / 4 - year / 100);
    let m = (5 * d + 2) / 153;
    ((m as usize + 2) % 12, d - (153 * m + 2) / 5 + 1)
}

fn ago(now: u64, when: u64, shift: i64) -> String {
    let s = now.saturating_sub(when);
    match s {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", s / 60),
        3600..86400 => format!("{} hr ago", s / 3600),
        86400..604_800 => format!("{} day{} ago", s / 86400, if s < 172_800 { "" } else { "s" }),
        _ => {
            let (m, d) = day((when as i64 + shift).div_euclid(86400));
            format!("{} {d:>2}", ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m])
        }
    }
}

/// The colour a text names, as style sheets write them: "#d7729f", "rgb(215 114 159)", "hsl(333deg, 56%, 65%)".
pub fn css(text: &str) -> Option<(u32, f32)> {
    let t = text.trim();
    if let Some(h) = t.strip_prefix('#') {
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(h, 16).ok()?;
        let double = |v: u32| (v >> 8 & 15) * 0x11_0000 | (v >> 4 & 15) * 0x1100 | (v & 15) * 0x11;
        return match h.len() {
            3 => Some((double(v), 1.0)),
            4 => Some((double(v >> 4), (v & 15) as f32 / 15.0)),
            6 => Some((v, 1.0)),
            8 => Some((v >> 8, (v & 255) as f32 / 255.0)),
            _ => None,
        };
    }
    if t.len() > 60 {
        return None;
    }
    let t = lower(t);
    let (name, rest) = t.strip_suffix(')')?.split_once('(')?;
    // Three values and maybe how opaque it is, after a comma or a slash.
    let v: Vec<&str> = rest.split([',', '/', ' ']).filter(|p| !p.is_empty()).collect();
    if !(3..=4).contains(&v.len()) {
        return None;
    }
    let part = |s: &str, whole: f32| -> Option<f32> {
        let (n, most) = s.strip_suffix('%').map_or((s, whole), |n| (n, 100.0));
        n.parse::<f32>().ok().filter(|n| (0.0..=most).contains(n)).map(|n| n / most)
    };
    let alpha = v.get(3).map_or(Some(1.0), |a| part(a, 1.0))?;
    let c = match name {
        "rgb" | "rgba" => [part(v[0], 255.0)?, part(v[1], 255.0)?, part(v[2], 255.0)?],
        "hsl" | "hsla" if v[1].ends_with('%') && v[2].ends_with('%') => {
            let units = [("deg", 1.0), ("grad", 0.9), ("rad", 180.0 / core::f32::consts::PI), ("turn", 360.0)];
            let (n, by) = units.iter().find_map(|(u, by)| Some((v[0].strip_suffix(u)?, *by))).unwrap_or((v[0], 1.0));
            let (h, s, l) = (n.parse::<f32>().ok()? * by / 30.0, part(v[1], 1.0)?, part(v[2], 1.0)?);
            let a = s * l.min(1.0 - l);
            [0.0, 8.0, 4.0].map(|n| {
                let k = n + h - floor((n + h) / 12.0) * 12.0;
                l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
            })
        }
        _ => return None,
    };
    let b = |v: f32| (v * 255.0 + 0.5) as u32;
    Some((b(c[0]) << 16 | b(c[1]) << 8 | b(c[2]), alpha))
}

impl Clip {
    // ---- the list ----

    fn pins(&self) -> usize {
        self.all.iter().take_while(|e| e.pinned).count()
    }

    pub fn find(&self, id: u32) -> Option<&Entry> {
        self.all.iter().find(|e| e.id == id)
    }

    /// The latest that is not pinned.
    pub fn latest(&self) -> Option<&Entry> {
        self.all.get(self.pins())
    }

    /// Everything but the contents, one per line, and back.
    pub fn save(&self) -> String {
        let mut out = String::new();
        for e in &self.all {
            out.push_str(&format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n", e.id, e.kind as u8, e.size, e.hash, e.shape.0, e.shape.1, e.when, e.pinned as u8, e.title));
        }
        out
    }

    pub fn restore(&mut self, s: &str) {
        let one = |l: &str| {
            let mut p = l.splitn(9, '\t');
            let mut n = || p.next()?.parse::<u64>().ok();
            let (id, kind, size, hash, shape, when, pinned) = (n()?, n()?, n()?, n()?, (n()? as u32, n()? as u32), n()?, n()?);
            let kind = *[Kind::Text, Kind::Files, Kind::Image].get(kind as usize)?;
            Some(Entry { id: id as u32, kind, title: p.next()?.into(), size, hash, shape, when, pinned: pinned == 1 })
        };
        self.all = s.lines().filter_map(one).collect();
        self.all.sort_by_key(|e| !e.pinned);
        self.again(None);
    }

    /// Something was copied. None if it is pinned or was the last one already, else what had to leave for it.
    pub fn add(&mut self, mut e: Entry) -> Option<Vec<u32>> {
        let n = self.pins();
        if self.all.iter().take(n + 1).any(|o| (o.size, o.hash, o.kind) == (e.size, e.hash, e.kind)) {
            return None;
        }
        e.id = self.all.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        let was = self.chosen().map(|e| e.id);
        self.all.insert(n, e);
        let gone = self.trim();
        self.again(was);
        Some(gone)
    }

    /// Fewer may be kept from now on. Gives those that go.
    pub fn trimmed(&mut self) -> Vec<u32> {
        let was = self.chosen().map(|e| e.id);
        let gone = self.trim();
        self.again(was);
        gone
    }

    fn trim(&mut self) -> Vec<u32> {
        let (n, mut gone) = (self.pins(), Vec::new());
        while self.all.len() - n > prefs::num(S::ClipMost) as usize {
            gone.extend(self.all.pop().map(|e| e.id));
        }
        // Too heavy: only pictures can be, so the oldest picture leaves, not the texts of a whole day.
        let mut heavy: u64 = self.all[n..].iter().map(|e| e.size).sum();
        while heavy > MOST_BYTES && self.all.len() > n {
            let i = self.all[n..].iter().rposition(|e| e.kind == Kind::Image).map_or(self.all.len() - 1, |i| n + i);
            let e = self.all.remove(i);
            heavy -= e.size;
            gone.push(e.id);
        }
        gone
    }

    /// The file this picture came from was thrown away: it goes too, unless it is pinned.
    pub fn forget(&mut self, hash: u64, size: u64) -> Vec<u32> {
        let was = self.chosen().map(|e| e.id);
        let (gone, kept) = core::mem::take(&mut self.all).into_iter().partition(|e: &Entry| !e.pinned && (e.hash, e.size) == (hash, size));
        self.all = kept;
        self.again(was);
        gone.iter().map(|e: &Entry| e.id).collect()
    }

    /// Used again: the newest one, unless it is pinned.
    fn promote(&mut self, id: u32) {
        if let Some(i) = self.all.iter().position(|e| e.id == id && !e.pinned) {
            let e = self.all.remove(i);
            let n = self.pins();
            self.all.insert(n, Entry { when: self.time, ..e });
        }
    }

    fn pin(&mut self, id: u32) {
        if let Some(i) = self.all.iter().position(|e| e.id == id) {
            let mut e = self.all.remove(i);
            e.pinned = !e.pinned;
            let n = if e.pinned { 0 } else { self.pins() };
            self.all.insert(n, e);
        }
        self.again(Some(id));
    }

    // ---- what is shown ----

    fn chosen(&self) -> Option<&Entry> {
        self.all.get(*self.seen.get(self.selected)?)
    }

    /// The one whose text is to be shown and is not there.
    pub fn missing(&self) -> Option<u32> {
        let e = self.chosen()?;
        (e.kind != Kind::Image && self.body.as_ref().is_none_or(|b| b.0 != e.id)).then_some(e.id)
    }

    /// After the list or the filter changed. `keep`: the one to stay on, if it is still there.
    fn again(&mut self, keep: Option<u32>) {
        let want = lower(self.field.text.trim());
        self.seen = (0..self.all.len()).filter(|n| want.is_empty() || lower(&self.all[*n].title).contains(&want)).collect();
        let same = self.seen.iter().position(|n| Some(self.all[*n].id) == keep);
        self.selected = same.unwrap_or(self.selected).min(self.seen.len().saturating_sub(1));
        if same.is_none() {
            self.page = Roll::default();
        }
    }

    fn select(&mut self, n: usize, now: f32) {
        if n != self.selected {
            (self.selected, self.page, self.ask) = (n, Roll::default(), None);
        }
        let each = self.each();
        self.roll.show(n as f32 * each, each - self.gap(), now);
    }

    fn gap(&self) -> f32 {
        round(XS * self.k)
    }

    fn each(&self) -> f32 {
        round(ROW * self.k) + self.gap()
    }

    fn put(&mut self, paste: bool) -> Go {
        let Some(id) = self.chosen().map(|e| e.id) else { return Go::Stay };
        self.promote(id);
        self.again(Some(id));
        Go::Clip(Ask::Put(id, paste))
    }

    fn delete(&mut self, id: u32) -> Go {
        self.all.retain(|e| e.id != id);
        self.ask = None;
        self.again(None);
        Go::Clip(Ask::Keep(vec![id], false))
    }

    fn clear(&mut self, pinned: bool) -> Go {
        let gone = self.all.iter().filter(|e| pinned || !e.pinned).map(|e| e.id).collect();
        self.all.retain(|e| !pinned && e.pinned);
        self.ask = None;
        self.again(None);
        Go::Clip(Ask::Keep(gone, self.all.is_empty()))
    }

    // ---- drawing ----

    /// The question in red at the top. Returns its height.
    fn question(&mut self, u: &mut Ui, x: f32, y: f32, w: f32) -> f32 {
        let Some(ask) = self.ask else { return 0.0 };
        let (some, others) = (self.all.iter().any(|e| e.pinned), self.all.iter().any(|e| !e.pinned));
        let (title, why, sure) = match ask {
            Sure::Clear => (
                "Clear clipboard history?",
                match (some, others) {
                    (false, _) => "This removes every entry from clipboard history.",
                    (_, false) => "Every entry is pinned. Use Clear everything to remove them all.",
                    _ => "Choose whether pinned items should be kept.",
                },
                "Clear everything",
            ),
            Sure::Delete(_) => ("Delete clipboard item?", "This removes the selected item from clipboard history.", "Delete item"),
        };
        let b = r(x, y, w, u.s(97.0));
        let under = blend(u.p.surface, u.p.error, 0.3);
        let ink = readable(u.p.error, under);
        u.c.fill(b, u.rad(RADIUS_SM), under, 1.0);
        u.c.border(b, u.rad(RADIUS_SM), u.s(BORDER).max(1.0), u.p.error, 1.0);
        let pad = u.s(SM);
        u.label(Face::Bold, BODY, title, x + pad, y + u.s(19.0), w - 2.0 * pad, ink, 1.0);
        u.label(Face::Regular, CAPTION, why, x + pad, y + u.s(43.0), w - 2.0 * pad, ink, 1.0);
        let mut right = b.right() - pad;
        let mut answer = |u: &mut Ui, id: u16, look: Look, icon: Option<char>, text: &str| {
            let lead = if icon.is_some() { u.s(CAPTION) + u.s(XS) } else { 0.0 };
            let wide = ceil(u.wide(Face::Regular, CAPTION, text)) + lead + 2.0 * pad;
            let q = r(right - wide, b.bottom() - pad - u.s(CONTROL_SM), wide, u.s(CONTROL_SM));
            let s = u.skin(look, Id(id, 0), false, true);
            u.wear(q, u.rad(RADIUS_SM), &s, 1.0);
            if let Some(i) = icon {
                u.icon(i, CAPTION, q.x + pad + u.s(CAPTION) / 2.0, q.cy(), s.ink, 1.0);
            }
            u.label(Face::Regular, CAPTION, text, q.x + pad + lead, q.cy(), wide, s.ink, 1.0);
            u.hit(q, Id(id, 0));
            right = q.x - pad;
        };
        answer(u, SURE, Look::Danger, Some(icons::TRASH), sure);
        if ask == Sure::Clear && some && others {
            answer(u, KEEP, Look::Default, None, "Keep pinned");
        }
        answer(u, CANCEL, Look::Ghost, None, "Cancel");
        b.h + u.s(SM)
    }

    fn list(&mut self, u: &mut Ui, v: R, pics: &mut dyn Pictures) {
        if self.seen.is_empty() {
            let t = if self.all.is_empty() { "Clipboard history is empty" } else { "No matching entries" };
            u.label(Face::Regular, CAPTION, t, v.x, v.y + u.s(10.0), v.w, u.p.on_surface_variant, 1.0);
            return;
        }
        let (each, gap) = (self.each(), self.gap());
        let all = self.seen.len() as f32 * each - gap;
        let (down, more) = self.roll.at(v, all, u.now);
        u.busy |= more;
        let old = u.c.clip;
        u.c.clip = old.both(&v);
        let w = v.w - if all > v.h + 0.5 { u.s(SM) + u.s(3.0) } else { 0.0 };
        let first = (down / each) as usize;
        for n in first..self.seen.len() {
            let b = r(v.x, v.y + n as f32 * each - down, w, each - gap);
            if b.y >= v.bottom() {
                break;
            }
            self.row(u, n, b, pics);
        }
        u.c.clip = old;
        u.scrollbar(v, Id(SCROLL, 0), all, down);
    }

    fn row(&mut self, u: &mut Ui, n: usize, b: R, pics: &mut dyn Pictures) {
        let e = &self.all[self.seen[n]];
        let (id, p) = (Id(ROWS, n as u32), *u.p);
        let ink = if n == self.selected {
            u.c.fill(b, u.rad(RADIUS_MD), p.secondary_container, 1.0);
            u.c.border(b, u.rad(RADIUS_MD), u.s(RING), p.secondary, 1.0);
            Some(p.on_secondary_container)
        } else if u.hot == Some(id) {
            u.c.fill(b, u.rad(RADIUS_MD), p.hover, 1.0);
            Some(p.on_hover)
        } else {
            if prefs::on(S::ListFill) {
                u.c.fill(b, u.rad(RADIUS_MD), p.surface_container, 1.0);
            }
            None
        };
        u.hit(b, id);
        let lead = r(b.x + u.s(SM), b.y + u.s(XS), u.s(LEAD), u.s(LEAD));
        let size = lead.w as i32;
        let picture = match e.kind {
            Kind::Image => {
                let i = pics.get(Pic::Clip(e.id), size);
                if i.is_none() {
                    self.wanted.push((Pic::Clip(e.id), size, size));
                }
                i
            }
            _ => None,
        };
        let colour = if e.kind == Kind::Text { css(&e.title) } else { None };
        if let Some(i) = picture {
            u.c.picture(i, lead, u.rad(RADIUS_SM), 1.0);
        } else if let Some((c, a)) = colour {
            let w = round(LEAD * 0.82 * u.k);
            u.c.fill(r(floor(lead.cx() - w / 2.0), floor(lead.cy() - w / 2.0), w, w), u.rad(RADIUS_SM), c, a);
        } else {
            let (i, c) = if e.kind == Kind::Image { (icons::PHOTO, p.tertiary) } else { (icons::FILE_TEXT, p.primary) };
            u.icon(i, 24.0, lead.cx(), lead.cy(), ink.unwrap_or(c), 1.0);
        }
        let x = lead.right() + u.s(MD);
        let mut end = b.right() - u.s(SM);
        if e.pinned {
            u.icon(icons::PIN, 16.0, end - u.s(16.0) / 2.0, b.y + u.s(24.0), ink.unwrap_or(p.primary), 1.0);
            end -= u.s(16.0) + u.s(MD);
        }
        u.label(Face::Bold, BODY, &e.title, x, b.y + u.s(14.5), end - x, ink.unwrap_or(p.on_surface), 1.0);
        let meta = format!("{}  •  {}", ago(self.time, e.when, self.shift), bytes(e.size));
        u.label(Face::Regular, CAPTION, &meta, x, b.y + u.s(35.0), end - x, ink.unwrap_or(p.on_surface_variant), if ink.is_some() { 0.7 } else { 1.0 });
    }

    fn preview(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures) {
        let Some(e) = self.chosen().cloned() else {
            let v = r(b.x, b.y + u.s(48.0), b.w, b.h - u.s(48.0));
            u.card(v);
            let t = if self.all.is_empty() { "No entries in the clipboard history." } else { "No entries match the current filter." };
            u.label(Face::Regular, BODY, t, v.x + u.s(PADDING + 1.0), v.y + u.s(25.0), v.w - 2.0 * u.s(PADDING), u.p.on_surface, 1.0);
            return;
        };
        let mut meta = format!("{}  •  {}", ago(self.time, e.when, self.shift), bytes(e.size));
        if e.kind == Kind::Image {
            meta.push_str(&format!("  •  PNG  •  {}x{}", e.shape.0, e.shape.1));
        }
        u.label(Face::Regular, CAPTION, &meta, b.x, b.y + u.s(50.0), b.w, u.p.on_surface_variant, 1.0);
        let v = r(b.x, b.y + u.s(68.0), b.w, b.h - u.s(68.0));
        u.card(v);
        let pad = u.s(PADDING + 1.0);
        let v = R { w: v.w - 2.0 * pad - round(u.k * 0.5), ..v.inset(pad) };
        let old = u.c.clip;
        if e.kind == Kind::Image {
            let h = (v.h - u.s(MD)).clamp(u.s(180.0), u.s(280.0));
            let k = (v.w / e.shape.0.max(1) as f32).min(h / e.shape.1.max(1) as f32);
            let (iw, ih) = (round(e.shape.0 as f32 * k).max(1.0), round(e.shape.1 as f32 * k).max(1.0));
            let q = r(floor(v.x + (v.w - iw) / 2.0), floor(v.y + (h - ih) / 2.0), iw, ih);
            match pics.get(Pic::Clipped(e.id), iw as i32) {
                Some(i) => u.c.picture(i, q, 0.0, 1.0),
                None => {
                    self.wanted.push((Pic::Clipped(e.id), iw as i32, ih as i32));
                    u.icon(icons::PHOTO, 64.0, v.cx(), v.y + h / 2.0, u.p.on_surface_variant, 1.0);
                }
            }
            return;
        }
        let Some((_, text, cut)) = self.body.as_ref().filter(|b| b.0 == e.id) else { return };
        if (self.lines.0, self.lines.1) != (e.id, v.w) {
            let t = if text.trim().is_empty() { "(empty text payload)" } else { text.as_str() };
            self.lines = (e.id, v.w, u.f.wrap(Face::Regular, t, crate::style::text(BODY) * u.k, v.w, LETTERS));
        }
        let colour = if e.kind == Kind::Text { css(&e.title) } else { None };
        let (line, box_h) = (u.s(LINE), if colour.is_some() { u.s(80.0) + u.s(SM + 1.0) } else { 0.0 });
        let all = box_h + self.lines.2.len() as f32 * line + if *cut { u.s(SM) + u.s(18.0) } else { 0.0 };
        // The bar is in the card's margin.
        let (down, more) = self.page.at(v, all, u.now);
        u.busy |= more;
        u.c.clip = old.both(&r(v.x - 1.0, v.y, v.w + 2.0, v.h));
        let top = v.y - down;
        if let Some((c, a)) = colour {
            u.c.fill(r(v.x, top, v.w, u.s(80.0)), u.rad(RADIUS_MD), c, a);
        }
        let first = ((down - box_h) / line).max(0.0) as usize;
        for (n, t) in self.lines.2.iter().enumerate().skip(first) {
            let y = top + box_h + n as f32 * line;
            if y >= v.bottom() {
                break;
            }
            u.label(Face::Regular, BODY, t, v.x, y + line / 2.0, v.w + 2.0, u.p.on_surface, 1.0);
        }
        if *cut {
            u.label(Face::Regular, CAPTION, "… truncated", v.x, top + all - u.s(9.0), v.w, u.p.on_surface_variant, 1.0);
        }
        u.c.clip = old;
        u.scrollbar(r(v.x, v.y, v.w + pad - u.s(XS), v.h), Id(PAGE, 0), all, down);
    }
}

impl Panel for Clip {
    fn size(&self) -> (f32, f32) {
        (WIDE, TALL)
    }

    fn hangs(&self) -> bool {
        prefs::pick(S::ClipAt) == 0
    }

    fn open(&mut self, _: &str, now: f32) {
        self.field.set("");
        (self.selected, self.focus, self.blink, self.ask, self.body) = (0, true, now, None, None);
        (self.roll, self.page, self.lines) = Default::default();
        self.again(None);
    }

    fn draw(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures) {
        u.body(b, self.hangs());
        u.c.alpha = u.inside;
        self.k = u.k;
        self.wanted.clear();
        let (pad, sm) = (u.s(PADDING), u.s(SM));
        let room = b.inset(pad);
        let taken = self.question(u, room.x, room.y, room.w);
        // The list takes two parts out of five.
        let side = round((room.w - sm) * 0.4);
        let l = r(room.x + sm, room.y + taken + sm, side - 2.0 * sm, room.h - taken - 2.0 * sm);
        let right = r(room.x + side + 2.0 * sm, l.y, room.w - side - 3.0 * sm + round(u.k * 0.5), l.h);
        let (h, small) = (u.s(CONTROL_SM), 14.0);
        let sq = |right: f32| r(right - h, l.y, h, h);
        u.label(Face::Bold, TITLE, "Clipboard", l.x, l.y + h / 2.0, l.w, u.p.primary, 1.0);
        let mark = |on: bool| Some(if on { icons::TOAST_WARNING } else { icons::TRASH });
        if !self.all.is_empty() {
            u.button(sq(l.right()), Id(CLEAR, 0), Look::Danger, mark(self.ask == Some(Sure::Clear)), small, "", false, true);
        }
        self.at = r(l.x, l.y + h + sm, l.w, u.s(CONTROL));
        // On for half a second, off for as long.
        let lit = ((u.now - self.blink) / 530.0) as i32 & 1 == 0;
        u.field(self.at, Id(FIELD, 0), &self.field, self.focus, lit, "Filter clipboard…", Id(CROSS, 0));
        let top = self.at.bottom() + sm;
        self.list(u, r(l.x, top, l.w, l.bottom() - top), pics);

        let e = self.chosen().map(|e| (e.id, e.kind, e.pinned));
        let title = match e {
            Some((_, Kind::Image, _)) => "Image Clipboard Entry",
            Some(_) => "Text Clipboard Entry",
            None => "Clipboard Entry",
        };
        let mut x = right.right();
        if prefs::on(S::Crosses) {
            u.button(sq(x), Id(CLOSE, 0), Look::Default, Some(icons::CLOSE), small, "", false, true);
        } else {
            x += h + sm;
        }
        if let Some((id, _, pinned)) = e {
            let look = if pinned { Look::Primary } else { Look::Default };
            for (k, look, i) in [
                (DELETE, Look::Danger, mark(self.ask == Some(Sure::Delete(id)))),
                (PIN, look, Some(if pinned { icons::UNPIN } else { icons::PIN })),
                (COPY, Look::Default, Some(icons::COPY)),
            ] {
                x -= h + sm;
                u.button(sq(x), Id(k, 0), look, i, small, "", false, true);
            }
        }
        u.label(Face::Bold, TITLE, title, right.x, l.y + h / 2.0, x - h - sm - right.x, u.p.primary, 1.0);
        self.preview(u, right, pics);
    }

    fn key(&mut self, k: Key, m: Mods, now: f32) -> Go {
        let last = self.seen.len().saturating_sub(1);
        let page = ((self.roll.room.h / self.each().max(1.0)) as usize).max(1);
        let to = match k {
            Key::Escape => return Go::Close,
            Key::Enter => return self.put(true),
            Key::Up => self.selected.saturating_sub(1),
            Key::Down => (self.selected + 1).min(last),
            Key::PageUp => self.selected.saturating_sub(page),
            Key::PageDown => (self.selected + page).min(last),
            // While one types it is for the text, as long as there is something after the caret.
            Key::Delete if self.field.caret == self.field.text.len() && self.field.selected().is_empty() => {
                let Some(id) = self.chosen().map(|e| e.id) else { return Go::Stay };
                let pinned = self.chosen().is_some_and(|e| e.pinned);
                if self.ask == Some(Sure::Delete(id)) || !pinned && !prefs::on(S::ClipAsk) {
                    return self.delete(id);
                }
                self.ask = Some(Sure::Delete(id));
                return Go::Draw;
            }
            Key::Char(c @ ('c' | 'x')) if m.ctrl && !m.alt => {
                let s: String = self.field.selected().into();
                if s.is_empty() {
                    return Go::Stay;
                }
                if c == 'x' {
                    self.field.insert("");
                    self.typed(now);
                }
                return Go::Copy(s);
            }
            Key::Char('v') if m.ctrl && !m.alt => return Go::Paste,
            _ => {
                match self.field.key(k, m) {
                    Some(true) => self.typed(now),
                    Some(false) => (self.focus, self.blink) = (true, now),
                    None => return Go::Stay,
                }
                return Go::Draw;
            }
        };
        self.select(to, now);
        Go::Draw
    }

    fn paste(&mut self, s: &str, now: f32) {
        self.field.insert(s);
        self.typed(now);
    }

    fn press(&mut self, a: &At) -> Go {
        match a.id {
            Some(Id(FIELD, _)) => {
                self.field.caret = caret_at(a.f, self.k, &self.at, &self.field, a.x);
                (self.field.anchor, self.focus, self.blink) = (self.field.caret, true, a.now);
            }
            Some(Id(SCROLL, _)) => self.roll.drag(a.y),
            Some(Id(PAGE, _)) => self.page.drag(a.y),
            Some(_) => self.focus = false,
            None => return Go::Stay,
        }
        Go::Draw
    }

    fn moved(&mut self, a: &At) -> Go {
        match a.held {
            Some(Id(FIELD, _)) => self.field.caret = caret_at(a.f, self.k, &self.at, &self.field, a.x),
            Some(Id(SCROLL, _)) => self.roll.drag(a.y),
            Some(Id(PAGE, _)) => self.page.drag(a.y),
            _ => return Go::Stay,
        }
        Go::Draw
    }

    fn click(&mut self, a: &At, right: bool) -> Go {
        let (Some(id), false) = (a.id, right) else { return Go::Stay };
        match id {
            Id(ROWS, n) if n as usize == self.selected => return self.put(true),
            Id(ROWS, n) => self.select(n as usize, a.now),
            Id(CROSS, _) => {
                self.field.set("");
                self.typed(a.now);
            }
            Id(CLEAR, _) if !prefs::on(S::ClipAsk) && self.all.iter().any(|e| !e.pinned) => return self.clear(false),
            Id(CLEAR, _) => self.ask = if self.ask == Some(Sure::Clear) { None } else { Some(Sure::Clear) },
            Id(CANCEL, _) => self.ask = None,
            Id(KEEP, _) => return self.clear(false),
            Id(SURE, _) => {
                return match self.ask {
                    Some(Sure::Delete(id)) => self.delete(id),
                    Some(Sure::Clear) => self.clear(true),
                    None => Go::Stay,
                };
            }
            Id(COPY, _) => return self.put(false),
            Id(PIN, _) => {
                if let Some(id) = self.chosen().map(|e| e.id) {
                    self.pin(id);
                    self.ask = None;
                    self.select(self.selected, a.now);
                    return Go::Clip(Ask::Keep(Vec::new(), false));
                }
            }
            Id(DELETE, _) => {
                if let Some(id) = self.chosen().filter(|e| !e.pinned && !prefs::on(S::ClipAsk)).map(|e| e.id) {
                    return self.delete(id);
                }
                let e = self.chosen().map(|e| Sure::Delete(e.id));
                self.ask = if self.ask == e { None } else { e };
            }
            Id(CLOSE, _) => return Go::Close,
            _ => return Go::Stay,
        }
        Go::Draw
    }

    fn wheel(&mut self, a: &At, up: f32) -> Go {
        for l in [&mut self.roll, &mut self.page] {
            if l.room.has(a.x, a.y) {
                return if l.wheel(up, a.now) { Go::Draw } else { Go::Stay };
            }
        }
        Go::Stay
    }

    fn blinks(&self) -> bool {
        self.focus
    }
}

impl Clip {
    /// The filter is another one.
    fn typed(&mut self, now: f32) {
        (self.focus, self.blink, self.ask, self.roll) = (true, now, None, Roll::default());
        self.selected = 0;
        self.again(None);
    }

    /// Nothing of it stays in memory while it is closed.
    pub fn closed(&mut self) {
        (self.body, self.lines, self.seen, self.wanted) = Default::default();
        self.ask = None;
    }
}

#[cfg(test)]
mod tests;
