//! Windows moved with the mouse: carried to another place, or pulled by an edge or a corner. Umbriel's rules.
use super::*;

/// How wide the place shown for a new column is, and how high the one for a new row: at either end, between two.
const HINT: i32 = 300;
const ROW_HINT: (i32, i32) = (150, 300);
/// Along the sides of the monitor, where a window goes to that end of the strip whatever is shown there.
const BAND: i32 = 32;

pub const LEFT: u8 = 1;
pub const RIGHT: u8 = 2;
pub const TOP: u8 = 4;
pub const BOTTOM: u8 = 8;

/// A window taken out of its place, until it is dropped somewhere.
#[derive(Clone, Debug)]
pub(super) struct Air {
    pub(super) win: Win,
    float: bool,
    /// The other tabs of its column come along.
    pub(super) tabs: Vec<Win>,
    /// Carried over the desk itself, not in the overview. It keeps the keyboard.
    pub(super) open: bool,
    /// Where it was: monitor, workspace, then column, row and what that column was like.
    out: usize,
    key: u32,
    from: Option<(usize, usize, Column)>,
}

/// An edge or a corner held with the mouse, and how things were when it was taken.
#[derive(Clone, Debug, PartialEq)]
pub struct Grip {
    pub id: Id,
    /// `LEFT`, `RIGHT`, `TOP`, `BOTTOM`.
    pub edges: u8,
    was: Was,
}

#[derive(Clone, Debug, PartialEq)]
enum Was {
    /// Its place in the usable area.
    Float(Rect),
    Tile {
        at: (usize, usize, usize, usize),
        /// The column's left edge and width, the width of the one before if the edge between them is held.
        left: i32,
        wide: i32,
        prev: Option<i32>,
        total: i32,
        scroll: i32,
        /// Rows on both sides of the edge held, None for the free space there, and their weights.
        upper: Option<usize>,
        lower: Option<usize>,
        weights: (f64, f64),
    },
}

/// The edge or corner a point belongs to: each takes a third of the window. 0 in the middle.
fn edges(r: Rect, x: i32, y: i32) -> u8 {
    let side = |v: i32, len: i32, a: u8, b: u8| if v * 3 < len { a } else if v * 3 > len * 2 { b } else { 0 };
    side(x - r.l, r.w(), LEFT, RIGHT) | side(y - r.t, r.h(), TOP, BOTTOM)
}

fn cut(r: Rect, by: Rect) -> Rect {
    Rect::new(r.l.max(by.l), r.t.max(by.t), r.r.min(by.r), r.b.min(by.b))
}

impl World {
    /// The window being carried, 0 for none.
    pub fn lifted(&self) -> Id {
        self.lifted.as_ref().map_or(0, |a| a.win.id)
    }

    /// Carries a window away from its place: the others close the gap. `open`: on the desk itself, not in the overview.
    pub fn lift(&mut self, id: Id, open: bool) -> bool {
        self.drop_back();
        let Some(l @ (Loc::Tile { o, s, .. } | Loc::Float { o, s, .. })) = self.locate(id) else { return false };
        let sp = &self.outs[o].spaces[s];
        let key = sp.key;
        let from = if let Loc::Tile { c, r, .. } = l { Some((c, r, sp.cols[c].clone())) } else { None };
        let Some((win, float)) = self.detach(id) else { return false };
        let mut tabs = Vec::new();
        if let Some((.., col)) = from.as_ref().filter(|f| open && f.2.tabbed) {
            for w in col.rows.iter().filter(|w| w.id != id) {
                tabs.extend(self.detach(w.id).map(|d| d.0));
            }
        }
        self.lifted = Some(Air { win, float, tabs, open, out: o, key, from });
        self.rest(o);
        true
    }

    /// Never scrolled past either end.
    fn rest(&mut self, o: usize) {
        let m = self.outs[o].metrics(&self.rules);
        let a = self.outs[o].active;
        let sp = &mut self.outs[o].spaces[a];
        sp.scroll = sp.scroll.clamp(0, (sp.lanes(m).1 - m.view).max(0));
    }

