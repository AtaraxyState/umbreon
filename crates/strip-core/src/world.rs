//! The whole desk as plain data: monitors, their workspaces, columns, floating windows and the scratchpad.
//!
//! Every key press ends up in `World::act`, and `World::targets` says where each window belongs. Nothing here talks to
//! Windows, so the behaviour is tested on Linux. The rules (widths, reveal, consume, successor after a close) follow
//! Umbriel's scrolling layout.
use crate::Rect;
use alloc::string::String;
use alloc::vec::Vec;

mod hand;
pub use hand::{BOTTOM, Grip, LEFT, RIGHT, TOP};

/// A window handle, as a number.
pub type Id = isize;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Normal,
    /// Fills the output inside the gaps. Floating windows only: a tiled one uses its column's full width.
    Max,
    /// Fills the usable area: no gaps.
    Edges,
    /// Fills the monitor, over the bar.
    Full,
}

/// One managed window. It moves between columns, floating lists and the scratchpad as a whole, so nothing is lost.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Win {
    pub id: Id,
    pub mode: Mode,
    /// Smallest size the app accepts, learned when it refuses a smaller one. 0 = unknown.
    pub min: (i32, i32),
    /// Share of the column's height, against the other rows.
    pub weight: f64,
    /// Width of the column it was taken from, 0 when unknown. Given back when it leaves a stack.
    pub extent: f64,
    /// Floating place, relative to the usable area. Empty until it floats for the first time.
    pub float: Rect,
    /// Shown on every workspace of its monitor.
    pub pinned: bool,
}