    /// Where in the strip of workspace `s` a point falls: a column and None for a new one before it, or a row of it.
    fn slot(&self, o: usize, s: usize, x: i32, y: i32) -> (usize, Option<usize>) {
        let out = &self.outs[o];
        let (m, inner) = (out.metrics(&self.rules), out.inner(&self.rules));
        let sp = &out.spaces[s];
        let (lanes, total) = sp.lanes(m);
        let n = lanes.len();
        let (open, group) = self.lifted.as_ref().map_or((false, false), |a| (a.open, !a.tabs.is_empty()));
        if open && total > m.view {
            let band = px(BAND, out.scale);
            if (x - out.work.l).abs() <= band {
                return (0, None);
            }
            if (x - out.work.r).abs() <= band {
                return (n, None);
            }
        }
        let x = x - inner.l + sp.scroll;
        let nearest = |v: i32, of: &mut dyn Iterator<Item = i32>| of.enumerate().min_by_key(|(_, b)| (v - b).abs()).map_or(0, |b| b.0);
        for (c, &(l, w)) in lanes.iter().enumerate().filter(|_| !group) {
            // The sides of a column are for new ones, its middle for joining it. In the overview there is room beside
            // the first and the last.
            let from = if !open && c == 0 { l } else { l + w / 5 };
            let to = if !open && c + 1 == n { l + w } else { l + w - w / 5 };
            if x < from || x > to {
                continue;
            }
            let col = &sp.cols[c];
            if col.tabbed {
                return (c, Some(col.rows.len()));
            }
            let tops = tops(col, inner, m.gap);
            return (c, Some(nearest(y, &mut tops.into_iter())));
        }
        let gap = |g: usize| match g {
            0 => 0,
            g if g == n => lanes[n - 1].0 + lanes[n - 1].1,
            g => lanes[g].0 - m.gap / 2,
        };
        (nearest(x, &mut (0..=n).map(gap)), None)
    }

    /// Where the carried window would go, to be shown while it is above workspace `s`. In Windows' map.
    pub fn hint(&self, o: usize, s: usize, x: i32, y: i32) -> Option<Rect> {
        let air = self.lifted.as_ref()?;
        let out = self.outs.get(o)?;
        let sp = out.spaces.get(s)?;
        if air.float {
            return None;
        }
        let (m, inner) = (out.metrics(&self.rules), out.inner(&self.rules));
        let lanes = sp.lanes(m).0;
        let n = lanes.len();
        let left = inner.l - sp.scroll;
        let r = match self.slot(o, s, x, y) {
            (c, Some(_)) if sp.cols[c].tabbed => Rect::at(left + lanes[c].0, inner.t, lanes[c].1, inner.h()),
            (c, Some(r)) => {
                let (end, mid) = (px(ROW_HINT.0, out.scale), px(ROW_HINT.1, out.scale));
                let (top, high) = match r {
                    0 => (inner.t, end),
                    r if r == sp.cols[c].rows.len() => (inner.b - end, end),
                    r => (tops(&sp.cols[c], inner, m.gap)[r] - mid / 2, mid),
                };
                Rect::at(left + lanes[c].0, top, lanes[c].1, high)
            }
            (c, None) => {
                let (wide, band) = (px(HINT, out.scale), px(BAND, out.scale));
                let l = match c {
                    0 if air.open && n > 0 && (x - out.work.l).abs() <= band => out.work.l,
                    c if air.open && c == n && (x - out.work.r).abs() <= band => out.work.r - wide,
                    0 if n == 0 => inner.l,
                    0 => left + lanes[0].0 - m.gap - wide,
                    c if c == n => left + lanes[c - 1].0 + lanes[c - 1].1 + m.gap,
                    c => left + lanes[c].0 - m.gap / 2 - wide / 2,
                };
                Rect::at(l, inner.t, wide, inner.h())
            }
        };
        let r = if air.open { cut(r, out.work) } else { r };
        (r.w() > 0 && r.h() > 0).then_some(r)
    }

    /// Lets the carried window go above workspace `s`, at a point of Windows' map as if that workspace were shown.
    /// `corner`: where its top left corner is then.
    pub fn drop_on(&mut self, o: usize, s: usize, at: (i32, i32), corner: (i32, i32)) -> bool {
        if self.outs.get(o).is_none_or(|out| s >= out.spaces.len()) {
            return self.drop_back();
        }
        let (c, row) = self.slot(o, s, at.0, at.1);
        let Some(mut air) = self.lifted.take() else { return false };
        let id = air.win.id;
        if air.float {
            let work = self.outs[o].work;
            air.win.float = Rect::at(corner.0 - work.l, corner.1 - work.t, air.win.float.w(), air.win.float.h());
            self.outs[o].spaces[s].floats.push(air.win);
            self.fit_float(id);
        } else {
            let there = (air.out, air.key) == (o, self.outs[o].spaces[s].key);
            let cols = &mut self.outs[o].spaces[s].cols;
            match row {
                Some(r) => cols[c].insert(r, air.win),
                None => {
                    // A window that shared its column did not own that width.
                    let own = air.from.as_ref().filter(|f| f.2.rows.len() == air.tabs.len() + 1);
                    let (extent, saved) = own.map_or((self.rules.extent, 0.0), |f| (f.2.extent, f.2.saved));
                    let mut col = Column { extent, saved, ..Column::default() };
                    let at = air.from.as_ref().map_or(0, |f| f.1).min(air.tabs.len());
                    col.tabbed = !air.tabs.is_empty();
                    col.rows = air.tabs;
                    col.rows.insert(at, air.win);
                    col.rows.iter_mut().for_each(|w| w.weight = 1.0);
                    col.shown = at;
                    cols.insert(c, col);
                }
            }
            // Back where it was, everything there is as before.
            if let Some((was, _, old)) = air.from.filter(|_| there) && (old.rows.len() > 1 || was == c) {
                cols[c].heights_of(&old);
            }
        }
        self.focused(id);
        self.outs[air.out].tidy(&mut self.next_key);
        self.show_focus(air.out);
        true
    }

    /// Lets it go between two workspaces: a new one is made there, before workspace `s`.
    pub fn drop_between(&mut self, o: usize, s: usize) -> bool {
        if self.lifted.is_none() || o >= self.outs.len() {
            return false;
        }
        self.next_key += 1;
        let key = self.next_key;
        let out = &mut self.outs[o];
        let s = s.min(out.spaces.len());
        out.spaces.insert(s, Space { key, ..Space::default() });
        out.active += (out.active >= s) as usize;
        let work = out.work;
        let corner = self.lifted.as_ref().map_or((0, 0), |a| (a.win.float.l + work.l, a.win.float.t + work.t));
        self.drop_on(o, s, (work.l, work.t), corner)
    }

    /// Lets it go nowhere: it returns to where it was, or to the workspace shown if that one is gone.
    pub fn drop_back(&mut self) -> bool {
        let Some(air) = self.lifted.take() else { return false };
        let id = air.win.id;
        let o = air.out.min(self.outs.len() - 1);
        let home = self.outs[o].spaces.iter().position(|s| s.key == air.key);
        match (home, air.from) {
            (Some(s), Some((c, r, old))) => {
                let cols = &mut self.outs[o].spaces[s].cols;
                let with = cols.iter().position(|col| col.rows.iter().any(|w| old.rows.iter().any(|x| x.id == w.id)));
                if let Some(c) = with {
                    cols[c].insert(r, air.win);
                    cols[c].heights_of(&old);
                } else {
                    // Its tabs, as they are now: one may have been closed meanwhile.
                    let mut col = Column { rows: air.tabs, ..old };
                    let at = r.min(col.rows.len());
                    col.rows.insert(at, air.win);
                    col.shown = at;
                    let c = c.min(cols.len());
                    cols.insert(c, col);
                }
            }
            (s, _) => {
                let s = s.unwrap_or(self.outs[o].active);
                self.insert(air.win, o, s, air.float);
                air.tabs.into_iter().for_each(|w| self.insert(w, o, s, false));
            }
        }
        self.focused(id);
        true
    }

    /// Scrolls the workspace shown by `by`, not past its ends. False when nothing moved.
    pub fn slide(&mut self, o: usize, by: i32) -> bool {
        let sp = &self.outs[o].spaces[self.outs[o].active];
        let was = sp.scroll;
        let a = self.outs[o].active;
        self.outs[o].spaces[a].scroll += by;
        self.rest(o);
        self.outs[o].spaces[a].scroll != was
    }

    // ---- edges ----