impl Win {
    pub fn new(id: Id) -> Win {
        Win { id, weight: 1.0, ..Win::default() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Column {
    /// Width as a fraction of the viewport.
    pub extent: f64,
    /// The width to come back to while the column is maximized, else 0.
    pub saved: f64,
    pub rows: Vec<Win>,
    /// Row focused last, and the one shown when tabbed.
    pub shown: usize,
    pub tabbed: bool,
    /// Free space under the rows and above them, as weights. Rows made shorter leave some.
    pub free: f64,
    pub lead: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Space {
    /// Never reused, so the scratchpad can remember where a window came from.
    pub key: u32,
    pub cols: Vec<Column>,
    pub floats: Vec<Win>,
    pub scroll: i32,
    pub focus: Id,
    /// The unplugged monitor it came from, and whether it was the one showing there. Empty when it is at home.
    pub home: String,
    front: bool,
}

impl Space {
    pub fn is_empty(&self) -> bool {
        self.cols.is_empty() && self.floats.iter().all(|w| w.pinned)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    /// Recognises the monitor when the list changes.
    pub name: String,
    /// Where it is in Windows' map, all of it and without the bars.
    pub rect: Rect,
    pub work: Rect,
    /// Where it stands on the desk, for left and right.
    pub desk: Rect,
    /// 1.0 = 96 dpi.
    pub scale: f64,
    pub spaces: Vec<Space>,
    pub active: usize,
}

/// Sizes in logical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub gap: i32,
    pub border: i32,
    pub presets: Vec<f64>,
    pub extent: f64,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { gap: 8, border: 2, presets: [1.0 / 3.0, 0.5, 2.0 / 3.0].to_vec(), extent: 0.5 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Focus(Dir),
    FocusNext(i32),
    FocusLast,
    FocusFirstColumn,
    FocusLastColumn,
    FocusOutput(Dir),
    FocusTab(i32),
    SwitchFloating,
    MoveColumn(Dir),
    MoveWindow(Dir),
    ToOutput(Dir),
    /// Counted from 1.
    Workspace(usize),
    WorkspaceStep(i32),
    ToWorkspace(usize),
    ToWorkspaceStep(i32),
    Consume(Dir),
    ConsumeFrom(Dir),
    /// Out of a shared column, or into the next one when alone.
    Expel(Dir),
    Cycle(i32),
    Width(f64),
    SetWidth(f64),
    Height(f64),
    ToggleTabbed,
    ToggleFloating,
    TogglePinned,
    ToggleMax,
    ToggleEdges,
    ToggleFull,
    Center,
    ToScratch,
    ToggleScratch,
    NextScratch,
    FromScratch,
}

/// A workspace in the overview: its windows, as if it were the one shown.
#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub key: u32,
    pub focus: Id,
    pub cards: Vec<Target>,
}

/// Where a window belongs. `rect` is its visible frame, without Windows' invisible borders.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Target {
    pub id: Id,
    pub rect: Rect,
    pub out: usize,
    /// Above ordinary windows.
    pub top: bool,
    /// Never on screen, whatever `rect` says: another tab, a closed scratchpad.
    pub hidden: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Loc {
    Tile { o: usize, s: usize, c: usize, r: usize },
    Float { o: usize, s: usize, i: usize },
    Scratch(usize),
}

/// A window in the scratchpad and where it goes back to.
#[derive(Clone, Debug, PartialEq)]
struct Stored {
    win: Win,
    space: u32,
    floating: bool,
}

#[derive(Clone, Debug, Default)]
pub struct World {
    pub outs: Vec<Output>,
    /// Focused monitor.
    pub out: usize,
    pub rules: Rules,
    scratch: Vec<Stored>,
    /// Carried with the mouse, until it is dropped somewhere.
    lifted: Option<hand::Air>,
    /// Monitor showing the scratchpad.
    scratch_on: Option<usize>,
    /// Most recently focused first.
    recent: Vec<Id>,
    next_key: u32,
}

const MIN_WEIGHT: f64 = 0.05;
const WIDEST: f64 = 4.0;
const EPS: f64 = 1e-3;

fn round(v: f64) -> i32 {
    (if v < 0.0 { v - 0.5 } else { v + 0.5 }) as i32
}

fn px(v: i32, scale: f64) -> i32 {
    round(v as f64 * scale)
}

/// Lengths of one monitor in real pixels.
#[derive(Clone, Copy)]
struct Metrics {
    /// Between two windows.
    gap: i32,
    /// Between a window and the edge of the usable area.
    pad: i32,
    border: i32,
    view: i32,
}

impl Column {
    fn filled(&self) -> Mode {
        // A hidden tab does not count.
        let seen = |(r, w): (usize, &Win)| if self.tabbed && r != self.shown { Mode::Normal } else { w.mode };
        let modes = self.rows.iter().enumerate().map(seen);
        modes.fold(Mode::Normal, |a, m| match (a, m) {
            (Mode::Full, _) | (_, Mode::Full) => Mode::Full,
            (Mode::Edges, _) | (_, Mode::Edges) => Mode::Edges,
            _ => Mode::Normal,
        })
    }

    fn weight(&self) -> f64 {
        self.free + self.lead + self.rows.iter().map(|w| w.weight.max(MIN_WEIGHT)).sum::<f64>()
    }

    fn insert(&mut self, at: usize, mut win: Win) {
        let at = at.min(self.rows.len());
        // Free space is where the next row belongs; it takes that space over.
        win.weight = if at == 0 && self.lead > 0.0 {
            core::mem::take(&mut self.lead).max(MIN_WEIGHT)
        } else if at == self.rows.len() && self.free > 0.0 {
            core::mem::take(&mut self.free).max(MIN_WEIGHT)
        } else {
            1.0
        };
        self.rows.insert(at, win);
        if at <= self.shown && self.rows.len() > 1 {
            self.shown += 1;
        }
    }

    fn take(&mut self, r: usize) -> Win {
        let w = self.rows.remove(r);
        if self.shown > r || self.shown >= self.rows.len() {
            self.shown = self.shown.saturating_sub(1);
        }
        if let [one] = &mut self.rows[..] {
            let k = one.weight.max(MIN_WEIGHT);
            (self.free, self.lead, one.weight) = (self.free / k, self.lead / k, 1.0);
        }
        w
    }

    /// The heights of `old`, if the same rows are there again.
    fn heights_of(&mut self, old: &Column) {
        if self.rows.iter().map(|w| w.id).eq(old.rows.iter().map(|w| w.id)) {
            self.rows.iter_mut().zip(&old.rows).for_each(|(w, o)| w.weight = o.weight);
            (self.free, self.lead) = (old.free, old.lead);
        }
    }

    /// The width to remember for a window that leaves.
    fn own_extent(&self) -> f64 {
        if self.saved > 0.0 { self.saved } else { self.extent }
    }
}

impl Space {
    /// Left edge and width of every column, before scrolling, and the strip's length.
    fn lanes(&self, m: Metrics) -> (Vec<(i32, i32)>, i32) {
        let mut out = Vec::with_capacity(self.cols.len());
        let (mut slot, mut x) = (0.0, 0);
        for c in &self.cols {
            let unit = (m.view + m.gap) as f64;
            // Edges are rounded, not widths, so that equal fractions always add up.
            let w = round(slot + c.extent * unit) - round(slot) - m.gap;
            slot += c.own_extent() * unit;
            let min = c.rows.iter().map(|w| w.min.0).max().unwrap_or(0);
            let mut w = w.max(min.min(w.max(m.view))).max(1);
            let mut bleed = 0;
            if c.filled() != Mode::Normal {
                w = m.view + 2 * m.pad;
                bleed = -m.border;
            }
            x += bleed;
            out.push((x, w));
            x += w + bleed + m.gap;
        }
        let total = (x - m.gap).max(0);
        if total < m.view {
            for l in &mut out {
                l.0 += (m.view - total) / 2;
            }
        }
        (out, total)
    }

    /// Scrolls the shortest distance that shows column `c` whole.
    fn reveal(&mut self, c: usize, m: Metrics) {
        let (lanes, total) = self.lanes(m);
        let Some(&(x, w)) = lanes.get(c) else { return };
        let max = (total - m.view).max(0);
        let to = if w >= m.view {
            if self.cols[c].filled() != Mode::Normal {
                x - (m.view - w) / 2
            } else if self.scroll < x {
                x
            } else {
                self.scroll.min(x + w - m.view)
            }
        } else {
            self.scroll.clamp(x + w - m.view, x)
        };
        self.scroll = to.clamp(0, max);
    }

    fn tile(&self, id: Id) -> Option<(usize, usize)> {
        self.cols.iter().enumerate().find_map(|(c, col)| Some((c, col.rows.iter().position(|w| w.id == id)?)))
    }
}

impl Output {
    fn metrics(&self, rules: &Rules) -> Metrics {
        let (gap, border) = (px(rules.gap, self.scale), px(rules.border, self.scale));
        Metrics { gap: gap + 2 * border, pad: gap + border, border, view: (self.work.w() - 2 * (gap + border)).max(1) }
    }

    /// Usable area less the outer gaps.
    fn inner(&self, rules: &Rules) -> Rect {
        self.work.inset(self.metrics(rules).pad)
    }

    /// Always ends with one empty workspace; other empty ones disappear once left. Pinned windows follow the eye.
    fn tidy(&mut self, next_key: &mut u32) {
        let mut pinned = Vec::new();
        for (i, s) in self.spaces.iter_mut().enumerate() {
            while i != self.active && let Some(k) = s.floats.iter().position(|w| w.pinned) {
                pinned.push(s.floats.remove(k));
                if s.focus == pinned[pinned.len() - 1].id {
                    s.focus = s.cols.first().map(|c| c.rows[c.shown].id).or(s.floats.first().map(|w| w.id)).unwrap_or(0);
                }
            }
        }
        let mut i = 0;
        while i < self.spaces.len() {
            // The empty one at the end stays as it is: made again, it would be another workspace to the bar.
            if i != self.active && self.spaces[i].is_empty() && i + 1 < self.spaces.len() {
                self.spaces.remove(i);
                self.active -= (i < self.active) as usize;
            } else {
                i += 1;
            }
        }
        // Two empty ones at the end, the one in use and the last: only one is kept.
        let n = self.spaces.len();
        if n >= 2 && self.active == n - 2 && self.spaces[n - 1].is_empty() && self.spaces[n - 2].is_empty() {
            self.spaces.pop();
        }
        if self.spaces.last().is_none_or(|s| !s.is_empty()) {
            *next_key += 1;
            self.spaces.push(Space { key: *next_key, ..Space::default() });
        }
        self.active = self.active.min(self.spaces.len() - 1);
        self.spaces[self.active].floats.append(&mut pinned);
    }
}

impl World {
    // ---- reading ----

    fn locate(&self, id: Id) -> Option<Loc> {
        for (o, out) in self.outs.iter().enumerate() {
            for (s, sp) in out.spaces.iter().enumerate() {
                if let Some((c, r)) = sp.tile(id) {
                    return Some(Loc::Tile { o, s, c, r });
                }
                if let Some(i) = sp.floats.iter().position(|w| w.id == id) {
                    return Some(Loc::Float { o, s, i });
                }
            }
        }
        self.scratch.iter().position(|s| s.win.id == id).map(Loc::Scratch)
    }

    fn at(&mut self, l: Loc) -> &mut Win {
        match l {
            Loc::Tile { o, s, c, r } => &mut self.outs[o].spaces[s].cols[c].rows[r],
            Loc::Float { o, s, i } => &mut self.outs[o].spaces[s].floats[i],
            Loc::Scratch(i) => &mut self.scratch[i].win,
        }
    }

    pub fn win(&mut self, id: Id) -> Option<&mut Win> {
        let l = self.locate(id)?;
        Some(self.at(l))
    }

    pub fn has(&self, id: Id) -> bool {
        self.locate(id).is_some() || self.lifted.as_ref().is_some_and(|a| a.win.id == id || a.tabs.iter().any(|w| w.id == id))
    }

    pub fn is_floating(&self, id: Id) -> bool {
        matches!(self.locate(id), Some(Loc::Float { .. } | Loc::Scratch(_)))
    }

    /// The window that has, or should get, the keyboard. 0 when the workspace is empty.
    pub fn focus(&self) -> Id {
        if let Some(a) = self.lifted.as_ref().filter(|a| a.open) {
            return a.win.id;
        }
        if self.scratch_on == Some(self.out) {
            if let Some(s) = self.scratch_recent() {
                return s;
            }
        }
        self.outs.get(self.out).map_or(0, |o| o.spaces[o.active].focus)
    }

    fn scratch_recent(&self) -> Option<Id> {
        let has = |id: &&Id| self.scratch.iter().any(|s| s.win.id == **id);
        self.recent.iter().find(has).copied().or(self.scratch.first().map(|s| s.win.id))
    }

    fn space(&mut self) -> &mut Space {
        let o = &mut self.outs[self.out];
        &mut o.spaces[o.active]
    }

    /// Monitor under a point of Windows' map.
    pub fn output_at(&self, x: i32, y: i32) -> Option<usize> {
        self.outs.iter().position(|o| o.rect.has(x, y))
    }

    // ---- monitors ----

    /// New list of monitors. Workspaces follow their monitor by name. Those of a missing one stay on the first until it is
    /// back: a monitor that goes to sleep looks unplugged.
    pub fn set_outputs(&mut self, new: Vec<Output>) {
        if new.is_empty() {
            return;
        }
        let focused = self.outs.get(self.out).map(|o| o.name.clone());
        let old = core::mem::replace(&mut self.outs, new);
        let mut lost = Vec::new();
        for o in old {
            match self.outs.iter_mut().find(|n| n.name == o.name && n.spaces.is_empty()) {
                Some(n) => (n.spaces, n.active) = (o.spaces, o.active),
                None => {
                    // `is_empty` does not count pinned windows, and they must not be lost.
                    for (i, mut s) in o.spaces.into_iter().enumerate().filter(|(_, s)| !s.cols.is_empty() || !s.floats.is_empty()) {
                        if s.home.is_empty() {
                            (s.home, s.front) = (o.name.clone(), i == o.active);
                        }
                        lost.push(s);
                    }
                }
            }
        }
        for o in 0..self.outs.len() {
            let mut i = 0;
            while i < self.outs[o].spaces.len() {
                let home = self.outs[o].spaces[i].home.clone();
                let Some(to) = self.outs.iter().position(|n| !home.is_empty() && n.name == home) else {
                    i += 1;
                    continue;
                };
                let mut s = self.outs[o].spaces.remove(i);
                self.outs[o].active -= (i < self.outs[o].active) as usize;
                s.home.clear();
                let n = &mut self.outs[to];
                // Before the empty one at the end.
                let at = n.spaces.iter().rposition(|s| !s.is_empty()).map_or(0, |i| i + 1);
                if core::mem::take(&mut s.front) {
                    n.active = at;
                }
                n.spaces.insert(at, s);
                i += (to == o) as usize;
            }
        }
        for s in lost {
            let first = &mut self.outs[0];
            let at = first.spaces.iter().rposition(|s| !s.is_empty()).map_or(0, |i| i + 1);
            first.spaces.insert(at, s);
            first.active += (at <= first.active && first.spaces.len() > 1) as usize;
        }
        self.scratch_on = None;
        self.out = focused.and_then(|n| self.outs.iter().position(|o| o.name == n)).unwrap_or(0);
        for i in 0..self.outs.len() {
            self.outs[i].tidy(&mut self.next_key);
            self.show_focus(i);
        }
        // They may now be on a smaller monitor.
        let floats: Vec<Id> = self.outs.iter().flat_map(|o| &o.spaces).flat_map(|s| &s.floats).map(|w| w.id).collect();
        for id in floats {
            self.fit_float(id);
        }
    }

    /// Name of the monitor a window belongs to, even while that one is unplugged.
    pub fn home_of(&self, id: Id) -> Option<&str> {
        let (o, s) = match self.locate(id)? {
            Loc::Tile { o, s, .. } | Loc::Float { o, s, .. } => (o, s),
            Loc::Scratch(_) => return None,
        };
        let home = &self.outs[o].spaces[s].home;
        Some(if home.is_empty() { &self.outs[o].name } else { home })
    }

    /// Keeps the focused column of the visible workspace on screen.
    fn show_focus(&mut self, o: usize) {
        let m = self.outs[o].metrics(&self.rules);
        let a = self.outs[o].active;
        let sp = &mut self.outs[o].spaces[a];
        match sp.tile(sp.focus) {
            Some((c, _)) => sp.reveal(c, m),
            None => {
                let max = (sp.lanes(m).1 - m.view).max(0);
                sp.scroll = sp.scroll.clamp(0, max);
            }
        }
    }

    // ---- windows coming and going ----

    /// Adds a window on monitor `o`, right of the focused column, or floating at `float`.
    pub fn open(&mut self, win: Win, o: usize, float: bool, focus: bool) {
        if self.outs.is_empty() || self.has(win.id) {
            return;
        }
        let (id, o) = (win.id, o.min(self.outs.len() - 1));
        self.recent.push(id);
        if self.scratch_on == Some(o) && focus {
            let a = self.outs[o].active;
            let space = self.outs[o].spaces[a].key;
            self.scratch.push(Stored { win, space, floating: float });
            self.center(id);
            self.focused(id);
            return;
        }
        let a = self.outs[o].active;
        self.insert(win, o, a, float);
        self.outs[o].tidy(&mut self.next_key);
        if focus || self.outs[o].spaces[self.outs[o].active].focus == 0 {
            let was = self.out;
            self.focused(id);
            if !focus {
                self.out = was;
            }
        }
        self.show_focus(o);
    }

    /// Sends a window that was just opened to workspace `n` (from 1) of its monitor, and shows that one if it has the focus.
    pub fn put(&mut self, id: Id, n: usize) {
        let loc = self.locate(id);
        if self.focus() == id {
            self.send(id, loc, n.max(1) - 1);
        } else if let Some(Loc::Tile { o, .. } | Loc::Float { o, .. }) = loc {
            if let Some((win, float)) = self.detach(id) {
                let s = (n.max(1) - 1).min(self.outs[o].spaces.len() - 1);
                self.insert(win, o, s, float);
                let sp = &mut self.outs[o].spaces[s];
                sp.focus = if sp.focus == 0 { id } else { sp.focus };
                self.outs[o].tidy(&mut self.next_key);
                self.show_focus(o);
            }
        }
    }

    /// The program went full screen by itself, or came back from it. False when nothing changes.
    pub fn set_full(&mut self, id: Id, on: bool) -> bool {
        let loc = self.locate(id);
        if self.win(id).is_none_or(|w| (w.mode == Mode::Full) == on) {
            return false;
        }
        self.toggle_mode(loc, Mode::Full);
        for o in 0..self.outs.len() {
            self.show_focus(o);
        }
        true
    }

    fn insert(&mut self, mut win: Win, o: usize, s: usize, float: bool) {
        let extent = if win.extent > 0.0 { win.extent } else { self.rules.extent };
        let id = win.id;
        if float {
            self.outs[o].spaces[s].floats.push(win);
            self.fit_float(id);
            return;
        }
        win.pinned = false;
        win.mode = if win.mode == Mode::Max { Mode::Normal } else { win.mode };
        let recent = &self.recent;
        let sp = &mut self.outs[o].spaces[s];
        let after = sp.tile(sp.focus).or_else(|| recent.iter().find_map(|&id| sp.tile(id))).map(|t| t.0 + 1);
        let mut col = Column { extent, ..Column::default() };
        col.insert(0, win);
        let at = after.unwrap_or(sp.cols.len());
        sp.cols.insert(at, col);
    }

    /// The window that gets the keyboard when `id` leaves workspace `s` of monitor `o`.
    fn successor(&self, id: Id, o: usize, s: usize) -> Id {
        let sp = &self.outs[o].spaces[s];
        let by_recent = |ids: &dyn Fn(Id) -> bool| self.recent.iter().copied().find(|&r| r != id && ids(r));
        let Some((c, r)) = sp.tile(id) else {
            return by_recent(&|x| sp.tile(x).is_some() || sp.floats.iter().any(|w| w.id == x)).unwrap_or(0);
        };
        let col = &sp.cols[c];
        if col.rows.len() > 1 {
            return col.rows[if r > 0 { r - 1 } else { 1 }].id;
        }
        let shown = |c: usize| sp.cols.get(c).map(|c| c.rows[c.shown.min(c.rows.len() - 1)].id);
        // The column on the left, else the one on the right, else a floating window.
        c.checked_sub(1).and_then(shown).or_else(|| shown(c + 1)).or_else(|| sp.floats.last().map(|w| w.id)).unwrap_or(0)
    }

    /// Takes a window out of wherever it is. Returns it, and whether it was floating.
    fn detach(&mut self, id: Id) -> Option<(Win, bool)> {
        match self.locate(id)? {
            Loc::Scratch(i) => {
                let s = self.scratch.remove(i);
                if self.scratch.is_empty() {
                    self.scratch_on = None;
                }
                Some((s.win, s.floating))
            }
            l @ (Loc::Tile { o, s, .. } | Loc::Float { o, s, .. }) => {
                let m = self.outs[o].metrics(&self.rules);
                if self.outs[o].spaces[s].focus == id {
                    self.outs[o].spaces[s].focus = self.successor(id, o, s);
                }
                let sp = &mut self.outs[o].spaces[s];
                let r = match l {
                    Loc::Tile { c, r, .. } => {
                        let (x, w) = sp.lanes(m).0[c];
                        let extent = sp.cols[c].own_extent();
                        let mut win = sp.cols[c].take(r);
                        win.extent = extent;
                        if sp.cols[c].rows.is_empty() {
                            sp.cols.remove(c);
                            // What was hidden on the left goes away with the column; the rest must not jump.
                            sp.scroll -= (sp.scroll - x).clamp(0, w + m.gap);
                        }
                        (win, false)
                    }
                    Loc::Float { i, .. } => (sp.floats.remove(i), true),
                    Loc::Scratch(_) => unreachable!(),
                };
                if let Some((c, r)) = sp.tile(sp.focus) {
                    sp.cols[c].shown = r;
                }
                Some(r)
            }
        }
    }

    /// The window is gone.
    pub fn close(&mut self, id: Id) {
        if self.lifted() == id {
            // The other tabs carried with it go back.
            if let Some((next, air)) = self.lifted.as_mut().filter(|a| !a.tabs.is_empty()).map(|a| (a.tabs.remove(0), a)) {
                air.win = next;
                self.drop_back();
            }
            self.lifted = None;
        } else if let Some(a) = &mut self.lifted {
            a.tabs.retain(|w| w.id != id);
        }
        self.detach(id);
        self.recent.retain(|&r| r != id);
        for o in 0..self.outs.len() {
            self.outs[o].tidy(&mut self.next_key);
            self.show_focus(o);
        }
    }

    /// The window has the keyboard, by a key, a click or its own doing. Shows its workspace and column.
    pub fn focused(&mut self, id: Id) {
        self.hold(id);
        if let Some(Loc::Tile { o, .. } | Loc::Float { o, .. }) = self.locate(id) {
            self.show_focus(o);
        }
    }

    /// The same, but the strip stays as it is: the mouse is about to move that window.
    pub fn hold(&mut self, id: Id) {
        let Some(l) = self.locate(id) else { return };
        self.recent.retain(|&r| r != id);
        self.recent.insert(0, id);
        match l {
            Loc::Scratch(_) => {
                match self.scratch_on {
                    Some(o) => self.out = o,
                    None => self.show_scratch(),
                }
            }
            Loc::Tile { o, s, .. } | Loc::Float { o, s, .. } => {
                if self.scratch_on == Some(o) {
                    self.scratch_on = None;
                }
                self.out = o;
                self.outs[o].spaces[s].focus = id;
                if let Loc::Tile { c, r, .. } = l {
                    self.outs[o].spaces[s].cols[c].shown = r;
                }
                self.outs[o].active = s;
                self.outs[o].tidy(&mut self.next_key);
            }
        }
    }

    /// Opens the scratchpad on the focused monitor, which may be smaller than the last one it was on.
    fn show_scratch(&mut self) {
        self.scratch_on = Some(self.out);
        for i in 0..self.scratch.len() {
            self.fit_float(self.scratch[i].win.id);
        }
    }

    // ---- floating ----

    /// Gives a floating window a place if it has none, and keeps it inside the usable area.
    fn fit_float(&mut self, id: Id) {
        let Some(l) = self.locate(id) else { return };
        let o = match l {
            Loc::Tile { .. } => return,
            Loc::Float { o, .. } => o,
            Loc::Scratch(_) => self.scratch_on.unwrap_or(self.out),
        };
        let area = Rect::at(0, 0, self.outs[o].work.w(), self.outs[o].work.h());
        let pad = self.outs[o].metrics(&self.rules).pad;
        let w = self.at(l);
        if w.float.w() <= 0 || w.float.h() <= 0 {
            let (fw, fh) = ((area.w() / 2).max(w.min.0), (area.h() * 3 / 5).max(w.min.1));
            w.float = Rect::at((area.w() - fw) / 2, (area.h() - fh) / 2, fw, fh);
        }
        let f = w.float;
        let (fw, fh) = (f.w().min(area.w() - 2 * pad).max(1), f.h().min(area.h() - 2 * pad).max(1));
        w.float = Rect::at(f.l.clamp(0, (area.w() - fw).max(0)), f.t.clamp(0, (area.h() - fh).max(0)), fw, fh);
    }

    fn center(&mut self, id: Id) {
        self.fit_float(id);
        let Some(l) = self.locate(id) else { return };
        let o = match l {
            Loc::Float { o, .. } => o,
            _ => self.scratch_on.unwrap_or(self.out),
        };
        let (aw, ah) = (self.outs[o].work.w(), self.outs[o].work.h());
        let w = self.at(l);
        let f = w.float;
        w.float = Rect::at((aw - f.w()) / 2, (ah - f.h()) / 2, f.w(), f.h());
    }

    /// The user dragged or resized a floating window: `r` is where it ended, in Windows' map.
    pub fn dragged_float(&mut self, id: Id, r: Rect, to: usize) {
        let Some(l) = self.locate(id) else { return };
        // The scratchpad stays on its monitor.
        let stored = matches!(l, Loc::Scratch(_));
        let to = if stored { self.scratch_on.unwrap_or(self.out) } else { to };
        if let Loc::Float { o, .. } = l {
            if o != to {
                if let Some((win, _)) = self.detach(id) {
                    let a = self.outs[to].active;
                    self.outs[to].spaces[a].floats.push(win);
                    self.outs[o].tidy(&mut self.next_key);
                    self.outs[to].tidy(&mut self.next_key);
                }
            }
        }
        let work = self.outs[to].work;
        if let Some(w) = self.win(id) {
            w.float = Rect::at(r.l - work.l, r.t - work.t, r.w(), r.h());
            w.mode = Mode::Normal;
        }
        self.focused(id);
        if stored {
            self.fit_float(id);
        }
        self.reach(id);
    }

    /// A floating window chose its own place or size, without the user. False when it is not free to.
    pub fn floated(&mut self, id: Id, r: Rect) -> bool {
        let o = match self.locate(id) {
            Some(Loc::Float { o, .. }) => o,
            Some(Loc::Scratch(_)) => self.scratch_on.unwrap_or(self.out),
            _ => return false,
        };
        let work = self.outs[o].work;
        let to = Rect::at(r.l - work.l, r.t - work.t, r.w(), r.h());
        self.win(id).filter(|w| w.mode == Mode::Normal && w.float != to).map(|w| w.float = to).is_some()
    }

    /// The user dragged the edge of a tiled window: its column takes that width.
    pub fn resized_tile(&mut self, id: Id, width: i32) {
        let Some(Loc::Tile { o, s, c, .. }) = self.locate(id) else { return };
        let m = self.outs[o].metrics(&self.rules);
        let col = &mut self.outs[o].spaces[s].cols[c];
        col.extent = ((width + m.gap) as f64 / (m.view + m.gap) as f64).clamp(0.1, WIDEST);
        col.saved = 0.0;
        self.show_focus(o);
    }

    // ---- the overview ----

    /// Everything on a monitor, workspace by workspace, each as if it were the one shown. Pinned windows are left out.
    pub fn rows(&self, o: usize) -> Vec<Row> {
        let Some(out) = self.outs.get(o) else { return Vec::new() };
        let pinned = |id: Id| out.spaces.iter().flat_map(|s| &s.floats).any(|w| w.pinned && w.id == id);
        let of = |s: usize| self.placed(o, s).into_iter().filter(|t| !pinned(t.id)).collect();
        out.spaces.iter().enumerate().map(|(s, sp)| Row { key: sp.key, focus: sp.focus, cards: of(s) }).collect()
    }

    // ---- actions ----

    /// Runs one action on the focused window. False when it changed nothing.
    /// True when a full-screen window covers this monitor, bar included.
    pub fn covered(&self, out: usize) -> bool {
        let sp = &self.outs[out].spaces[self.outs[out].active];
        sp.cols.iter().flat_map(|c| &c.rows).chain(&sp.floats).any(|w| w.mode == Mode::Full && w.id == sp.focus)
    }

    pub fn act(&mut self, a: Act) -> bool {
        if self.outs.is_empty() {
            return false;
        }
        let id = self.focus();
        let before = (self.out, self.focus());
        let changed = self.run(a, id);
        for o in 0..self.outs.len() {
            self.outs[o].tidy(&mut self.next_key);
            self.show_focus(o);
        }
        changed || before != (self.out, self.focus())
    }

    fn run(&mut self, a: Act, id: Id) -> bool {
        let loc = self.locate(id);
        let tile = match loc {
            Some(Loc::Tile { o, s, c, r }) => Some((o, s, c, r)),
            _ => None,
        };
        match a {
            Act::Focus(d) => self.step_focus(d, id, loc),
            Act::FocusNext(n) => {
                let sp = self.space();
                let mut all: Vec<Id> = sp.cols.iter().flat_map(|c| c.rows.iter().map(|w| w.id)).collect();
                all.extend(sp.floats.iter().map(|w| w.id));
                self.cycle_ids(&all, id, n)
            }
            Act::FocusLast => {
                let next = self.recent.iter().copied().find(|&r| r != id && !matches!(self.locate(r), Some(Loc::Scratch(_)) | None));
                next.map(|n| self.focused(n)).is_some()
            }
            Act::FocusFirstColumn => self.focus_column(0),
            Act::FocusLastColumn => {
                let n = self.space().cols.len();
                n > 0 && self.focus_column(n - 1)
            }
            Act::FocusOutput(d) => match self.beside(d) {
                Some(o) => {
                    self.out = o;
                    true
                }
                None => false,
            },
            Act::FocusTab(n) => {
                let Some((o, s, c, _)) = tile else { return false };
                let col = &self.outs[o].spaces[s].cols[c];
                if !col.tabbed {
                    return false;
                }
                let ids: Vec<Id> = col.rows.iter().map(|w| w.id).collect();
                self.cycle_ids(&ids, id, n)
            }
            Act::SwitchFloating => {
                let from = matches!(loc, Some(Loc::Float { .. }));
                let sp = &self.outs[self.out].spaces[self.outs[self.out].active];
                let wanted = |x: Id| if from { sp.tile(x).is_some() } else { sp.floats.iter().any(|w| w.id == x) };
                match self.recent.iter().copied().find(|&x| wanted(x)) {
                    Some(n) => {
                        self.focused(n);
                        true
                    }
                    None => false,
                }
            }
            Act::MoveColumn(d) => {
                let Some((o, s, c, _)) = tile else { return self.move_float(d, id, loc) };
                let cols = &mut self.outs[o].spaces[s].cols;
                let to = if d == Dir::Left { c.checked_sub(1) } else { Some(c + 1).filter(|&n| n < cols.len()) };
                to.map(|to| cols.swap(c, to)).is_some()
            }
            Act::MoveWindow(d) => {
                let Some((o, s, c, r)) = tile else { return self.move_float(d, id, loc) };
                let col = &mut self.outs[o].spaces[s].cols[c];
                let to = match d {
                    Dir::Up => r.checked_sub(1),
                    Dir::Down => Some(r + 1).filter(|&n| n < col.rows.len()),
                    _ => return self.run(Act::MoveColumn(d), id),
                };
                let Some(to) = to else { return false };
                col.rows.swap(r, to);
                col.shown = to;
                true
            }
            Act::ToOutput(d) => {
                let (Some(to), Some(_)) = (self.beside(d), loc) else { return false };
                let Some((win, float)) = self.detach(id) else { return false };
                let a = self.outs[to].active;
                self.insert(win, to, a, float);
                self.focused(id);
                true
            }
            Act::Workspace(n) => self.go(n.max(1) - 1),
            Act::WorkspaceStep(n) => {
                let to = self.outs[self.out].active as i32 + n;
                to >= 0 && self.go(to as usize)
            }
            Act::ToWorkspace(n) => self.send(id, loc, n.max(1) - 1),
            Act::ToWorkspaceStep(n) => {
                let to = self.outs[self.out].active as i32 + n;
                to >= 0 && self.send(id, loc, to as usize)
            }
            Act::Consume(d) => {
                let Some((o, s, c, _)) = tile else { return false };
                let to = if d == Dir::Left { c.checked_sub(1) } else { Some(c + 1).filter(|&n| n < self.outs[o].spaces[s].cols.len()) };
                let Some(to) = to else { return false };
                let alone = self.outs[o].spaces[s].cols[c].rows.len() == 1;
                let key = self.outs[o].spaces[s].cols[to].rows[0].id;
                let Some((win, _)) = self.detach(id) else { return false };
                let sp = &mut self.outs[o].spaces[s];
                let to = sp.tile(key).map_or(to - (alone && to > c) as usize, |t| t.0);
                Self::join(&mut sp.cols[to], win);
                self.focused(id);
                true
            }
            Act::ConsumeFrom(d) => {
                let Some((o, s, c, _)) = tile else { return false };
                let sp = &self.outs[o].spaces[s];
                let from = if d == Dir::Left { c.checked_sub(1) } else { Some(c + 1).filter(|&n| n < sp.cols.len()) };
                let Some(from) = from else { return false };
                let pulled = sp.cols[from].rows[sp.cols[from].shown].id;
                let Some((win, _)) = self.detach(pulled) else { return false };
                let sp = &mut self.outs[o].spaces[s];
                let Some((c, r)) = sp.tile(id) else { return false };
                sp.cols[c].insert(r + 1, win);
                sp.cols[c].shown = r;
                true
            }
            Act::Expel(d) => {
                let Some((o, s, c, _)) = tile else { return false };
                if self.outs[o].spaces[s].cols[c].rows.len() < 2 {
                    return self.run(Act::Consume(d), id);
                }
                let r = self.outs[o].spaces[s].cols[c].rows.iter().position(|w| w.id == id).unwrap_or(0);
                let mut win = self.outs[o].spaces[s].cols[c].take(r);
                win.weight = 1.0;
                let extent = if win.extent > 0.0 { win.extent } else { self.rules.extent };
                let mut col = Column { extent, ..Column::default() };
                col.insert(0, win);
                self.outs[o].spaces[s].cols.insert(c + (d == Dir::Right) as usize, col);
                true
            }
            Act::Cycle(n) => {
                let now = self.width_of(loc);
                let p = &self.rules.presets;
                let next = if n < 0 {
                    p.iter().rev().find(|&&v| v < now - EPS).or(p.last())
                } else {
                    p.iter().find(|&&v| v > now + EPS).or(p.first())
                };
                next.copied().is_some_and(|v| self.set_width(loc, v))
            }
            Act::Width(d) => {
                let now = self.width_of(loc);
                self.set_width(loc, (now + d).clamp(now.min(0.1), WIDEST))
            }
            Act::SetWidth(v) => self.set_width(loc, v.clamp(0.1, WIDEST)),
            Act::Height(d) => self.change_height(loc, d),
            Act::ToggleTabbed => {
                let Some((o, s, c, r)) = tile else { return false };
                let col = &mut self.outs[o].spaces[s].cols[c];
                (col.tabbed, col.shown) = (!col.tabbed, r);
                true
            }
            Act::ToggleFloating => {
                let Some((win, float)) = self.detach(id) else { return false };
                let (o, a) = (self.out, self.outs[self.out].active);
                self.insert(win, o, a, !float);
                self.focused(id);
                true
            }
            Act::TogglePinned => match loc {
                Some(Loc::Float { .. }) => {
                    self.win(id).map(|w| w.pinned = !w.pinned).is_some()
                }
                Some(Loc::Tile { .. }) => {
                    self.run(Act::ToggleFloating, id);
                    self.win(id).map(|w| w.pinned = true).is_some()
                }
                _ => false,
            },
            Act::ToggleMax => match loc {
                Some(Loc::Tile { o, s, c, r }) => {
                    let col = &mut self.outs[o].spaces[s].cols[c];
                    if col.rows[r].mode != Mode::Normal {
                        col.rows[r].mode = Mode::Normal;
                    } else if col.saved > 0.0 {
                        (col.extent, col.saved) = (col.saved, 0.0);
                    } else {
                        (col.saved, col.extent) = (col.extent, 1.0);
                    }
                    true
                }
                _ => self.toggle_mode(loc, Mode::Max),
            },
            Act::ToggleEdges => self.toggle_mode(loc, Mode::Edges),
            Act::ToggleFull => self.toggle_mode(loc, Mode::Full),
            Act::Center => match loc {
                Some(Loc::Tile { .. }) | None => false,
                _ => {
                    self.center(id);
                    true
                }
            },
            Act::ToScratch => {
                if matches!(loc, Some(Loc::Scratch(_)) | None) {
                    return false;
                }
                let key = self.space().key;
                let Some((mut win, floating)) = self.detach(id) else { return false };
                (win.pinned, win.mode) = (false, Mode::Normal);
                self.scratch.push(Stored { win, space: key, floating });
                self.scratch_on = None;
                self.fit_float(id);
                true
            }
            Act::ToggleScratch => {
                if self.scratch_on.take() == Some(self.out) {
                    return true;
                }
                self.show_scratch();
                true
            }
            Act::NextScratch => {
                if self.scratch_on != Some(self.out) {
                    return false;
                }
                let ids: Vec<Id> = self.scratch.iter().map(|s| s.win.id).collect();
                self.cycle_ids(&ids, id, 1)
            }
            Act::FromScratch => {
                let Some(Loc::Scratch(i)) = loc else { return false };
                let (key, floating) = (self.scratch[i].space, self.scratch[i].floating);
                let Some((win, _)) = self.detach(id) else { return false };
                self.scratch_on = None;
                let home = self.outs.iter().enumerate().find_map(|(o, out)| Some((o, out.spaces.iter().position(|s| s.key == key)?)));
                let (o, s) = home.unwrap_or((self.out, self.outs[self.out].active));
                self.insert(win, o, s, floating);
                self.focused(id);
                true
            }
        }
    }

    /// A window joins the end of a column, or the place after the tab being shown.
    fn join(col: &mut Column, win: Win) {
        let at = if col.tabbed { col.shown + 1 } else { col.rows.len() };
        col.insert(at, win);
    }

    fn cycle_ids(&mut self, ids: &[Id], id: Id, n: i32) -> bool {
        if ids.is_empty() {
            return false;
        }
        let to = ids.iter().position(|&x| x == id).map_or(0, |i| (i as i32 + n).rem_euclid(ids.len() as i32) as usize);
        self.focused(ids[to]);
        ids[to] != id
    }

    fn focus_column(&mut self, c: usize) -> bool {
        let Some(id) = self.space().cols.get(c).map(|c| c.rows[c.shown].id) else { return false };
        self.focused(id);
        true
    }

    fn step_focus(&mut self, d: Dir, id: Id, loc: Option<Loc>) -> bool {
        match loc {
            Some(Loc::Tile { o, s, c, r }) => {
                let col = &self.outs[o].spaces[s].cols[c];
                let row = match d {
                    Dir::Left => return c > 0 && self.focus_column(c - 1),
                    Dir::Right => return self.focus_column(c + 1),
                    _ if col.tabbed => None,
                    Dir::Up => r.checked_sub(1),
                    Dir::Down => Some(r + 1).filter(|&n| n < col.rows.len()),
                };
                let Some(next) = row.map(|r| col.rows[r].id) else { return false };
                self.focused(next);
                true
            }
            Some(Loc::Float { o, s, i }) => {
                // The nearest floating window whose middle lies that way.
                let mid = |f: Rect| (f.l + f.w() / 2, f.t + f.h() / 2);
                let (x, y) = mid(self.outs[o].spaces[s].floats[i].float);
                let far = |w: &&Win| {
                    let (a, b) = mid(w.float);
                    let (dx, dy) = (a - x, b - y);
                    let ok = match d {
                        Dir::Left => dx < 0,
                        Dir::Right => dx > 0,
                        Dir::Up => dy < 0,
                        Dir::Down => dy > 0,
                    };
                    ok.then_some(dx as i64 * dx as i64 + dy as i64 * dy as i64)
                };
                let sp = &self.outs[o].spaces[s];
                let next = sp.floats.iter().filter(|w| w.id != id && far(w).is_some()).min_by_key(far).map(|w| w.id);
                next.map(|n| self.focused(n)).is_some()
            }
            Some(Loc::Scratch(_)) => self.run(Act::NextScratch, id),
            None => self.focus_column(0),
        }
    }

    /// The next monitor that way, by where they stand on the desk.
    fn beside(&self, d: Dir) -> Option<usize> {
        let mid = |r: Rect| (r.l + r.w() / 2, r.t + r.h() / 2);
        let (x, y) = mid(self.outs[self.out].desk);
        let far = |i: usize| {
            let (a, b) = mid(self.outs[i].desk);
            match d {
                Dir::Left => x - a,
                Dir::Right => a - x,
                Dir::Up => y - b,
                Dir::Down => b - y,
            }
        };
        (0..self.outs.len()).filter(|&i| i != self.out && far(i) > 0).min_by_key(|&i| far(i))
    }

    fn go(&mut self, s: usize) -> bool {
        self.scratch_on = None;
        let o = &mut self.outs[self.out];
        let to = s.min(o.spaces.len() - 1);
        core::mem::replace(&mut o.active, to) != to
    }

    fn send(&mut self, id: Id, loc: Option<Loc>, s: usize) -> bool {
        let Some(Loc::Tile { o, .. } | Loc::Float { o, .. }) = loc else { return false };
        let s = s.min(self.outs[o].spaces.len() - 1);
        if s == self.outs[o].active {
            return false;
        }
        let Some((mut win, float)) = self.detach(id) else { return false };
        win.pinned = false;
        self.insert(win, o, s, float);
        self.focused(id);
        true
    }

    fn move_float(&mut self, d: Dir, id: Id, loc: Option<Loc>) -> bool {
        let (o, l) = match loc {
            Some(l @ Loc::Float { o, .. }) => (o, l),
            Some(l @ Loc::Scratch(_)) => (self.out, l),
            _ => return false,
        };
        let (pad, area) = (self.outs[o].metrics(&self.rules).pad, self.outs[o].work);
        let w = self.at(l);
        let f = w.float;
        let (x, y) = match d {
            Dir::Left => (pad, f.t),
            Dir::Right => (area.w() - pad - f.w(), f.t),
            Dir::Up => (f.l, pad),
            Dir::Down => (f.l, area.h() - pad - f.h()),
        };
        w.float = Rect::at(x, y, f.w(), f.h());
        self.fit_float(id);
        true
    }

    fn toggle_mode(&mut self, loc: Option<Loc>, mode: Mode) -> bool {
        let Some(l) = loc else { return false };
        let w = self.at(l);
        w.mode = if w.mode == mode { Mode::Normal } else { mode };
        true
    }

    fn width_of(&self, loc: Option<Loc>) -> f64 {
        match loc {
            Some(Loc::Tile { o, s, c, .. }) => self.outs[o].spaces[s].cols[c].extent,
            Some(Loc::Float { o, s, i }) => self.outs[o].spaces[s].floats[i].float.w() as f64 / self.outs[o].work.w().max(1) as f64,
            Some(Loc::Scratch(i)) => self.scratch[i].win.float.w() as f64 / self.outs[self.out].work.w().max(1) as f64,
            None => 0.0,
        }
    }

    fn set_width(&mut self, loc: Option<Loc>, v: f64) -> bool {
        match loc {
            Some(Loc::Tile { o, s, c, .. }) => {
                let col = &mut self.outs[o].spaces[s].cols[c];
                (col.extent, col.saved) = (v, 0.0);
                true
            }
            Some(l) => {
                let aw = self.outs[self.out].work.w();
                let w = self.at(l);
                let (f, nw) = (w.float, round(aw as f64 * v.min(1.0)).max(w.min.0));
                // Grows and shrinks around its middle.
                (w.float, w.mode) = (Rect::at(f.l + (f.w() - nw) / 2, f.t, nw, f.h()), Mode::Normal);
                let id = w.id;
                self.fit_float(id);
                true
            }
            None => false,
        }
    }

    fn change_height(&mut self, loc: Option<Loc>, d: f64) -> bool {
        match loc {
            Some(Loc::Tile { o, s, c, r }) => {
                let col = &mut self.outs[o].spaces[s].cols[c];
                let total = col.weight();
                let own = col.rows[r].weight.max(MIN_WEIGHT);
                if col.rows.len() == 1 {
                    let target = (own / total + d).clamp(0.1, 1.0) * total;
                    // Free space keeps its share above and below. Without any, it opens below.
                    let above = if col.lead > 0.0 { col.lead / (col.lead + col.free) } else { 0.0 };
                    let left = total - target;
                    (col.rows[0].weight, col.lead, col.free) = (target, left * above, left * (1.0 - above));
                    return true;
                }
                let floor = MIN_WEIGHT * (col.rows.len() - 1) as f64;
                let target = (own + d * total).clamp(MIN_WEIGHT, (total - floor).max(MIN_WEIGHT));
                let mut change = target - own;
                // Free space gives or takes first, then the other rows in proportion.
                let spare = col.free + col.lead;
                if spare > 0.0 {
                    let used = change.min(spare);
                    let k = 1.0 - used / spare;
                    (col.free, col.lead, change) = (col.free * k, col.lead * k, change - used);
                }
                let others: f64 = total - col.free - col.lead - own;
                for (i, w) in col.rows.iter_mut().enumerate() {
                    if i != r {
                        w.weight = (w.weight - change * w.weight / others.max(MIN_WEIGHT)).max(MIN_WEIGHT);
                    }
                }
                col.rows[r].weight = target;
                true
            }
            Some(l) => {
                let ah = self.outs[self.out].work.h();
                let w = self.at(l);
                let nh = (w.float.h() + round(ah as f64 * d)).max(w.min.1).max(ah / 10).min(ah);
                let f = w.float;
                w.float = Rect::at(f.l, f.t + (f.h() - nh) / 2, f.w(), nh);
                let id = w.id;
                self.fit_float(id);
                true
            }
            None => false,
        }
    }

    // ---- placing ----

    /// Where every window belongs once everything has come to rest. Other workspaces sit above and below the screen, so
    /// that switching can slide.
    pub fn targets(&self) -> Vec<Target> {
        let mut out = Vec::new();
        for (o, mon) in self.outs.iter().enumerate() {
            let step = mon.rect.h() + mon.metrics(&self.rules).gap;
            for s in 0..mon.spaces.len() {
                let dy = (s as i32 - mon.active as i32) * step;
                out.extend(self.placed(o, s).into_iter().map(|t| Target { rect: t.rect.shift(0, dy), ..t }));
            }
        }
        let on = self.scratch_on.unwrap_or(self.out);
        for s in &self.scratch {
            if let Some(mon) = self.outs.get(on) {
                let rect = self.float_rect(&s.win, mon);
                out.push(Target { id: s.win.id, rect, out: on, top: true, hidden: self.scratch_on.is_none() });
            }
        }
        out
    }

    /// The windows of one workspace, where they are when it is shown.
    fn placed(&self, o: usize, s: usize) -> Vec<Target> {
        let mut out = Vec::new();
        let mon = &self.outs[o];
        let m = mon.metrics(&self.rules);
        let inner = mon.inner(&self.rules);
        let sp = &mon.spaces[s];
        let lanes = sp.lanes(m).0;
        let mut full = false;
        for (c, col) in sp.cols.iter().enumerate() {
            let (x, w) = (inner.l + lanes[c].0 - sp.scroll, lanes[c].1);
            full |= col.rows.iter().any(|w| w.mode == Mode::Full && w.id == sp.focus);
            let (lead, heights) = heights(col, inner.h(), m.gap);
            let mut y = inner.t + lead;
            for (r, win) in col.rows.iter().enumerate() {
                let rect = match win.mode {
                    Mode::Full => Rect::at(mon.rect.l + x - mon.work.l, mon.rect.t, mon.rect.w(), mon.rect.h()),
                    Mode::Edges => Rect::at(x, mon.work.t, mon.work.w(), mon.work.h()),
                    _ if col.tabbed => Rect::at(x, inner.t, w, inner.h()),
                    _ => Rect::at(x, y, w, heights[r]),
                };
                y += heights[r] + m.gap;
                out.push(Target { id: win.id, rect, out: o, top: false, hidden: col.tabbed && r != col.shown });
            }
        }
        for win in &sp.floats {
            let rect = self.float_rect(win, mon);
            // A focused full-screen window covers everything else.
            let top = win.mode != Mode::Full && !(full && sp.focus != win.id);
            out.push(Target { id: win.id, rect, out: o, top, hidden: false });
        }
        out
    }

    fn float_rect(&self, win: &Win, mon: &Output) -> Rect {
        match win.mode {
            Mode::Full => mon.rect,
            Mode::Edges => mon.work,
            Mode::Max => mon.inner(&self.rules),
            Mode::Normal => win.float.shift(mon.work.l, mon.work.t),
        }
    }
}

/// Splits a column's height between its rows: the free space above them, then each. The last row takes what rounding left.
fn heights(col: &Column, all: i32, gap: i32) -> (i32, Vec<i32>) {
    let n = col.rows.len() as i32;
    let stack = (all - (n - 1) * gap).max(n);
    let scale = stack as f64 / col.weight();
    let (mut lead, mut free) = (round(col.lead * scale), round(col.free * scale));
    let mut h: Vec<i32> = col.rows.iter().map(|w| round(w.weight.max(MIN_WEIGHT) * scale).max(w.min.1.min(stack)).max(1)).collect();
    // A row that needs more than its share takes it from the free space, then from the tallest others.
    let mut over = h.iter().sum::<i32>() + lead + free - stack;
    for space in [&mut free, &mut lead] {
        let cut = over.clamp(0, *space);
        (*space, over) = (*space - cut, over - cut);
    }
    while over > 0 {
        let Some(i) = (0..h.len()).filter(|&i| h[i] > col.rows[i].min.1.max(1)).max_by_key(|&i| h[i]) else { break };
        let room = h[i] - col.rows[i].min.1.max(1);
        let cut = room.min((over + n - 1) / n);
        h[i] -= cut;
        over -= cut;
    }
    // Minimums that cannot all fit: every row keeps its top on screen, and overlaps the next one a little.
    if over > 0 {
        let sum = h.iter().map(|&v| v as i64).sum::<i64>().max(1);
        for v in &mut h {
            *v = ((*v as i64 * stack as i64 / sum) as i32).max(1);
        }
    }
    if let Some(last) = h.last_mut() {
        *last -= over.min(0);
    }
    (lead, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELL: Rect = Rect::at(-2560, -1440, 2560, 1440);
    const MAIN: Rect = Rect::at(0, 0, 3840, 2160);

    /// The user's desk: the Dell on the left, the 4K on the right and main, both with a taskbar at the bottom.
    fn desk() -> World {
        let mon = |name: &str, r: Rect, desk: Rect, scale: f64| Output {
            name: name.into(),
            rect: r,
            work: Rect::new(r.l, r.t, r.r, r.b - (48.0 * scale) as i32),
            desk,
            scale,
            ..Output::default()
        };
        let mut w = World::default();
        w.set_outputs(vec![mon("4k", MAIN, MAIN, 1.5), mon("dell", DELL, Rect::at(-2560, 0, 2560, 1440), 1.0)]);
        w
    }

    fn with(n: isize) -> World {
        let mut w = desk();
        for i in 1..=n {
            w.open(Win::new(i), 0, false, true);
        }
        w
    }

    fn rect(w: &World, id: Id) -> Rect {
        w.targets().iter().find(|t| t.id == id).unwrap().rect
    }

    /// Columns of the visible workspace of the focused monitor, as lists of windows.
    fn cols(w: &World) -> Vec<Vec<Id>> {
        let o = &w.outs[w.out];
        o.spaces[o.active].cols.iter().map(|c| c.rows.iter().map(|r| r.id).collect()).collect()
    }

    /// What must hold after any action.
    fn sane(w: &World) {
        let mut seen = std::collections::HashSet::new();
        for o in &w.outs {
            assert!(o.active < o.spaces.len());
            assert!(o.spaces.last().unwrap().is_empty(), "no empty workspace at the end");
            for (i, s) in o.spaces.iter().enumerate() {
                assert!(i == o.active || i == o.spaces.len() - 1 || !s.is_empty(), "stale empty workspace");
                for c in &s.cols {
                    assert!(!c.rows.is_empty() && c.shown < c.rows.len());
                    assert!(c.rows.iter().all(|r| r.weight > 0.0 && r.weight.is_finite()), "{c:?}");
                }
                for id in s.cols.iter().flat_map(|c| &c.rows).chain(&s.floats).map(|w| w.id) {
                    assert!(seen.insert(id), "window {id} twice");
                }
                if s.focus == 0 {
                    assert!(s.is_empty(), "nothing focused: {s:?}");
                } else {
                    assert!(s.tile(s.focus).is_some() || s.floats.iter().any(|w| w.id == s.focus));
                }
            }
        }
        for t in w.targets() {
            assert!(t.rect.w() > 0 && t.rect.h() > 0, "{t:?}");
        }
        // The focused window is on its monitor, whole unless it is wider than what the monitor can show.
        let f = w.focus();
        if f != 0 {
            let t = w.targets().into_iter().find(|t| t.id == f).unwrap();
            let m = w.outs[t.out].rect;
            assert!(!t.hidden && t.rect.hits(&m), "focus off screen: {t:?}");
            // A floating window may hang off the edge, where the user dropped it.
            let room = w.outs[t.out].inner(&w.rules).w();
            assert!(w.is_floating(f) || t.rect.w() > room || (t.rect.l >= m.l && t.rect.r <= m.r), "focus cut: {t:?}");
        }
    }

    #[test]
    fn two_halves_fill_the_screen_and_a_third_scrolls() {
        let mut w = with(2);
        let (a, b) = (rect(&w, 1), rect(&w, 2));
        // 8 px gap and 2 px border at 150 %: 15 px at the edges, 18 px between windows.
        assert_eq!((a.l, b.r), (15, 3825));
        assert_eq!(b.l - a.r, 18);
        assert_eq!((a.t, a.b), (15, 2160 - 72 - 15));
        w.open(Win::new(3), 0, false, true);
        assert_eq!(rect(&w, 3).r, 3825);
        assert!(rect(&w, 1).r < 0);
        assert!(w.act(Act::Focus(Dir::Left)) && w.focus() == 2);
        assert_eq!(rect(&w, 3).r, 3825, "2 was already visible, nothing moves");
        w.act(Act::Focus(Dir::Left));
        assert_eq!(rect(&w, 1).l, 15);
    }

    #[test]
    fn the_overview_shows_every_workspace_in_place() {
        let mut w = with(3);
        w.act(Act::ToWorkspace(2));
        let rows = w.rows(0);
        assert_eq!(rows.iter().map(|r| r.cards.len()).collect::<Vec<_>>(), [2, 1, 0]);
        assert_eq!((rows[0].focus, rows[1].focus), (2, 3));
        // The hidden ones too are where they will be once shown.
        assert_eq!(rows[1].cards[0].rect, rect(&w, 3));
        w.act(Act::Workspace(1));
        assert_eq!(w.rows(0)[0].cards.iter().map(|c| c.rect).collect::<Vec<_>>(), [rect(&w, 1), rect(&w, 2)]);
        assert_eq!(rows[1].cards[0].rect, w.rows(0)[1].cards[0].rect);
    }

    #[test]
    fn a_card_is_carried_to_another_workspace() {
        let mut w = with(3);
        w.act(Act::ToWorkspace(2));
        let one = rect(&w, 3);
        // 1 and 2 on the first workspace, 3 alone on the second. Dropping 1 on the lower half of 3 puts it below.
        assert!(w.lift(1, false) && w.lifted() == 1 && w.has(1) && !w.targets().iter().any(|t| t.id == 1));
        assert_eq!(w.rows(0).iter().map(|r| r.cards.len()).collect::<Vec<_>>(), [1, 1, 0]);
        let mid = ((one.l + one.r) / 2, one.b - 50);
        let h = w.hint(0, 1, mid.0, mid.1).unwrap();
        assert!((h.l, h.r, h.b) == (one.l, one.r, one.b) && h.h() == 225, "{h:?} in {one:?}");
        assert!(w.drop_on(0, 1, mid, (0, 0)));
        sane(&w);
        assert_eq!((w.focus(), w.outs[0].active, cols(&w)), (1, 1, vec![vec![3, 1]]));
        // Beside a column it makes one of its own.
        assert!(w.lift(1, false));
        let h = w.hint(0, 1, one.l - 5, 500).unwrap();
        assert_eq!((h.w(), h.r, h.h()), (450, one.l - 18, one.h()));
        assert!(w.drop_on(0, 1, (one.l - 5, 500), (0, 0)));
        sane(&w);
        assert_eq!(cols(&w), [[1], [3]]);
        // On the empty one at the end.
        w.lift(1, false);
        assert_eq!(w.hint(0, 2, 100, 100), Some(Rect::at(15, 15, 450, 2160 - 72 - 30)));
        assert!(w.drop_on(0, 2, (100, 100), (0, 0)));
        sane(&w);
        assert_eq!((w.outs[0].active, w.outs[0].spaces.len()), (2, 4));
        // On the other monitor.
        w.lift(1, false);
        assert!(w.drop_on(1, 0, (-1000, -1000), (0, 0)));
        sane(&w);
        assert_eq!((w.out, w.focus(), w.outs[0].spaces.len()), (1, 1, 3));
    }

    #[test]
    fn a_card_dropped_between_two_workspaces_makes_one() {
        let mut w = with(3);
        w.act(Act::ToWorkspace(2));
        w.lift(2, false);
        assert!(w.drop_between(0, 1));
        sane(&w);
        assert_eq!(w.rows(0).iter().map(|r| r.focus).collect::<Vec<_>>(), [1, 2, 3, 0]);
        assert_eq!((w.outs[0].active, w.focus()), (1, 2));
        // The only window of its workspace: that one goes.
        w.lift(2, false);
        assert!(w.drop_between(0, 0));
        sane(&w);
        assert_eq!(w.rows(0).iter().map(|r| r.focus).collect::<Vec<_>>(), [2, 1, 3, 0]);
        // Let go nowhere, or closed while in the air.
        w.lift(3, false);
        assert!(w.drop_back());
        sane(&w);
        assert_eq!((w.outs[0].active, w.focus()), (2, 3));
        w.lift(3, false);
        w.close(3);
        sane(&w);
        assert!(!w.has(3) && w.lifted() == 0 && !w.drop_back());
    }

    #[test]
    fn a_floating_card_lands_where_it_is_let_go() {
        let mut w = with(1);
        w.open(Win { float: Rect::at(100, 100, 800, 600), ..Win::new(7) }, 0, true, true);
        assert!(w.lift(7, false) && w.hint(0, 0, 500, 500).is_none());
        assert!(w.drop_on(0, 1, (900, 700), (700, 572)));
        sane(&w);
        assert_eq!((w.outs[0].active, rect(&w, 7)), (1, Rect::at(700, 572, 800, 600)));
    }

    /// Carried over the desk with Win and the mouse.
    #[test]
    fn a_window_is_carried_over_the_desk() {
        let mut w = with(4);
        w.act(Act::Focus(Dir::Left));
        // 1 and 2 are off to the left, 3 and 4 on screen.
        let (three, four) = (rect(&w, 3), rect(&w, 4));
        w.hold(4);
        assert_eq!((w.focus(), rect(&w, 4)), (4, four));
        assert!(w.lift(4, true) && w.focus() == 4 && w.has(4), "it keeps the keyboard");
        // The strip is now 1, 2, 3 and stays where it was, but for its end.
        assert_eq!((rect(&w, 2).l, rect(&w, 3).r), (15, 3825));
        let (two, three_) = (rect(&w, 2), rect(&w, 3));
        // Between two columns, the place is across the gap; the first and last fifth of each belong to it.
        let h = w.hint(0, 0, two.r - 50, 700).unwrap();
        assert_eq!((h.w(), (h.l + h.r) / 2, h.t, h.b), (450, two.r + 9, two.t, two.b));
        assert_eq!(w.hint(0, 0, three_.l + 50, 700), Some(h));
        // Over the middle of one: above it or below it, each with its own half.
        let up = w.hint(0, 0, two.l + 900, 300).unwrap();
        assert_eq!((up, w.hint(0, 0, two.l + 900, 1900).unwrap().b), (Rect::at(two.l, two.t, two.w(), 225), two.b));
        // Along the sides of the monitor: the ends of the strip, though others are shown there.
        assert_eq!(w.hint(0, 0, 10, 700), Some(Rect::at(0, two.t, 450, two.h())));
        assert_eq!(w.hint(0, 0, 3835, 700), Some(Rect::at(3840 - 450, two.t, 450, two.h())));
        assert!(w.drop_on(0, 0, (10, 700), (0, 0)));
        sane(&w);
        assert_eq!((cols(&w), rect(&w, 4).l), (vec![vec![4], vec![1], vec![2], vec![3]], 15));
        // Onto another, then back where it was: the heights are as before.
        w.lift(4, true);
        w.drop_on(0, 0, (900, 1900), (0, 0));
        assert_eq!(cols(&w), [vec![1, 4], vec![2], vec![3]]);
        w.act(Act::Height(0.2));
        let (one, four) = (rect(&w, 1), rect(&w, 4));
        w.lift(4, true);
        assert_eq!(rect(&w, 1).h(), one.h() + four.h() + 18);
        w.drop_on(0, 0, (900, 1900), (0, 0));
        assert_eq!((rect(&w, 1), rect(&w, 4)), (one, four));
        // Not dropped after all.
        w.lift(4, true);
        assert!(w.drop_back());
        assert_eq!((rect(&w, 1), rect(&w, 4), cols(&w)), (one, four, vec![vec![1, 4], vec![2], vec![3]]));
        sane(&w);
        _ = three;
    }

    /// A window keeps the width of a column that was its own, maximized or not; one of several had none.
    #[test]
    fn a_carried_window_keeps_its_width() {
        let mut w = with(3);
        w.act(Act::SetWidth(0.4));
        w.act(Act::ToggleMax);
        w.lift(3, true);
        w.drop_on(0, 0, (10, 700), (0, 0));
        assert_eq!(cols(&w), [[3], [1], [2]]);
        let c = &w.outs[0].spaces[0].cols[0];
        assert_eq!((c.extent, c.saved), (1.0, 0.4));
        w.act(Act::ToggleMax);
        w.act(Act::Consume(Dir::Right));
        let shared = cols(&w);
        assert_eq!(shared.len(), 2, "{shared:?}");
        w.lift(1, true);
        w.drop_on(1, 0, (-1000, -1000), (0, 0));
        assert_eq!((w.out, w.outs[1].spaces[0].cols[0].extent), (1, 0.5));
        sane(&w);
    }

    /// All the tabs of a column are carried by the one that shows.
    #[test]
    fn tabs_are_carried_together() {
        let mut w = with(4);
        w.act(Act::Consume(Dir::Left));
        w.act(Act::ToggleTabbed);
        assert_eq!(cols(&w), [vec![1], vec![2], vec![3, 4]]);
        w.lift(4, true);
        assert!(w.has(3) && w.has(4) && cols(&w).len() == 2);
        // Never into another column.
        let one = rect(&w, 1);
        w.drop_on(0, 0, ((one.l + one.r) / 2 - 200, 700), (0, 0));
        assert_eq!(cols(&w), [vec![3, 4], vec![1], vec![2]]);
        assert!(w.outs[0].spaces[0].cols[0].tabbed && w.focus() == 4);
        sane(&w);
        // The one carried is closed, then another.
        w.lift(4, true);
        w.close(4);
        assert_eq!((cols(&w), w.lifted()), (vec![vec![3], vec![1], vec![2]], 0));
        sane(&w);
    }

    #[test]
    fn a_column_is_pulled_by_its_sides() {
        let mut w = with(3);
        let (two, three) = (rect(&w, 2), rect(&w, 3));
        // The middle of a window has no edge.
        assert_eq!(w.grip(3, three.l + 900, 1000), None);
        // By the right: the left side stays. The strip is longer than the screen.
        let g = w.grip(3, three.r - 10, 1000).unwrap();
        assert_eq!(g.edges, RIGHT);
        assert!(w.pull(&g, -400, 90));
        // At the end of the strip, that brings more of what is on the left.
        assert_eq!((rect(&w, 3).w(), rect(&w, 3).r, rect(&w, 2).w()), (three.w() - 400, 3825, two.w()));
        assert!(w.pull(&g, 300, 0));
        assert_eq!((rect(&w, 3).l, rect(&w, 3).w()), (three.l, three.w() + 300));
        assert!(w.pull(&g, 0, 0));
        assert_eq!((rect(&w, 3), rect(&w, 2)), (three, two));
        // By the left: what one column gains the other loses.
        let g = w.grip(3, three.l + 10, 1000).unwrap();
        w.pull(&g, -300, 0);
        assert_eq!((rect(&w, 2).l, rect(&w, 2).w(), rect(&w, 3).l, rect(&w, 3).r), (two.l, two.w() - 300, three.l - 300, three.r));
        // Until the other is as small as it can be. Then this one grows alone.
        w.pull(&g, -1700, 0);
        let least = (0.15_f64 * 3810.0).round() as i32;
        assert_eq!((rect(&w, 2).w(), rect(&w, 3).w(), rect(&w, 3).r), (least, three.w() + 1700, three.r));
        w.pull(&g, 5000, 0);
        assert_eq!(rect(&w, 3).w(), least);
        w.pull(&g, 0, 0);
        w.settle(3);
        assert_eq!((rect(&w, 2), rect(&w, 3)), (two, three));
        sane(&w);
    }

    /// A strip shorter than the screen is centred, so it grows on both sides and the edge follows the mouse.
    #[test]
    fn a_short_strip_grows_on_both_sides() {
        let mut w = with(1);
        let r = rect(&w, 1);
        let g = w.grip(1, r.r - 10, 1000).unwrap();
        w.pull(&g, 200, 0);
        assert!((rect(&w, 1).r - r.r - 200).abs() <= 1 && (rect(&w, 1).l - r.l + 200).abs() <= 1);
        // The first column has a left edge too, for the same reason.
        let g = w.grip(1, rect(&w, 1).l + 10, 1000).unwrap();
        w.pull(&g, 200, 0);
        assert!((rect(&w, 1).r - r.r).abs() <= 1 && (rect(&w, 1).l - r.l).abs() <= 1);
        // Then it fills the screen and scrolls.
        let g = w.grip(1, r.r - 10, 1000).unwrap();
        w.pull(&g, 1200, 0);
        assert!(rect(&w, 1).l == 15 && rect(&w, 1).w() > 3900);
        sane(&w);
    }

    #[test]
    fn rows_are_pulled_by_their_top_and_bottom() {
        let mut w = with(2);
        w.act(Act::Consume(Dir::Left));
        let (one, two) = (rect(&w, 1), rect(&w, 2));
        // A corner pulls both ways. Between two rows, what one gains the other loses.
        let g = w.grip(2, two.r - 5, two.t + 5).unwrap();
        assert_eq!(g.edges, TOP | RIGHT);
        w.pull(&g, 0, -200);
        assert!((rect(&w, 2).t - two.t + 200).abs() <= 1 && rect(&w, 2).b == two.b && rect(&w, 1).t == one.t);
        assert!((rect(&w, 1).b - one.b + 200).abs() <= 1);
        // The last row's bottom leaves room below, the first row's top room above.
        let g = w.grip(2, two.l + 900, two.b - 5).unwrap();
        w.pull(&g, 0, -300);
        assert!((rect(&w, 2).b - two.b + 300).abs() <= 1, "{:?} {two:?}", rect(&w, 2));
        let g = w.grip(1, one.l + 900, one.t + 5).unwrap();
        w.pull(&g, 0, 250);
        assert!((rect(&w, 1).t - one.t - 250).abs() <= 1);
        w.settle(1);
        sane(&w);
        // The next one above takes that room.
        w.open(Win::new(3), 0, false, true);
        w.lift(3, true);
        let gone = rect(&w, 1);
        w.drop_on(0, 0, (gone.l + 900, 30), (0, 0));
        assert_eq!(cols(&w), [[3, 1, 2]]);
        assert!(rect(&w, 3).t == 15 && (rect(&w, 3).h() - 240).abs() <= 12, "{:?}", rect(&w, 3));
        sane(&w);
        // Not below what a program accepts.
        w.win(3).unwrap().min = (0, 200);
        let g = w.grip(3, rect(&w, 3).l + 900, rect(&w, 3).b - 5).unwrap();
        w.pull(&g, 0, -900);
        assert!((rect(&w, 3).h() - 200).abs() <= 2);
    }

    #[test]
    fn a_floating_window_is_pulled_by_any_edge() {
        let mut w = with(1);
        w.open(Win { float: Rect::at(100, 100, 900, 600), min: (300, 0), ..Win::new(7) }, 0, true, true);
        let g = w.grip(7, 110, 110).unwrap();
        assert_eq!(g.edges, LEFT | TOP);
        w.pull(&g, -50, 30);
        assert_eq!(rect(&w, 7), Rect::new(50, 130, 1000, 700));
        w.pull(&g, 2000, 2000);
        assert_eq!(rect(&w, 7), Rect::new(700, 640, 1000, 700));
        // One that filled the screen starts from there.
        w.act(Act::ToggleMax);
        let g = w.grip(7, 3800, 1000).unwrap();
        w.pull(&g, -1000, 0);
        assert_eq!((rect(&w, 7).l, rect(&w, 7).r), (15, 2825));
        // Dropped almost off the monitor, it comes back enough to be caught again.
        w.dragged_float(7, Rect::at(3830, 2100, 800, 600), 0);
        assert_eq!((rect(&w, 7).l, rect(&w, 7).t), (3840 - 113, 2160 - 72 - 113));
        w.dragged_float(7, Rect::at(-790, -595, 800, 600), 0);
        assert_eq!((rect(&w, 7).r, rect(&w, 7).b), (113, 113));
        sane(&w);
    }

    #[test]
    fn the_strip_slides_under_a_carried_window() {
        let mut w = with(5);
        w.lift(5, true);
        let r = rect(&w, 1);
        assert!(w.slide(0, -100) && rect(&w, 1).l == r.l + 100);
        while w.slide(0, -100) {}
        assert_eq!(rect(&w, 1).l, 15);
        w.drop_on(0, 0, (10, 500), (0, 0));
        assert_eq!(cols(&w), [[5], [1], [2], [3], [4]]);
        sane(&w);
    }

    #[test]
    fn one_window_is_centred() {
        let r = rect(&with(1), 1);
        assert!((r.l - (3840 - r.r)).abs() <= 1);
    }

    #[test]
    fn opens_right_of_the_focused_column() {
        let mut w = with(3);
        w.act(Act::Focus(Dir::Left));
        w.act(Act::Focus(Dir::Left));
        w.open(Win::new(9), 0, false, true);
        assert_eq!(cols(&w), [vec![1], vec![9], vec![2], vec![3]]);
    }

    #[test]
    fn focus_goes_left_after_a_close() {
        let mut w = with(3);
        w.close(3);
        assert_eq!(w.focus(), 2);
        w.act(Act::Focus(Dir::Left));
        w.close(1);
        assert_eq!((w.focus(), cols(&w)), (2, vec![vec![2]]));
        w.close(2);
        assert_eq!(w.focus(), 0);
        sane(&w);
    }

    #[test]
    fn consume_stacks_and_expel_gives_the_width_back() {
        let mut w = with(2);
        w.act(Act::Cycle(1));
        let wide = rect(&w, 2).w();
        w.act(Act::Consume(Dir::Left));
        assert_eq!(cols(&w), [vec![1, 2]]);
        let (a, b) = (rect(&w, 1), rect(&w, 2));
        assert_eq!((a.l, a.r, b.t - a.b), (b.l, b.r, 18));
        assert!((a.h() - b.h()).abs() <= 1 && b.b == 2160 - 72 - 15);
        w.act(Act::Expel(Dir::Right));
        assert_eq!((cols(&w), rect(&w, 2).w()), (vec![vec![1], vec![2]], wide));
        w.act(Act::Focus(Dir::Left));
        w.act(Act::ConsumeFrom(Dir::Right));
        assert_eq!((cols(&w), w.focus()), (vec![vec![1, 2]], 1));
        assert!(w.act(Act::Focus(Dir::Down)) && w.focus() == 2);
        assert!(!w.act(Act::Focus(Dir::Down)));
        w.act(Act::MoveWindow(Dir::Up));
        assert_eq!(cols(&w), [vec![2, 1]]);
    }

    #[test]
    fn widths_cycle_through_the_presets_both_ways() {
        let mut w = with(1);
        let mut seen = vec![];
        for n in [1, 1, 1, -1, -1] {
            w.act(Act::Cycle(n));
            seen.push((w.outs[0].spaces[0].cols[0].extent * 1000.0).round() as i32);
        }
        assert_eq!(seen, [667, 333, 500, 333, 667]);
        w.act(Act::Width(-0.02));
        assert!((w.outs[0].spaces[0].cols[0].extent - (2.0 / 3.0 - 0.02)).abs() < 1e-9);
    }

    #[test]
    fn windows_go_home_when_their_monitor_wakes_up() {
        let mut w = with(2);
        w.open(Win::new(20), 1, false, true);
        w.act(Act::ToWorkspace(2));
        w.open(Win::new(21), 1, true, false);
        w.open(Win::new(22), 0, false, true);
        let both: Vec<Output> = w.outs.iter().map(|o| Output { spaces: Vec::new(), active: 0, ..o.clone() }).collect();
        for _ in 0..2 {
            w.set_outputs(both[..1].to_vec());
            sane(&w);
            assert_eq!((w.home_of(20), w.home_of(22)), (Some(both[1].name.as_str()), Some(both[0].name.as_str())));
            assert_eq!(w.focus(), 22);
            w.set_outputs(both.clone());
            sane(&w);
            for (id, o) in [(20, 1), (21, 1), (22, 0), (1, 0)] {
                assert!(matches!(w.locate(id), Some(Loc::Tile { o: a, .. } | Loc::Float { o: a, .. }) if a == o), "{id}");
            }
            assert!(w.outs[1].spaces[w.outs[1].active].floats.iter().any(|f| f.id == 21));
        }
    }

    #[test]
    fn a_rule_can_open_a_window_on_another_workspace() {
        let mut w = with(2);
        w.open(Win::new(50), 0, false, false);
        w.put(50, 9);
        assert_eq!((w.outs[0].active, w.outs[0].spaces.len(), w.outs[0].spaces[1].focus), (0, 3, 50));
        assert_ne!(w.focus(), 50);
        w.open(Win::new(51), 0, false, true);
        w.put(51, 2);
        assert_eq!((w.outs[0].active, w.focus()), (1, 51));
        sane(&w);
    }

    #[test]
    fn heights_move_between_rows_and_come_back() {
        let mut w = with(2);
        w.act(Act::Consume(Dir::Left));
        let all = rect(&w, 1).h() + rect(&w, 2).h();
        w.act(Act::Height(0.1));
        assert_eq!(rect(&w, 1).h() + rect(&w, 2).h(), all);
        assert!((rect(&w, 2).h() - all * 6 / 10).abs() <= 2);
        w.act(Act::Height(-0.1));
        assert!((rect(&w, 1).h() - rect(&w, 2).h()).abs() <= 2);
        // Alone, a window frees the space below it, and the next one takes that space.
        let mut w = with(1);
        w.act(Act::Height(-0.4));
        let r = rect(&w, 1);
        assert_eq!(r.t, 15);
        assert!((r.h() - (2160 - 72 - 30) * 6 / 10).abs() <= 2);
    }

    #[test]
    fn workspaces_grow_and_shrink() {
        let mut w = with(2);
        assert_eq!(w.outs[0].spaces.len(), 2);
        w.act(Act::ToWorkspace(5));
        assert_eq!((w.outs[0].active, w.outs[0].spaces.len(), w.focus()), (1, 3, 2));
        assert_eq!(rect(&w, 1).t, 15 - 2160 - 18, "the other workspace sits above");
        w.act(Act::Workspace(3));
        assert_eq!((w.outs[0].active, w.focus()), (2, 0));
        w.act(Act::Workspace(1));
        assert_eq!((w.focus(), w.outs[0].spaces.len()), (1, 3));
        w.act(Act::ToWorkspace(2));
        assert_eq!((w.outs[0].active, w.outs[0].spaces.len(), cols(&w)), (0, 2, vec![vec![2], vec![1]]));
        sane(&w);
    }

    #[test]
    fn monitors_by_where_they_stand() {
        let mut w = with(2);
        assert!(!w.act(Act::FocusOutput(Dir::Right)));
        assert!(w.act(Act::FocusOutput(Dir::Left)));
        assert_eq!((w.out, w.focus()), (1, 0));
        w.act(Act::FocusOutput(Dir::Right));
        w.act(Act::ToOutput(Dir::Left));
        assert_eq!((w.out, w.focus()), (1, 2));
        assert!(DELL.hits(&rect(&w, 2)) && !MAIN.hits(&rect(&w, 2)));
        assert_eq!(rect(&w, 2).t, -1440 + 10);
    }

    #[test]
    fn a_floating_window_goes_to_another_workspace() {
        let mut w = with(1);
        w.open(Win { float: Rect::at(100, 100, 800, 600), ..Win::new(7) }, 0, true, true);
        assert_eq!(w.focus(), 7);
        assert!(w.act(Act::ToWorkspace(2)));
        sane(&w);
        assert_eq!((w.focus(), w.outs[0].active), (7, 1));
        assert!(w.outs[0].spaces[1].floats.iter().any(|f| f.id == 7));
        assert_eq!(cols(&w), Vec::<Vec<Id>>::new());
    }

    #[test]
    fn floating_keeps_its_place_and_tiles_back() {
        let mut w = with(3);
        w.act(Act::Focus(Dir::Left));
        w.act(Act::ToggleFloating);
        let r = rect(&w, 2);
        assert_eq!((cols(&w), w.focus()), (vec![vec![1], vec![3]], 2));
        assert!(w.targets().iter().find(|t| t.id == 2).unwrap().top);
        w.act(Act::SwitchFloating);
        assert_ne!(w.focus(), 2);
        w.act(Act::SwitchFloating);
        assert_eq!(w.focus(), 2);
        w.act(Act::MoveColumn(Dir::Left));
        assert_eq!(rect(&w, 2).l, 15);
        w.act(Act::ToggleFloating);
        assert_eq!(cols(&w).len(), 3);
        w.act(Act::ToggleFloating);
        assert_eq!((rect(&w, 2).l, rect(&w, 2).w()), (15, r.w()));
        w.act(Act::TogglePinned);
        w.act(Act::Workspace(2));
        assert_eq!(rect(&w, 2).t, r.t, "pinned windows stay");
        assert_eq!(w.outs[0].spaces.len(), 2);
        sane(&w);
        w.act(Act::Workspace(1));
        sane(&w);
    }

    #[test]
    fn full_screen_covers_the_monitor_and_edges_the_usable_area() {
        let mut w = with(3);
        w.act(Act::Focus(Dir::Left));
        w.act(Act::ToggleFull);
        assert_eq!(rect(&w, 2), MAIN);
        w.act(Act::ToggleFull);
        w.act(Act::ToggleEdges);
        assert_eq!(rect(&w, 2), Rect::new(0, 0, 3840, 2160 - 72));
        w.act(Act::ToggleEdges);
        w.act(Act::ToggleMax);
        assert_eq!((rect(&w, 2).l, rect(&w, 2).r), (15, 3825));
        w.act(Act::ToggleMax);
        assert!((rect(&w, 2).w() - (3810 - 18) / 2).abs() <= 1);
        let mut w = with(1);
        w.act(Act::ToggleFull);
        assert_eq!(rect(&w, 1), MAIN);
    }

    #[test]
    fn tabs_show_one_window_at_full_height() {
        let mut w = with(2);
        w.act(Act::Consume(Dir::Left));
        w.act(Act::ToggleTabbed);
        let shown = |w: &World| w.targets().into_iter().filter(|t| !t.hidden).map(|t| t.id).collect::<Vec<_>>();
        assert_eq!((shown(&w), rect(&w, 2).h()), (vec![2], 2160 - 72 - 30));
        w.act(Act::FocusTab(1));
        assert_eq!((shown(&w), w.focus()), (vec![1], 1));
        assert!(!w.act(Act::Focus(Dir::Down)));
        w.open(Win::new(3), 0, false, true);
        w.act(Act::Consume(Dir::Left));
        assert_eq!((cols(&w), shown(&w)), (vec![vec![1, 3, 2]], vec![3]));
        w.close(3);
        assert_eq!(shown(&w), [w.focus()]);
        w.act(Act::ToggleTabbed);
        assert_eq!(shown(&w).len(), 2);
    }

    #[test]
    fn scratchpad_stores_shows_and_restores() {
        let mut w = with(3);
        w.act(Act::ToScratch);
        assert_eq!((cols(&w), w.focus()), (vec![vec![1], vec![2]], 2));
        let hidden = |w: &World| w.targets().iter().find(|t| t.id == 3).unwrap().hidden;
        assert!(hidden(&w));
        w.act(Act::ToggleScratch);
        assert!(!hidden(&w) && w.focus() == 3);
        w.open(Win::new(4), 0, false, true);
        assert_eq!(w.focus(), 4, "a window opened over the scratchpad joins it");
        w.act(Act::NextScratch);
        assert_eq!(w.focus(), 3);
        w.act(Act::Workspace(2));
        assert!(hidden(&w));
        w.act(Act::ToggleScratch);
        w.act(Act::FromScratch);
        assert_eq!((w.outs[0].active, cols(&w).len(), w.focus()), (0, 3, 3));
        w.act(Act::ToggleScratch);
        w.focused(1);
        assert!(w.targets().iter().find(|t| t.id == 4).unwrap().hidden, "clicking behind closes it");
        sane(&w);
    }

    #[test]
    fn a_window_that_refuses_to_shrink_widens_its_column() {
        let mut w = with(2);
        w.act(Act::Consume(Dir::Left));
        w.win(1).unwrap().min = (2400, 1200);
        let (a, b) = (rect(&w, 1), rect(&w, 2));
        assert_eq!((a.w(), b.w()), (2400, 2400));
        assert!(a.h() >= 1200 && a.h() + b.h() == 2160 - 72 - 30 - 18);
        w.win(2).unwrap().min = (9000, 9000);
        assert_eq!(rect(&w, 1).w(), 3810, "never wider than the screen because of the app");
        sane(&w);
    }

    #[test]
    fn dragging_reorders_and_changes_monitor() {
        let mut w = with(3);
        w.act(Act::FocusFirstColumn);
        w.lift(1, true);
        w.drop_on(0, 0, (1920, 500), (0, 0));
        assert_eq!((cols(&w), w.focus()), (vec![vec![2], vec![1], vec![3]], 1));
        w.lift(1, true);
        w.drop_on(1, 0, (-100, -500), (0, 0));
        assert_eq!((w.out, cols(&w)), (1, vec![vec![1]]));
        w.resized_tile(1, 1000);
        assert!((rect(&w, 1).w() - 1000).abs() <= 1);
        sane(&w);
    }

    #[test]
    fn a_monitor_unplugged_and_back() {
        let mut w = with(2);
        w.act(Act::ToOutput(Dir::Left));
        let all = w.outs.clone();
        let strip = |o: &Output| Output { spaces: vec![], active: 0, ..o.clone() };
        w.set_outputs(vec![strip(&all[0])]);
        assert!(w.has(1) && w.has(2) && w.outs.len() == 1);
        sane(&w);
        w.set_outputs(vec![strip(&all[0]), strip(&all[1])]);
        assert_eq!(w.outs[1].spaces.len(), 2, "the window went home, and an empty workspace follows");
        sane(&w);
    }

    /// Long random sessions: no window is lost, doubled or left with a broken size, and the focus stays visible.
    #[test]
    fn random_sessions_stay_sane() {
        use Dir::*;
        let acts = [
            Act::Focus(Left), Act::Focus(Right), Act::Focus(Up), Act::Focus(Down), Act::FocusNext(1), Act::FocusNext(-1), Act::FocusLast,
            Act::FocusOutput(Left), Act::FocusOutput(Right), Act::FocusTab(1), Act::FocusTab(-1), Act::SwitchFloating,
            Act::MoveColumn(Left), Act::MoveColumn(Right), Act::MoveWindow(Up), Act::MoveWindow(Down), Act::ToOutput(Left),
            Act::ToOutput(Right), Act::Workspace(1), Act::Workspace(2), Act::Workspace(9), Act::ToWorkspace(1), Act::ToWorkspace(2),
            Act::ToWorkspace(9), Act::WorkspaceStep(1), Act::ToWorkspaceStep(-1), Act::Consume(Left), Act::Consume(Right),
            Act::ConsumeFrom(Left), Act::ConsumeFrom(Right), Act::Expel(Left), Act::Expel(Right), Act::Cycle(1), Act::Cycle(-1),
            Act::Width(0.1), Act::Width(-0.1), Act::Height(0.1), Act::Height(-0.1), Act::ToggleTabbed, Act::ToggleFloating,
            Act::TogglePinned, Act::ToggleMax, Act::ToggleEdges, Act::ToggleFull, Act::Center, Act::ToScratch, Act::ToggleScratch,
            Act::NextScratch, Act::FromScratch, Act::FocusFirstColumn, Act::FocusLastColumn,
        ];
        let mut rng = 0x9e37_79b9_u64;
        let mut roll = |n: usize| {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng % n as u64) as usize
        };
        for session in 0..300 {
            let mut w = desk();
            let mut alive: Vec<Id> = vec![];
            let mut trail = vec![];
            let both: Vec<Output> = w.outs.iter().map(|o| Output { spaces: vec![], active: 0, ..o.clone() }).collect();
            for step in 1..200 {
                if roll(30) == 0 {
                    // One monitor goes to sleep, or both are awake.
                    let k = roll(4);
                    w.set_outputs(if k < 2 { vec![both[k].clone()] } else { both.clone() });
                }
                match roll(12) {
                    0 | 1 if alive.len() < 9 => {
                        let mut win = Win::new(step);
                        if roll(4) == 0 {
                            win.min = (roll(3000) as i32, roll(2500) as i32);
                        }
                        w.open(win, roll(2), roll(4) == 0, roll(3) > 0);
                        alive.push(step);
                    }
                    2 if !alive.is_empty() => w.close(alive.swap_remove(roll(alive.len()))),
                    3 if !alive.is_empty() => w.focused(alive[roll(alive.len())]),
                    4 if !alive.is_empty() => {
                        let id = alive[roll(alive.len())];
                        let (x, y) = if roll(2) == 0 { (roll(3840) as i32, 900) } else { (-1 - roll(2500) as i32, -700) };
                        match w.output_at(x, y) {
                            // The mouse cannot be on a monitor that is asleep.
                            None => {}
                            Some(o) if w.is_floating(id) => w.dragged_float(id, Rect::at(x, y, 800, 600), o),
                            Some(_) => {}
                        }
                    }
                    // Carried about, over any workspace shown, perhaps while something else happens.
                    5 if !alive.is_empty() => {
                        let id = alive[roll(alive.len())];
                        w.hold(id);
                        if w.lift(id, roll(3) > 0) {
                            match roll(6) {
                                0 => w.close(alive.swap_remove(alive.iter().position(|&a| a == id).unwrap())),
                                1 => _ = w.act(acts[roll(acts.len())]),
                                _ => {}
                            }
                            let o = roll(w.outs.len());
                            if w.lifted() != 0 {
                                w.slide(o, roll(4000) as i32 - 2000);
                            }
                            let (r, s) = (w.outs[o].rect, w.outs[o].active);
                            let p = (r.l + roll(r.w() as usize) as i32, r.t + roll(r.h() as usize) as i32);
                            let shown = w.hint(o, s, p.0, p.1);
                            assert!(shown.is_none_or(|h| h.w() > 0 && h.h() > 0), "{shown:?}");
                            _ = if roll(5) == 0 { w.drop_back() } else { w.drop_on(o, s, p, p) };
                        }
                        assert_eq!(w.lifted(), 0);
                    }
                    // Pulled by an edge, back and forth, then let go.
                    6 if !alive.is_empty() => {
                        let id = alive[roll(alive.len())];
                        w.hold(id);
                        let Some(r) = w.targets().into_iter().find(|t| t.id == id).map(|t| t.rect) else { continue };
                        let (x, y) = (r.l + roll(r.w() as usize) as i32, r.t + roll(r.h() as usize) as i32);
                        if let Some(g) = w.grip(id, x, y) {
                            for _ in 0..3 {
                                assert!(w.pull(&g, roll(6000) as i32 - 3000, roll(4000) as i32 - 2000));
                            }
                        }
                        w.settle(id);
                    }
                    _ => {
                        let a = acts[roll(acts.len())];
                        trail.push(a);
                        w.act(a);
                    }
                }
                for &id in &alive {
                    assert!(w.has(id), "session {session}: window {id} lost after {trail:?}");
                }
                assert_eq!(w.targets().len(), alive.len(), "session {session} after {trail:?}");
                let check = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sane(&w)));
                assert!(check.is_ok(), "session {session} after {trail:?}");
            }
        }
    }
}