    /// Takes a window by the edge or corner nearest to a point. None where there is none: its middle, another tab.
    pub fn grip(&mut self, id: Id, x: i32, y: i32) -> Option<Grip> {
        let l = self.locate(id)?;
        let o = match l {
            Loc::Tile { o, .. } | Loc::Float { o, .. } => o,
            Loc::Scratch(_) => self.scratch_on?,
        };
        let work = self.outs[o].work;
        if self.at(l).mode == Mode::Full {
            return None;
        }
        let Loc::Tile { s, c, r, .. } = l else {
            let win = self.at(l).clone();
            let seen = self.float_rect(&win, &self.outs[o]);
            let edges = edges(seen, x, y);
            if edges == 0 {
                return None;
            }
            // One that filled the screen keeps that size to begin with, and is an ordinary one from now on.
            let was = seen.shift(-work.l, -work.t);
            let w = self.at(l);
            (w.float, w.mode) = (was, Mode::Normal);
            return Some(Grip { id, edges, was: Was::Float(was) });
        };
        let m = self.outs[o].metrics(&self.rules);
        let seen = cut(self.placed(o, s).into_iter().find(|t| t.id == id)?.rect, work);
        if seen.w() <= 0 || seen.h() <= 0 {
            return None;
        }
        let edges = edges(seen, x, y);
        if edges == 0 {
            return None;
        }
        let sp = &mut self.outs[o].spaces[s];
        sp.cols[c].rows[r].mode = Mode::Normal;
        let filled = core::mem::take(&mut sp.cols[c].saved) > 0.0;
        let (lanes, total) = sp.lanes(m);
        let (left, wide) = lanes[c];
        let solo = filled || c == 0 || wide >= m.view || sp.cols[c - 1].saved > 0.0;
        let col = &sp.cols[c];
        let row = |r: Option<usize>, free: f64| r.map_or(free, |r| col.rows[r].weight.max(MIN_WEIGHT));
        let (upper, lower) = if edges & TOP != 0 { (r.checked_sub(1), Some(r)) } else { (Some(r), Some(r + 1).filter(|&r| r < col.rows.len())) };
        Some(Grip {
            id,
            edges: if col.tabbed { edges & (LEFT | RIGHT) } else { edges },
            was: Was::Tile {
                at: (o, s, c, r),
                left,
                wide,
                prev: (!solo).then(|| lanes[c - 1].1),
                total,
                scroll: sp.scroll,
                upper,
                lower,
                weights: (row(upper, col.lead), row(lower, col.free)),
            },
        })
    }

    /// The mouse is `dx`, `dy` away from where it took that edge. False once the window is no longer there.
    pub fn pull(&mut self, g: &Grip, dx: i32, dy: i32) -> bool {
        let has = |e: u8| g.edges & e != 0;
        match (&g.was, self.locate(g.id)) {
            (Was::Float(was), Some(l @ (Loc::Float { .. } | Loc::Scratch(_)))) => {
                let w = self.at(l);
                let (mw, mh) = (w.min.0.max(100), w.min.1.max(60));
                let mut r = *was;
                if has(LEFT) {
                    r.l = (r.l + dx).min(r.r - mw);
                } else if has(RIGHT) {
                    r.r = (r.r + dx).max(r.l + mw);
                }
                if has(TOP) {
                    r.t = (r.t + dy).min(r.b - mh);
                } else if has(BOTTOM) {
                    r.b = (r.b + dy).max(r.t + mh);
                }
                w.float = r;
                true
            }
            (&Was::Tile { at, left, wide, prev, total, scroll, upper, lower, weights }, Some(Loc::Tile { o, s, c, r })) if at == (o, s, c, r) => {
                let m = self.outs[o].metrics(&self.rules);
                let high = self.outs[o].inner(&self.rules).h();
                let sp = &mut self.outs[o].spaces[s];
                if has(LEFT | RIGHT) {
                    // While the strip is shorter than the screen its middle stays put: it grows on both sides.
                    let short = total < m.view;
                    let room = ((m.view - total).max(0)) as f64 / 2.0;
                    let grow = |d: i32| match d as f64 {
                        d if !short => round(d),
                        d if d <= room => round(2.0 * d),
                        d => round(d + room),
                    };
                    let ceil = round(WIDEST * (m.view + m.gap) as f64) - m.gap;
                    let least = |c: &Column| c.rows.iter().map(|w| w.min.0).fold(round(0.15 * m.view as f64), i32::max).min(m.view);
                    let set = |c: &mut Column, w: i32| c.extent = (w + m.gap) as f64 / (m.view + m.gap) as f64;
                    let own = least(&sp.cols[c]);
                    if let Some(prev) = prev.filter(|_| has(LEFT)) {
                        // The edge between two columns: what one gains the other loses.
                        let pair = prev + wide;
                        let other = least(&sp.cols[c - 1]);
                        let to = (prev + dx).clamp(other.min(prev), (pair - own).max(other.min(prev)));
                        // Past the smallest the other can be, this one goes on alone.
                        let me = if prev + dx < to && to <= other { (wide - dx).min(ceil.max(wide)) } else { pair - to };
                        set(&mut sp.cols[c - 1], to);
                        set(&mut sp.cols[c], me);
                    } else {
                        let d = if has(LEFT) { grow(-dx) } else { grow(dx) };
                        set(&mut sp.cols[c], (wide + d).clamp(own, ceil.max(wide)));
                    }
                    // The edge that is not held stays where it is.
                    let (lanes, now) = sp.lanes(m);
                    let kept = if has(LEFT) { lanes[c].0 + lanes[c].1 - left - wide } else { lanes[c].0 - left };
                    sp.scroll = if short { 0 } else { (scroll + kept).clamp(0, (now - m.view).max(0)) };
                }
                if has(TOP | BOTTOM) {
                    let col = &mut sp.cols[c];
                    let n = col.rows.len() as i32;
                    let stack = (high - (n - 1) * m.gap).max(n) as f64;
                    let all = col.weight().max(MIN_WEIGHT);
                    let least = |r: Option<usize>| r.map_or(0.0, |r| (col.rows[r].min.1 as f64 / stack * all).max(MIN_WEIGHT));
                    let pair = weights.0 + weights.1;
                    let (a, b) = (least(upper), least(lower));
                    // Rows first: when both cannot have their least, a row wins over free space.
                    let mut up = (weights.0 + dy as f64 / stack * all).max(a);
                    if pair - up < b {
                        up = (pair - b).max(if lower.is_some() { 0.0 } else { a });
                    }
                    let down = (pair - up).max(0.0);
                    match upper {
                        Some(r) => col.rows[r].weight = up.max(MIN_WEIGHT),
                        None => col.lead = up,
                    }
                    match lower {
                        Some(r) => col.rows[r].weight = down.max(MIN_WEIGHT),
                        None => col.free = down,
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// The edge was let go: the focused column comes back whole on the screen, a floating window enough to be caught again.
    pub fn settle(&mut self, id: Id) {
        self.reach(id);
        for o in 0..self.outs.len() {
            self.show_focus(o);
        }
    }

    /// Brings a floating window back if hardly anything of it is left on its monitor.
    pub(super) fn reach(&mut self, id: Id) {
        let Some(l @ (Loc::Float { .. } | Loc::Scratch(_))) = self.locate(id) else { return };
        let o = if let Loc::Float { o, .. } = l { o } else { self.scratch_on.unwrap_or(self.out) };
        let (work, k) = (self.outs[o].work, self.outs[o].scale);
        let f = self.at(l).float;
        let keep = |len: i32| (len / 4).clamp(px(10, k), px(75, k)).min(len);
        let (x, y) = (keep(f.w()), keep(f.h()));
        let to = (f.l.clamp(x - f.w(), (work.w() - x).max(x - f.w())), f.t.clamp(y - f.h(), (work.h() - y).max(y - f.h())));
        self.at(l).float = Rect::at(to.0, to.1, f.w(), f.h());
    }
}

/// Where rows of a column can go in: its top, the middle of each gap, its bottom.
fn tops(col: &Column, inner: Rect, gap: i32) -> Vec<i32> {
    let (lead, h) = heights(col, inner.h(), gap);
    let mut at = inner.t + lead;
    let mut out = alloc::vec![inner.t];
    for h in &h[..h.len() - 1] {
        at += h + gap;
        out.push(at - gap / 2);
    }
    out.push(inner.b);
    out
}
