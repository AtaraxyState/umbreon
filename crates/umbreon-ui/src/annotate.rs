//! Drawing on a picture before it is kept: the picture in the middle of the screen, the tools above it.
//!
//! One `Editor` for one monitor, in its pixels. It is told what the mouse and the keyboard do, and draws only what changed.
//! After Noctalia's annotation editor.
use crate::canvas::*;
use crate::edit::{Field, Key, Mods};
use crate::font::{Face, Fonts};
use crate::icons;
use crate::mark::*;
use crate::num::*;
use crate::style::*;
use crate::ui::{Id, Look, Ui, caret_in, rail_of, tip_box};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// What it wants done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    Stay,
    Close,
    Copy,
    Save,
    Done,
    /// Another picture in place of this one: a part of the screen, or the window used before.
    Region,
    Window,
}

pub const INKS: [(u32, &str); 8] = [
    (0xF5_3347, "Red (1)"),
    (0xFF_E833, "Yellow (2)"),
    (0x33_CC66, "Green (3)"),
    (0x33_8CFF, "Blue (4)"),
    (0xFF_991A, "Orange (5)"),
    (0xB3_59F2, "Purple (6)"),
    (0xFF_FFFF, "White (7)"),
    (0x00_0000, "Black (8)"),
];
/// How opaque the inside of a shape is.
const FILLS: [f32; 3] = [0.0, 0.3, 1.0];
const FILL_NAMES: [&str; 3] = ["off", "semi", "opaque"];

/// What it remembers from one time to the next.
#[derive(Clone, PartialEq, Debug)]
pub struct Tools {
    pub tool: Tool,
    pub fill: usize,
    /// Of each tool.
    pub width: [f32; 12],
    pub ink: [u32; 12],
    /// Where the tools were moved to on each monitor, at 100 %.
    pub places: Vec<(String, f32, f32)>,
    pub back: Backdrop,
}

impl Default for Tools {
    fn default() -> Tools {
        let mut ink = [INKS[0].0; 12];
        ink[Tool::Highlighter.n()] = INKS[1].0;
        Tools { tool: Tool::Brush, fill: 0, width: Tool::ALL.map(|t| t.2), ink, places: Vec::new(), back: Backdrop::default() }
    }
}

impl Tools {
    fn limits(t: Tool) -> (f32, f32) {
        if t == Tool::Text { (8.0, 200.0) } else { (1.0, 100.0) }
    }

    /// A line for each thing; what is not understood is left as it is at first.
    pub fn read(s: &str) -> Tools {
        let mut t = Tools::default();
        for line in s.lines() {
            let mut w = line.split_whitespace();
            let what = w.next().unwrap_or("");
            let named = |n: &str| Tool::ALL.iter().find(|t| t.1 == n).map(|t| t.0);
            match what {
                "tool" => t.tool = w.next().and_then(named).unwrap_or(t.tool),
                "fill" => t.fill = w.next().and_then(|f| FILL_NAMES.iter().position(|n| *n == f)).unwrap_or(0),
                "place" => {
                    if let (Some(x), Some(y), Some(on)) = (w.next().and_then(|v| v.parse().ok()), w.next().and_then(|v| v.parse().ok()), w.next()) {
                        t.places.push((on.into(), x, y));
                    }
                }
                "backdrop" => {
                    let v: Vec<i32> = w.filter_map(|v| v.parse().ok()).collect();
                    if let [on, gradient, colours, angle, pad, round, shadow, soft, dark, dx, dy] = v[..] {
                        t.back = Backdrop { on: on == 1, gradient: gradient == 1, colours: colours.clamp(0, 8) as usize, angle, pad, round, shadow: shadow == 1, soft, dark, dx, dy };
                        let said = t.back;
                        (0..SLIDES.len()).for_each(|n| set(&mut t.back, n, get(&said, n)));
                    }
                }
                _ => {
                    if let (Some(tool), Some(width)) = (named(what), w.next().and_then(|v| v.parse::<f32>().ok())) {
                        let (low, high) = Tools::limits(tool);
                        t.width[tool.n()] = round(width.clamp(low, high));
                        t.ink[tool.n()] = w.next().and_then(|v| u32::from_str_radix(v, 16).ok()).map_or(t.ink[tool.n()], |c| c & 0xFF_FFFF);
                    }
                }
            }
        }
        t
    }

    pub fn write(&self) -> String {
        let mut s = format!("tool {}\nfill {}\n", Tool::ALL[self.tool.n()].1, FILL_NAMES[self.fill]);
        for (t, name, _) in Tool::ALL.iter().filter(|t| t.0.has_size()) {
            s += &format!("{name} {} {:06X}\n", self.width[t.n()] as i32, self.ink[t.n()]);
        }
        let b = &self.back;
        s += &format!("backdrop {} {} {} {} {} {} {} {} {} {} {}\n", b.on as i32, b.gradient as i32, b.colours, b.angle, b.pad, b.round, b.shadow as i32, b.soft, b.dark, b.dx, b.dy);
        for (on, x, y) in &self.places {
            s += &format!("place {} {} {on}\n", *x as i32, *y as i32);
        }
        s
    }
}

/// What the sliders of the frame change: name, least, most, step.
const SLIDES: [(&str, i32, i32, i32); 7] = [("Angle", 0, 360, 5), ("Padding", 0, 256, 4), ("Corners", 0, 64, 1), ("Blur", 0, 100, 1), ("Opacity", 0, 100, 1), ("Offset X", -64, 64, 1), ("Offset Y", -64, 64, 1)];
const OPACITY: usize = 4;

fn get(b: &Backdrop, n: usize) -> i32 {
    [b.angle, b.pad, b.round, b.soft, b.dark, b.dx, b.dy][n]
}

fn set(b: &mut Backdrop, n: usize, v: i32) {
    let v = v.clamp(SLIDES[n].1, SLIDES[n].2);
    *[&mut b.angle, &mut b.pad, &mut b.round, &mut b.soft, &mut b.dark, &mut b.dx, &mut b.dy][n] = v;
}

/// The way it is written in its box, and read from there.
fn said(b: &Backdrop, n: usize) -> String {
    let v = get(b, n);
    if n == OPACITY { format!("{}.{:02}", v / 100, v % 100) } else { format!("{v}") }
}

fn meant(s: &str, n: usize) -> Option<i32> {
    let (_, low, high, step) = SLIDES[n];
    let v: f32 = s.trim().replace(',', ".").parse().ok()?;
    let v = if n == OPACITY { v * 100.0 } else { v };
    let v = Some(v).filter(|v| *v >= low as f32 && *v <= high as f32)?;
    Some(low + round((v - low as f32) / step as f32) as i32 * step)
}

// What can be clicked, by kind.
const MAIN: u16 = 1;
const TOOL: u16 = 2;
const INK: u16 = 3;
const SIZE: u16 = 4;
const WIDTH: u16 = 5;
const VIEW: u16 = 6;
const SHOOT: u16 = 7;
const SWITCH: u16 = 8;
const CHIP: u16 = 9;
const SLIDE: u16 = 10;
const VALUE: u16 = 11;

const GRIP: Id = Id(MAIN, 0);
const CLOSE: Id = Id(MAIN, 1);
const UNDO: Id = Id(MAIN, 2);
const REDO: Id = Id(MAIN, 3);
const STROKE: Id = Id(MAIN, 4);
const FILL: Id = Id(MAIN, 5);
const ZOOM: Id = Id(MAIN, 6);
const POINTER: Id = Id(MAIN, 7);
const CAPTURE: Id = Id(MAIN, 8);
const BACK: Id = Id(MAIN, 9);
const COPY: Id = Id(MAIN, 10);
const SAVE: Id = Id(MAIN, 11);
const DONE: Id = Id(MAIN, 12);

/// Icon, what it does, and its key.
const TOOLS: [(char, &str, char); 12] = [
    (icons::ARROWS_MOVE, "Move an annotation (m)", 'm'),
    (icons::BRUSH, "Brush (b)", 'b'),
    (icons::HIGHLIGHT, "Highlighter (h)", 'h'),
    (icons::LINE, "Line (l) · hold Shift to snap the angle", 'l'),
    (icons::ARROW_UP_RIGHT, "Arrow (a) · hold Shift to snap the angle", 'a'),
    (icons::SQUARE, "Rectangle (s) · hold Shift for a square", 's'),
    (icons::CIRCLE, "Ellipse (o) · hold Shift for a circle", 'o'),
    (icons::TYPOGRAPHY, "Text (t)", 't'),
    (icons::NUMBER, "Numbered marker (n)", 'n'),
    (icons::BLUR, "Blur a region (u)", 'u'),
    (icons::ERASER, "Eraser (e)", 'e'),
    (icons::CROP, "Crop the export (c)", 'c'),
];

/// S, M and L: of the tool's own thickness, and the dot that stands for it.
const SIZES: [(f32, f32); 3] = [(0.5, 8.0), (1.0, 12.0), (2.0, 16.0)];
/// What is around the picture, and the tools over it.
const AROUND: f32 = 0.85;
const PANE: f32 = 0.9;
const BAR: f32 = 48.0;
/// The tools stay this far from the edges.
const EDGE: f32 = 4.0;
/// How near one has to click to take a mark.
const NEAR: f32 = 8.0;
/// Between two points of a stroke.
const STEP: f32 = 2.5;
const STEP_WHEEL: f32 = 1.25;
const STEP_BUTTON: f32 = 1.5;
const ZOOMS: (f32, f32) = (0.5, 16.0);
/// What stays on the screen of a picture moved away.
const LEFT: f32 = 64.0;

/// What hangs from the tools.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Open {
    None,
    Stroke,
    Zoom,
    Capture,
    Back,
}

/// What the button that is held down does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Doing {
    Nothing,
    Drawing,
    /// A mark, from here; and whether it did move.
    Moving(P, bool),
    Erasing(P),
    Cropping(P),
    /// Not held: a text is being typed.
    Writing,
    /// The view: where the pointer and the picture were.
    Panning(P, P),
    /// The tools, held there.
    Carrying(P),
    Sliding(usize),
}

/// Something drawn over the picture once, until it changes.
struct Tile {
    at: R,
    pic: Picture,
    /// From its corner.
    hits: Vec<(R, Id)>,
    stale: bool,
}

impl Tile {
    fn new() -> Tile {
        Tile { at: R::default(), pic: Picture { w: 0, h: 0, px: Vec::new() }, hits: Vec::new(), stale: true }
    }
    fn hit(&self, x: f32, y: f32) -> Option<Id> {
        self.hits.iter().rev().find(|h| h.0.has(x - self.at.x, y - self.at.y)).map(|h| h.1)
    }
    fn place(&self, id: Id) -> Option<R> {
        self.hits.iter().find(|h| h.1 == id).map(|h| r(h.0.x + self.at.x, h.0.y + self.at.y, h.0.w, h.0.h))
    }
}

pub struct Editor {
    /// As it was given, and with the finished marks on it.
    base: Picture,
    flat: Picture,
    w: i32,
    h: i32,
    k: f32,
    look: Palette,
    monitor: String,
    /// How many of the picture's pixels make one of its units, and how many units it has.
    fit: f32,
    all: R,
    home: View,
    view: View,
    sheaf: Sheaf,
    /// The mark that is not on `flat` yet.
    live: Option<usize>,
    pub tools: Tools,
    doing: Doing,
    bar: Tile,
    panel: Tile,
    tip: Tile,
    told: Option<Id>,
    open: Open,
    /// The frame around the picture, seen with one pixel for this many.
    around: Option<(Picture, f32)>,
    /// The value being typed, and whether it can be.
    typing: Option<(usize, Field, bool)>,
    hot: Option<Id>,
    was: Option<Id>,
    turned: f32,
    turning: bool,
    held: Option<Id>,
    /// Parts of the screen to draw again.
    dirty: Vec<R>,
}

impl Editor {
    /// For a monitor of `w` by `h` pixels, `k` of them for one at 100 %.
    pub fn new(mut base: Picture, (w, h, k): (i32, i32, f32), monitor: &str, tools: Tools, look: &Palette) -> Editor {
        base.px.iter_mut().for_each(|c| *c |= 0xFF00_0000);
        let (sw, sh) = (w as f32 / k, h as f32 / k);
        let (top, side) = (MD + BAR + LG, LG);
        let (aw, ah) = ((sw - 2.0 * side).max(1.0), (sh - top - side).max(1.0));
        let frame = if tools.back.on { 2.0 * tools.back.pad as f32 } else { 0.0 };
        let fit = k.max((base.w as f32 + frame) / aw).max((base.h as f32 + frame) / ah).max(0.1);
        let all = r(0.0, 0.0, base.w as f32 / fit, base.h as f32 / fit);
        let home = View { x: round((sw - all.w) / 2.0 * k), y: round((top + (ah - all.h) / 2.0) * k), k };
        Editor {
            flat: base.clone(),
            base,
            w,
            h,
            k,
            look: *look,
            monitor: monitor.into(),
            fit,
            all,
            home,
            view: home,
            sheaf: Sheaf::default(),
            live: None,
            tools,
            doing: Doing::Nothing,
            bar: Tile::new(),
            panel: Tile::new(),
            tip: Tile::new(),
            told: None,
            open: Open::None,
            around: None,
            typing: None,
            hot: None,
            was: None,
            turned: -1e6,
            turning: false,
            held: None,
            dirty: Vec::from([r(0.0, 0.0, w as f32, h as f32)]),
        }
    }

    /// The monitor is another one, or not as it was: the same marks, seen as large as fits.
    pub fn refit(&mut self, (w, h, k): (i32, i32, f32), monitor: &str) {
        let (sw, sh) = (w as f32 / k, h as f32 / k);
        let (top, side) = (MD + BAR + LG, LG);
        let (aw, ah) = ((sw - 2.0 * side).max(1.0), (sh - top - side).max(1.0));
        let less = (aw / self.all.w).min(ah / self.all.h).min(1.0);
        (self.w, self.h, self.k, self.monitor) = (w, h, k, monitor.into());
        self.home = View { x: round((sw - self.all.w * less) / 2.0 * k), y: round((top + (ah - self.all.h * less) / 2.0) * k), k: k * less };
        self.view = self.home;
        self.hush();
        self.around = None;
        self.dirty = Vec::from([self.screen()]);
        self.stale();
    }

    fn s(&self, v: f32) -> f32 {
        round(v * self.k)
    }

    fn screen(&self) -> R {
        r(0.0, 0.0, self.w as f32, self.h as f32)
    }

    /// Where the picture is on the screen, and with what goes around it.
    fn shown(&self) -> R {
        let k = self.view.k / self.fit;
        r(self.view.x, self.view.y, self.base.w as f32 * k, self.base.h as f32 * k)
    }

    fn framed(&self) -> R {
        let pad = if self.tools.back.on { self.tools.back.pad as f32 * self.view.k / self.fit } else { 0.0 };
        self.shown().inset(-pad)
    }

    fn at(&self, x: f32, y: f32) -> P {
        ((x - self.view.x) / self.view.k, (y - self.view.y) / self.view.k)
    }

    fn touch(&mut self, b: R) {
        let b = b.whole().both(&self.screen());
        if !b.is_empty() {
            self.dirty.push(b);
        }
    }

    /// The same, in the picture's measure.
    fn touch_mark(&mut self, b: &R) {
        // A pixel of the picture shows a little on its neighbours, all the more when it is seen large.
        let b = self.view.rect(b).inset(-2.0 - 2.0 * self.view.k / self.fit).both(&self.shown().inset(-1.0));
        self.touch(b);
    }

    fn touch_live(&mut self, f: &Fonts) {
        if let Some(m) = self.live.and_then(|n| self.sheaf.marks.get(n)) {
            let b = m.bounds(f);
            let b = if self.doing == Doing::Writing { b.with(&m.caret(f)) } else { b };
            self.touch_mark(&b);
        }
    }

    fn touch_all(&mut self) {
        // With the edge of what is cropped.
        let b = self.framed().inset(-self.s(4.0));
        self.touch(b);
    }

    fn stale(&mut self) {
        (self.bar.stale, self.panel.stale) = (true, true);
    }

    // ---- what is on the picture ----

    /// Draws again the finished marks in this part.
    fn rebuild(&mut self, f: &mut Fonts, part: &R) {
        let own = View { x: 0.0, y: 0.0, k: self.fit };
        let (w, h) = (self.base.w, self.base.h);
        let q = own.rect(part).inset(-2.0).whole().both(&r(0.0, 0.0, w as f32, h as f32));
        if q.is_empty() {
            return;
        }
        let (x0, x1) = (q.x as usize, q.right() as usize);
        for y in q.y as usize..q.bottom() as usize {
            let row = y * w as usize;
            self.flat.px[row + x0..row + x1].copy_from_slice(&self.base.px[row + x0..row + x1]);
        }
        let mut c = Canvas::new(&mut self.flat.px, w, h);
        c.clip = q;
        for (n, m) in self.sheaf.marks.iter().enumerate() {
            if self.live != Some(n) && !own.rect(&m.bounds(f)).inset(-2.0).both(&q).is_empty() {
                draw(&mut c, f, m, own, &Under { p: &self.base, k: self.fit });
            }
        }
        self.touch_mark(part);
    }

    /// The last mark is finished: it goes over the others.
    fn settle(&mut self, f: &mut Fonts) {
        self.touch_live(f);
        (self.live, self.doing) = (None, Doing::Nothing);
        self.sheaf.end();
        if let Some(m) = self.sheaf.marks.last() {
            let b = m.bounds(f);
            draw(&mut Canvas::new(&mut self.flat.px, self.base.w, self.base.h), f, m, View { x: 0.0, y: 0.0, k: self.fit }, &Under { p: &self.base, k: self.fit });
            self.touch_mark(&b);
        }
        self.stale();
    }

    /// Everything these cover, and the numbers if one of them is.
    fn extent(&self, f: &Fonts, marks: &[Mark]) -> R {
        let numbers = marks.iter().any(|m| m.tool == Tool::Number);
        let others = self.sheaf.marks.iter().filter(|m| numbers && m.tool == Tool::Number);
        marks.iter().chain(others).map(|m| m.bounds(f)).reduce(|a, b| a.with(&b)).unwrap_or_default()
    }

    /// The text being typed is done, or was nothing.
    fn commit(&mut self, f: &mut Fonts) {
        if self.doing != Doing::Writing {
            return;
        }
        if self.sheaf.active().is_some_and(|m| !m.text.is_empty()) {
            self.settle(f);
        } else {
            self.give_up(f);
        }
    }

    /// Leaves what is being done as if it had not begun.
    fn give_up(&mut self, f: &mut Fonts) {
        self.touch_live(f);
        match self.doing {
            Doing::Nothing | Doing::Panning(..) | Doing::Carrying(_) | Doing::Sliding(_) => return,
            Doing::Cropping(_) => self.crop(None),
            Doing::Drawing | Doing::Writing => self.sheaf.drop(),
            Doing::Moving(..) | Doing::Erasing(_) => {
                self.sheaf.drop();
                self.live = None;
                self.rebuild(f, &{ self.all });
            }
        }
        (self.live, self.doing) = (None, Doing::Nothing);
        self.stale();
    }

    fn crop(&mut self, to: Option<R>) {
        let had = core::mem::replace(&mut self.sheaf.crop, to);
        match (had, to) {
            (None, None) => {}
            // What is outside of both stays dark.
            (Some(a), Some(b)) if !a.is_empty() && !b.is_empty() => {
                let b = self.view.rect(&a.with(&b)).inset(-self.s(4.0));
                self.touch(b);
            }
            _ => self.touch_all(),
        }
    }

    fn turn(&mut self, f: &mut Fonts, back: bool) {
        self.commit(f);
        if self.doing != Doing::Nothing {
            return;
        }
        let Some(had) = self.sheaf.turn(back) else { return };
        let now = &self.sheaf.marks;
        // What is different lies between what is the same at both ends.
        let from = had.iter().zip(now).take_while(|(a, b)| a == b).count();
        let to = had[from..].iter().rev().zip(now[from..].iter().rev()).take_while(|(a, b)| a == b).count();
        let part = had[from..had.len() - to].iter().chain(&now[from..now.len() - to]).map(|m| m.bounds(f)).reduce(|a, b| a.with(&b));
        if let Some(b) = part {
            self.rebuild(f, &b);
        }
        self.stale();
    }

    // ---- the view ----

    fn look_at(&mut self, mut v: View) {
        let (w, h) = (self.all.w * v.k, self.all.h * v.k);
        let keep = |at: f32, long: f32, room: f32| {
            let (low, high) = (LEFT * self.k - long, room - LEFT * self.k);
            if low > high { (low + high) / 2.0 } else { at.clamp(low, high) }
        };
        (v.x, v.y) = (keep(v.x, w, self.w as f32), keep(v.y, h, self.h as f32));
        if v == self.view {
            return;
        }
        self.touch_all();
        self.view = v;
        self.touch_all();
        self.panel.stale |= self.open == Open::Zoom;
    }

    /// Closer or further, what is at (`x`, `y`) staying there.
    fn zoom(&mut self, x: f32, y: f32, times: f32) {
        let k = (self.view.k * times).clamp(ZOOMS.0 * self.k, ZOOMS.1 * self.k);
        // Not a hair off its true size.
        let k = if (k / self.k - 1.0).abs() < 0.001 { self.k } else { k };
        let p = self.at(x, y);
        let (mut vx, mut vy) = (x - p.0 * k, y - p.1 * k);
        if k == self.k {
            (vx, vy) = (round(vx), round(vy));
        }
        self.look_at(View { x: vx, y: vy, k });
    }

    fn zoom_middle(&mut self, times: f32) {
        let b = self.shown().both(&self.screen());
        let b = if b.is_empty() { self.screen() } else { b };
        self.zoom(b.cx(), b.cy(), times);
    }

    // ---- the mouse ----

    fn id_at(&self, x: f32, y: f32) -> Option<Id> {
        let over = |t: &Tile| t.at.has(x, y);
        if self.open != Open::None && over(&self.panel) { self.panel.hit(x, y) } else { self.bar.hit(x, y).filter(|_| over(&self.bar)) }
    }

    /// What the pointer is on.
    pub fn hot(&self) -> Option<Id> {
        self.hot
    }

    /// Whether this is on the picture or around it, not on the tools.
    pub fn draws_at(&self, x: f32, y: f32) -> bool {
        !(self.bar.at.has(x, y) || self.open != Open::None && self.panel.at.has(x, y))
    }

    fn enabled(&self, id: Id) -> bool {
        match id {
            UNDO => self.sheaf.can_undo(),
            REDO => self.sheaf.can_redo(),
            _ => id != POINTER,
        }
    }

    pub fn press(&mut self, x: f32, y: f32, m: Mods, f: &mut Fonts) {
        self.hush();
        // One can click with a mouse that never moved.
        self.hot = self.id_at(x, y);
        if self.typing.is_some() && self.hot != self.typing.as_ref().map(|t| Id(VALUE, t.0 as u32)) {
            self.valued();
        }
        if !self.draws_at(x, y) {
            let Some(id) = self.hot.filter(|id| self.enabled(*id)) else { return };
            self.held = Some(id);
            match id {
                GRIP => self.doing_with(f, Doing::Carrying((x - self.bar.at.x, y - self.bar.at.y))),
                Id(SLIDE, n) => {
                    self.doing_with(f, Doing::Sliding(n as usize));
                    self.slide(x);
                }
                Id(VALUE, n) => self.value(n as usize, x, m.shift, f),
                _ => {}
            }
            return self.stale();
        }
        if m.ctrl {
            if self.open == Open::Stroke {
                self.show(Open::None);
            }
            return self.doing_with(f, Doing::Panning((x, y), (self.view.x, self.view.y)));
        }
        if self.open != Open::Back {
            self.show(Open::None);
        }
        // A press elsewhere ends a text.
        self.commit(f);
        if self.doing != Doing::Nothing {
            return;
        }
        let p = self.at(x, y);
        if !(p.0 >= 0.0 && p.1 >= 0.0 && p.0 <= self.all.w && p.1 <= self.all.h) {
            return;
        }
        let tool = self.tools.tool;
        let (width, ink) = (self.tools.width[tool.n()], self.tools.ink[tool.n()]);
        match tool {
            Tool::Move => {
                let Some(n) = self.sheaf.at(f, p, NEAR * self.k / self.view.k) else { return };
                self.sheaf.begin();
                (self.live, self.doing) = (Some(n), Doing::Moving(p, false));
                let b = self.sheaf.marks[n].bounds(f);
                self.rebuild(f, &b);
            }
            Tool::Eraser => {
                self.sheaf.begin();
                self.doing = Doing::Erasing(p);
                self.erase(f, p);
            }
            Tool::Crop => {
                self.doing = Doing::Cropping(p);
                self.crop(None);
            }
            _ => {
                let shape = matches!(tool, Tool::Rectangle | Tool::Circle);
                let text = if tool == Tool::Number { format!("{}", self.sheaf.numbers() + 1) } else { String::new() };
                let points = if tool.is_shape() { Vec::from([p, p]) } else { Vec::from([p]) };
                self.sheaf.begin();
                self.sheaf.marks.push(Mark { tool, width, ink, fill: if shape { FILLS[self.tools.fill] } else { 0.0 }, points, text });
                self.live = Some(self.sheaf.marks.len() - 1);
                self.doing = if tool == Tool::Text { Doing::Writing } else { Doing::Drawing };
                if tool == Tool::Number {
                    self.settle(f);
                } else {
                    self.touch_live(f);
                }
            }
        }
        self.stale();
    }

    /// A text being typed ends when something else is held.
    fn doing_with(&mut self, f: &mut Fonts, d: Doing) {
        self.commit(f);
        if self.doing == Doing::Nothing {
            self.doing = d;
        }
    }

    pub fn moved(&mut self, x: f32, y: f32, m: Mods, f: &mut Fonts, now: f32) {
        let hot = match self.doing {
            Doing::Nothing | Doing::Writing => self.id_at(x, y),
            _ => self.hot,
        };
        self.light(hot, now);
        let p = self.at(x, y);
        match self.doing {
            Doing::Nothing | Doing::Writing => {}
            Doing::Panning(from, was) => self.look_at(View { x: was.0 + x - from.0, y: was.1 + y - from.1, ..self.view }),
            Doing::Carrying(by) => {
                let to = ((x - by.0) / self.k, (y - by.1) / self.k);
                self.tools.places.retain(|p| p.0 != self.monitor);
                self.tools.places.push((self.monitor.clone(), to.0, to.1));
                self.stale();
            }
            Doing::Sliding(_) => self.slide(x),
            Doing::Erasing(_) => self.erase(f, p),
            Doing::Cropping(from) => self.crop(Some(between(from, p))),
            Doing::Moving(from, _) => {
                self.touch_live(f);
                if let Some(m) = self.live.and_then(|n| self.sheaf.marks.get_mut(n)) {
                    m.points.iter_mut().for_each(|q| (q.0, q.1) = (q.0 + p.0 - from.0, q.1 + p.1 - from.1));
                }
                self.doing = Doing::Moving(p, true);
                self.touch_live(f);
            }
            Doing::Drawing => {
                let Some(a) = self.sheaf.active() else { return };
                if !a.tool.is_shape() {
                    let last = a.points[a.points.len() - 1];
                    if hypot(p.0 - last.0, p.1 - last.1) < STEP {
                        return;
                    }
                    a.points.push(p);
                    // Only the end of a stroke changes; that of a wide one may be turned.
                    let tail = &a.points[a.points.len().saturating_sub(4)..];
                    let b = tail.iter().fold(r(p.0, p.1, 0.0, 0.0), |b, q| b.with(&r(q.0, q.1, 0.0, 0.0))).inset(-a.width * 0.75);
                    return self.touch_mark(&b);
                }
                let from = a.points[0];
                let to = match a.tool {
                    _ if !m.shift => p,
                    Tool::Line | Tool::Arrow => straight(from, p),
                    _ => square(from, p),
                };
                self.touch_live(f);
                if let Some(a) = self.sheaf.active() {
                    a.points[1] = to;
                }
                self.touch_live(f);
            }
        }
    }

    fn erase(&mut self, f: &mut Fonts, to: P) {
        let Doing::Erasing(from) = self.doing else { return };
        self.doing = Doing::Erasing(to);
        let gone = self.sheaf.erase(f, from, to, self.tools.width[Tool::Eraser.n()] / 2.0);
        if !gone.is_empty() {
            let b = self.extent(f, &gone);
            self.rebuild(f, &b);
        }
    }

    pub fn release(&mut self, x: f32, y: f32, f: &mut Fonts) -> Ask {
        let held = self.held.take();
        match self.doing {
            Doing::Nothing | Doing::Writing => {}
            Doing::Panning(..) | Doing::Carrying(_) | Doing::Sliding(_) => self.doing = Doing::Nothing,
            Doing::Erasing(_) => {
                self.doing = Doing::Nothing;
                self.sheaf.end();
            }
            Doing::Cropping(_) => {
                self.doing = Doing::Nothing;
                if self.sheaf.crop.is_some_and(|c| c.w < 2.0 || c.h < 2.0) {
                    self.crop(None);
                }
            }
            Doing::Moving(_, did) => {
                self.touch_live(f);
                let b = self.live.take().map(|n| self.sheaf.marks[n].bounds(f));
                self.doing = Doing::Nothing;
                if did { self.sheaf.end() } else { self.sheaf.drop() }
                if let Some(b) = b {
                    self.rebuild(f, &b);
                }
            }
            Doing::Drawing => {
                self.touch_live(f);
                if let Some(a) = self.sheaf.active().filter(|a| !a.tool.is_shape()) {
                    simplify(&mut a.points);
                }
                self.settle(f);
            }
        }
        self.stale();
        match held.filter(|id| self.id_at(x, y) == Some(*id)) {
            Some(id) => self.click(id, f),
            None => Ask::Stay,
        }
    }

    /// The right button: only the inside of shapes has something else to do with it.
    pub fn right(&mut self, x: f32, y: f32, f: &mut Fonts) {
        if self.id_at(x, y) == Some(FILL) {
            self.fill(f, 2);
        }
    }

    /// `up`: notches away from the user.
    pub fn wheel(&mut self, x: f32, y: f32, up: f32, m: Mods) {
        if m.ctrl && self.draws_at(x, y) && !matches!(self.doing, Doing::Panning(..)) {
            let mut times = 1.0;
            // Three quarters of a notch from a touchpad are a third of the way, or so.
            (0..(ceil(up.abs()) as i32).min(20)).for_each(|n| times *= 1.0 + (STEP_WHEEL - 1.0) * (up.abs() - n as f32).min(1.0));
            self.zoom(x, y, if up < 0.0 { 1.0 / times } else { times });
        }
    }

    fn light(&mut self, hot: Option<Id>, now: f32) {
        if hot != self.hot {
            self.hush();
            (self.was, self.hot, self.turned, self.turning) = (self.hot, hot, now, true);
        }
    }

    /// The pointer went away.
    pub fn left(&mut self, now: f32) {
        if self.held.is_none() {
            self.light(None, now);
        }
    }

    // ---- the tools ----

    fn show(&mut self, what: Open) {
        if self.open != what {
            self.valued();
            self.open = what;
            self.touch(self.panel.at);
            self.stale();
        }
    }

    fn click(&mut self, id: Id, f: &mut Fonts) -> Ask {
        let toggle = |e: &mut Editor, o: Open| e.show(if e.open == o { Open::None } else { o });
        match id {
            CLOSE => return Ask::Close,
            UNDO => self.turn(f, true),
            REDO => self.turn(f, false),
            STROKE => toggle(self, Open::Stroke),
            ZOOM => toggle(self, Open::Zoom),
            CAPTURE => toggle(self, Open::Capture),
            BACK => toggle(self, Open::Back),
            FILL => self.fill(f, 1),
            COPY | SAVE | DONE => {
                self.commit(f);
                return [Ask::Copy, Ask::Save, Ask::Done][(id.1 - COPY.1) as usize];
            }
            Id(TOOL, n) => self.pick(Tool::ALL[n as usize].0, f),
            Id(INK, n) => self.ink(INKS[n as usize].0, f),
            Id(SIZE, n) => self.thick(Tool::ALL[self.tools.tool.n()].2 * SIZES[n as usize].0, f),
            Id(WIDTH, n) => self.thick(self.tools.width[self.tools.tool.n()] + if n == 0 { -1.0 } else { 1.0 }, f),
            Id(VIEW, 0) => self.zoom_middle(1.0 / STEP_BUTTON),
            Id(VIEW, 1) => self.zoom_middle(STEP_BUTTON),
            Id(VIEW, _) => self.look_at(self.home),
            Id(SHOOT, n) => return if n == 0 { Ask::Region } else { Ask::Window },
            Id(SWITCH, n) => self.back(|b| {
                let v = match n {
                    0 => &mut b.on,
                    1 => &mut b.gradient,
                    _ => &mut b.shadow,
                };
                *v = !*v;
            }),
            Id(CHIP, n) => self.back(|b| (b.colours, b.gradient) = (n as usize, true)),
            _ => {}
        }
        Ask::Stay
    }

    fn pick(&mut self, t: Tool, f: &mut Fonts) {
        self.commit(f);
        if self.doing != Doing::Nothing {
            return;
        }
        self.tools.tool = t;
        if !t.has_size() && self.open == Open::Stroke {
            self.show(Open::None);
        }
        self.stale();
    }

    fn fill(&mut self, f: &mut Fonts, by: usize) {
        self.commit(f);
        self.tools.fill = (self.tools.fill + by) % 3;
        self.stale();
    }

    fn ink(&mut self, c: u32, f: &Fonts) {
        self.tools.ink[self.tools.tool.n()] = c;
        self.restyle(f);
    }

    fn thick(&mut self, v: f32, f: &Fonts) {
        let (low, high) = Tools::limits(self.tools.tool);
        self.tools.width[self.tools.tool.n()] = v.clamp(low, high);
        self.restyle(f);
    }

    /// The text being typed takes what was just chosen.
    fn restyle(&mut self, f: &Fonts) {
        self.stale();
        if self.doing == Doing::Writing {
            self.touch_live(f);
            let (width, ink) = (self.tools.width[Tool::Text.n()], self.tools.ink[Tool::Text.n()]);
            if let Some(m) = self.sheaf.active() {
                (m.width, m.ink) = (width, ink);
            }
            self.touch_live(f);
        }
    }

    // ---- the frame ----

    fn back(&mut self, change: impl FnOnce(&mut Backdrop)) {
        let was = self.tools.back;
        self.touch_all();
        change(&mut self.tools.back);
        if was != self.tools.back {
            self.around = None;
            self.touch_all();
            // It may be much smaller than before.
            self.touch(self.panel.at);
        }
        self.stale();
    }

    fn slide(&mut self, x: f32) {
        let Doing::Sliding(n) = self.doing else { return };
        let Some(b) = self.panel.place(Id(SLIDE, n as u32)) else { return };
        let (rail, (_, low, high, step)) = (rail_of(&b, self.k), SLIDES[n]);
        let v = ((x - rail.x) / rail.w).clamp(0.0, 1.0) * (high - low) as f32;
        self.back(|b| set(b, n, low + round(v / step as f32) as i32 * step));
    }

    /// Types in the box of a slider, from where the pointer is.
    fn value(&mut self, n: usize, x: f32, more: bool, f: &Fonts) {
        let Some(b) = self.panel.place(Id(VALUE, n as u32)) else { return };
        if self.typing.is_none() {
            let mut t = Field::default();
            t.set(&said(&self.tools.back, n));
            self.typing = Some((n, t, true));
        }
        if let Some((_, t, _)) = &mut self.typing {
            t.caret = caret_in(f, self.k, &b, t, x, CAPTION, VALUE_PAD);
            if !more {
                t.anchor = t.caret;
            }
        }
    }

    /// What was typed there counts, if it can.
    fn valued(&mut self) {
        if let Some((n, t, _)) = self.typing.take() {
            if let Some(v) = meant(&t.text, n) {
                self.back(|b| set(b, n, v));
            }
            self.stale();
        }
    }

    // ---- the keyboard ----

    pub fn key(&mut self, k: Key, m: Mods, f: &mut Fonts) -> Ask {
        self.hush();
        if let Some((n, t, good)) = &mut self.typing {
            match k {
                Key::Enter | Key::Tab => match meant(&t.text, *n) {
                    Some(_) => self.valued(),
                    None => *good = false,
                },
                Key::Escape => self.valued(),
                _ => {
                    t.key(k, m);
                    *good = true;
                }
            }
            self.stale();
            return Ask::Stay;
        }
        if self.doing == Doing::Writing {
            match k {
                Key::Enter => self.commit(f),
                Key::Escape => self.give_up(f),
                Key::Back | Key::Char(_) if !m.ctrl || m.alt => {
                    self.touch_live(f);
                    if let Some(a) = self.sheaf.active() {
                        match k {
                            Key::Char(c) => a.text.push(c),
                            _ => _ = a.text.pop(),
                        }
                    }
                    self.touch_live(f);
                }
                _ => {}
            }
            return Ask::Stay;
        }
        if m.ctrl && !m.alt {
            match k {
                Key::Char('0') => self.look_at(self.home),
                Key::Char('-') => self.zoom_middle(1.0 / STEP_BUTTON),
                Key::Char('+' | '=') => self.zoom_middle(STEP_BUTTON),
                Key::Char('z') => self.turn(f, !m.shift),
                Key::Char('y') => self.turn(f, false),
                Key::Char('c') => return Ask::Copy,
                Key::Char('s') => return Ask::Save,
                Key::Char('r') => return Ask::Region,
                Key::Char('w') => return Ask::Window,
                _ => {}
            }
            return Ask::Stay;
        }
        match k {
            Key::Enter => return Ask::Done,
            Key::Escape => {
                if !matches!(self.open, Open::None | Open::Back) {
                    self.show(Open::None);
                } else if self.doing != Doing::Nothing {
                    self.give_up(f);
                } else if self.sheaf.crop.is_some() {
                    self.crop(None);
                } else {
                    return Ask::Close;
                }
            }
            Key::Char(c) => {
                let c = c.to_ascii_lowercase();
                // The row of digits, and what it gives without Shift on a French keyboard.
                let digit = "12345678".chars().position(|d| d == c).or_else(|| "&é\"'(-è_".chars().position(|d| d == c));
                if let Some(n) = TOOLS.iter().position(|t| t.2 == c) {
                    self.pick(Tool::ALL[n].0, f);
                } else if let Some(n) = digit {
                    if self.tools.tool.has_ink() {
                        self.ink(INKS[n].0, f);
                    }
                } else if matches!(c, '[' | ']') {
                    self.thick(self.tools.width[self.tools.tool.n()] + if c == '[' { -1.0 } else { 1.0 }, f);
                } else if c == 'f' {
                    self.fill(f, 1);
                }
            }
            _ => {}
        }
        Ask::Stay
    }

    // ---- explanations ----

    /// The pointer stayed where it is: says what is there.
    pub fn explain(&mut self) {
        if self.doing == Doing::Nothing && self.held.is_none() && self.told.is_none() {
            self.told = self.hot.filter(|id| self.words(*id).is_some());
            self.tip.stale = true;
        }
    }

    /// Whether there is something to explain.
    pub fn puzzled(&self) -> bool {
        self.told.is_none() && self.hot.is_some_and(|id| self.words(id).is_some())
    }

    fn hush(&mut self) {
        if self.told.take().is_some() {
            self.touch(self.tip.at);
            self.tip.at = R::default();
        }
    }

    fn words(&self, id: Id) -> Option<&'static str> {
        Some(match id {
            GRIP => "Drag to move the toolbar",
            CLOSE => "Close editor",
            UNDO => "Undo (Ctrl+Z)",
            REDO => "Redo (Ctrl+Shift+Z)",
            STROKE => "Color and thickness",
            FILL => ["Shape fill: off (f)", "Shape fill: semi-transparent (f)", "Shape fill: opaque (f)"][self.tools.fill],
            ZOOM => "Zoom · Ctrl+wheel to zoom, Ctrl+drag to pan",
            POINTER => "Pointer toggle unavailable: the picture was taken without it",
            CAPTURE => "Capture again",
            BACK => "Backdrop",
            COPY => "Copy the annotated image (Ctrl+C)",
            SAVE => "Save the annotated image (Ctrl+S)",
            DONE => "Apply the screenshot settings (Enter)",
            Id(TOOL, n) => TOOLS[n as usize].1,
            Id(INK, n) => INKS[n as usize].1,
            Id(SIZE, n) => ["Small", "Medium", "Large"][n as usize],
            Id(WIDTH, n) => ["Thinner ([)", "Thicker (])"][n as usize],
            Id(VIEW, n) => ["Zoom out (Ctrl+-)", "Zoom in (Ctrl++)", "Fit to view (Ctrl+0)"][n as usize],
            Id(SHOOT, 0) => "Capture new region (Ctrl+R) · discards the current edit",
            Id(SHOOT, _) => "Capture the window focused when the editor opened (Ctrl+W) · discards the current edit",
            Id(CHIP, n) => GRADIENTS[n as usize],
            _ => return None,
        })
    }

    // ---- drawing ----

    /// Whether `frame` has something to do.
    pub fn moves(&self) -> bool {
        self.turning || !self.dirty.is_empty() || self.bar.stale || self.panel.stale || self.told.is_some() && self.tip.stale
    }

    /// The colours changed.
    pub fn dress(&mut self, look: &Palette) {
        self.look = *look;
        self.around = None;
        self.dirty = Vec::from([self.screen()]);
        self.stale();
    }

    /// Draws what changed since the last time, and says where.
    pub fn frame(&mut self, px: &mut [u32], f: &mut Fonts, now: f32) -> Vec<R> {
        if self.turning {
            self.stale();
            self.turning = now - self.turned < lasts(FAST);
        }
        if core::mem::take(&mut self.bar.stale) {
            self.draw_bar(f, now);
            self.panel.stale = true;
        }
        if core::mem::take(&mut self.panel.stale) {
            self.draw_panel(f, now);
        }
        if core::mem::take(&mut self.tip.stale) {
            self.draw_tip(f);
        }
        let parts = joined(core::mem::take(&mut self.dirty));
        for d in &parts {
            self.paint(px, f, *d);
        }
        parts
    }

    fn paint(&mut self, px: &mut [u32], f: &mut Fonts, d: R) {
        let around = ink(self.look.surface, AROUND);
        for y in d.y as usize..d.bottom() as usize {
            px[y * self.w as usize..][d.x as usize..d.right() as usize].fill(around);
        }
        let (b, shown, ratio) = (self.tools.back, self.shown(), self.view.k / self.fit);
        let mut c = Canvas::new(px, self.w, self.h);
        c.clip = d;
        let mut rad = 0.0;
        if b.on {
            if self.around.is_none() {
                // It has no details: less than the screen shows is enough.
                let step = (self.fit / self.k * 2.0).max(1.0);
                self.around = Some((framed(None, self.base.w, self.base.h, &b, gradient(b.colours, &self.look), step), step));
            }
            if let Some((p, step)) = &self.around {
                let (pad, k) = (b.pad as f32 * ratio, step * ratio);
                c.stretched(p, r(shown.x - pad, shown.y - pad, p.w as f32 * k, p.h as f32 * k), 0.0);
            }
            rad = (b.round as f32).min(self.base.w.min(self.base.h) as f32 / 2.0) * ratio;
        }
        c.stretched(&self.flat, shown, rad);
        if let Some(m) = self.live.and_then(|n| self.sheaf.marks.get(n)) {
            c.clip = d.both(&shown);
            draw(&mut c, f, m, self.view, &Under { p: &self.base, k: self.fit });
            if self.doing == Doing::Writing {
                c.fill(self.view.rect(&m.caret(f)), 0.0, m.ink, 1.0);
            }
            c.clip = d;
        }
        let line = self.s(BORDER).max(1.0);
        if let Some(q) = self.sheaf.crop.map(|q| self.view.rect(&q).both(&shown)).filter(|q| !q.is_empty()) {
            // On whole pixels: nothing shows between two dark parts.
            let (x0, y0, x1, y1) = (round(q.x), round(q.y), round(q.right()), round(q.bottom()));
            let (l, t, e, u) = (shown.x, shown.y, shown.right(), shown.bottom());
            for part in [r(l, t, e - l, y0 - t), r(l, y1, e - l, u - y1), r(l, y0, x0 - l, y1 - y0), r(x1, y0, e - x1, y1 - y0)] {
                if !part.is_empty() {
                    c.fill(part, 0.0, 0, 0.65);
                }
            }
            c.border(r(x0, y0, x1 - x0, y1 - y0).inset(-self.k * 2.0), 0.0, self.k * 2.0, self.look.primary, 1.0);
        }
        if !b.on {
            c.border(shown, 0.0, line, self.look.outline_variant, 1.0);
        }
        let panel = (self.open != Open::None).then_some(&self.panel);
        for t in [Some(&self.bar), panel, self.told.map(|_| &self.tip)].into_iter().flatten() {
            c.stretched(&t.pic, t.at, 0.0);
        }
    }

    /// Draws something on a tile of its own. `at`: where it goes.
    fn on_tile(&self, old: &mut Tile, at: R, f: &mut Fonts, now: f32, paint: impl FnOnce(&Editor, &mut Ui)) {
        let (w, h) = (at.w as i32, at.h as i32);
        let (mut px, mut hits) = (core::mem::take(&mut old.pic.px), core::mem::take(&mut old.hits));
        px.clear();
        px.resize(w as usize * h as usize, 0);
        hits.clear();
        let turn = way(now - self.turned, FAST);
        let c = Canvas::new(&mut px, w, h);
        paint(self, &mut Ui { c, f, p: &self.look, k: self.k, hot: self.hot, was: self.was, turn, held: self.held, hits: &mut hits, now, busy: false, inside: 1.0 });
        *old = Tile { at, pic: Picture { w, h, px }, hits, stale: false };
    }

    fn pane(&self, u: &mut Ui) {
        let b = r(0.0, 0.0, u.c.w as f32, u.c.h as f32);
        let rad = u.rad(RADIUS_XL);
        u.c.fill(b, rad, self.look.surface, PANE);
        u.c.border(b, rad, u.s(BORDER).max(1.0), self.look.outline_variant, 1.0);
    }

    /// What the tools are made of from left to right, groups apart.
    fn items(&self) -> Vec<Vec<(Id, char)>> {
        let t = self.tools.tool;
        let mut stroke = Vec::new();
        if t.has_size() {
            stroke.push((STROKE, icons::CIRCLE_FILLED));
        }
        if matches!(t, Tool::Rectangle | Tool::Circle) {
            stroke.push((FILL, [icons::BUCKET_OFF, icons::BUCKET_DROPLET, icons::BUCKET][self.tools.fill]));
        }
        let mut all = Vec::from([
            Vec::from([(GRIP, icons::GRIP_VERTICAL), (CLOSE, icons::X)]),
            Vec::from([(UNDO, icons::ARROW_BACK_UP), (REDO, icons::ARROW_FORWARD_UP)]),
            (0..12).map(|n| (Id(TOOL, n), TOOLS[n as usize].0)).collect(),
            stroke,
            Vec::from([(ZOOM, icons::ZOOM), (POINTER, icons::POINTER), (CAPTURE, icons::CAMERA)]),
            Vec::from([(BACK, icons::BACKGROUND), (COPY, icons::COPY), (SAVE, icons::DEVICE_FLOPPY), (DONE, icons::CHECK)]),
        ]);
        all.retain(|g| !g.is_empty());
        all
    }

    fn draw_bar(&mut self, f: &mut Fonts, now: f32) {
        let s = |v: f32| round(v * self.k);
        let (items, line, gap) = (self.items(), s(BORDER).max(1.0), s(SM));
        let wide = |id: Id| s(if id == STROKE { 24.0 } else { CONTROL_SM });
        let w = 2.0 * s(MD) + items.iter().map(|g| g.iter().map(|i| wide(i.0) + gap).sum::<f32>() - gap).sum::<f32>() + (items.len() - 1) as f32 * (2.0 * gap + line);
        let h = s(BAR);
        // In the middle, or where it was put.
        let put = self.tools.places.iter().find(|p| p.0 == self.monitor).map(|p| (p.1 * self.k, p.2 * self.k));
        let (x, y) = put.unwrap_or((((self.w as f32 - w) / 2.0).max(s(MD)), s(MD)));
        let keep = |v: f32, long: f32, room: i32| round(v.min(room as f32 - long - s(EDGE)).max(s(EDGE)));
        let at = r(keep(x, w, self.w), keep(y, h, self.h), w, h);
        if let Some(p) = self.tools.places.iter_mut().find(|p| p.0 == self.monitor) {
            (p.1, p.2) = (at.x / self.k, at.y / self.k);
        }
        let old = self.bar.at;
        let mut tile = core::mem::replace(&mut self.bar, Tile::new());
        self.on_tile(&mut tile, at, f, now, |e, u| {
            e.pane(u);
            let mut x = u.s(MD);
            for (n, group) in items.iter().enumerate() {
                if n > 0 {
                    let high = u.s(CONTROL_SM * 0.6);
                    u.c.rule(r(x + gap - gap, round((h - high) / 2.0), line, high), e.look.outline_variant, 1.0);
                    x += line + gap;
                }
                for &(id, icon) in group {
                    let w = wide(id);
                    let b = r(x, round((h - w) / 2.0), w, w);
                    match id {
                        STROKE => e.stroke_button(u, b),
                        // It can be moved to, for its explanation.
                        _ if !e.enabled(id) => {
                            u.icon(icon, BODY, b.cx(), b.cy(), e.look.on_surface, DISABLED);
                            u.hit(b, id);
                        }
                        _ => {
                            let on = match id {
                                Id(TOOL, n) => e.tools.tool.n() == n as usize,
                                FILL => e.tools.fill > 0,
                                ZOOM => e.open == Open::Zoom,
                                CAPTURE => e.open == Open::Capture,
                                BACK => e.open == Open::Back,
                                _ => false,
                            };
                            u.button(b, id, if id == DONE { Look::Primary } else { Look::Ghost }, Some(icon), BODY, "", on, true);
                        }
                    }
                    x += w + gap;
                }
            }
        });
        self.bar = tile;
        if old != at {
            self.touch(old);
        }
        self.touch(at);
    }

    fn nearest(&self) -> usize {
        let t = self.tools.tool.n();
        let far = |n: usize| (self.tools.width[t] - Tool::ALL[t].2 * SIZES[n].0).abs();
        [0, 2].into_iter().fold(1, |b, n| if far(n) < far(b) { n } else { b })
    }

    fn stroke_button(&self, u: &mut Ui, b: R) {
        let (dot, on) = (SIZES[self.nearest()].1, self.open == Open::Stroke);
        if self.tools.tool.has_ink() {
            self.swatch(u, b, STROKE, self.tools.ink[self.tools.tool.n()], on, Some((icons::CIRCLE_FILLED, dot)));
        } else {
            u.button(b, STROKE, Look::Ghost, Some(icons::CIRCLE_FILLED), dot, "", on, true);
        }
    }

    fn swatch(&self, u: &mut Ui, b: R, id: Id, c: u32, on: bool, icon: Option<(char, f32)>) {
        let rad = u.rad(RADIUS_SM);
        u.c.fill(b, rad, c, 1.0);
        let lit = on || u.hot == Some(id);
        u.c.border(b, rad, u.s(RING), if lit { self.look.on_surface } else { self.look.outline_variant }, 1.0);
        if let Some((i, size)) = icon {
            u.icon(i, size, b.cx(), b.cy(), crate::style::on(c), 1.0);
        }
        u.hit(b, id);
    }

    fn draw_panel(&mut self, f: &mut Fonts, now: f32) {
        let old = self.panel.at;
        if self.open == Open::None {
            self.touch(old);
            self.panel.at = R::default();
            return;
        }
        let b = &self.tools.back;
        let s = |v: f32| round(v * self.k);
        let segments = ["S", "M", "L"].iter().map(|t| f.width(Face::Regular, t, crate::style::text(CAPTION) * self.k) + 2.0 * s(SM)).sum::<f32>() + 2.0 * s(BORDER).max(1.0);
        let (w, h, of) = match self.open {
            Open::Zoom => (s(164.0), s(48.0), ZOOM),
            Open::Capture => (s(84.0), s(48.0), CAPTURE),
            Open::Back => {
                let high = if !b.on { 44.0 } else { 471.0 - if b.gradient { 0.0 } else { 76.0 } - if b.shadow { 0.0 } else { 184.0 } };
                (s(324.0), s(high), BACK)
            }
            _ if self.tools.tool.has_ink() => (s(240.0), s(84.0), STROKE),
            _ => (ceil(segments) + s(130.0), s(56.0), STROKE),
        };
        let (bar, room) = (self.bar.at, self.screen());
        // Under its button, or over it when the tools are in the lower half.
        let below = bar.cy() <= room.h / 2.0;
        let y = if below { bar.bottom() + s(SM) } else { bar.y - s(SM) - h };
        let x = if self.open == Open::Back { bar.right() - w } else { self.bar.place(of).map_or(bar.cx(), |b| b.cx()) - w / 2.0 };
        let keep = |v: f32, long: f32, room: f32| round(v.min(room - long - s(EDGE)).max(s(EDGE)));
        let at = r(keep(x, w, room.w), keep(y, h, room.h), w, h);
        let mut tile = core::mem::replace(&mut self.panel, Tile::new());
        self.on_tile(&mut tile, at, f, now, |e, u| {
            e.pane(u);
            match e.open {
                Open::Stroke => e.stroke_panel(u),
                Open::Zoom => e.zoom_panel(u),
                Open::Capture => {
                    for (n, i) in [icons::SCREENSHOT, icons::APP_WINDOW].into_iter().enumerate() {
                        let b = r(u.s(SM + n as f32 * (CONTROL_SM + XS)), u.s(SM), u.s(CONTROL_SM), u.s(CONTROL_SM));
                        u.button(b, Id(SHOOT, n as u32), Look::Ghost, Some(i), BODY, "", false, true);
                    }
                }
                _ => e.back_panel(u),
            }
        });
        self.panel = tile;
        if old != at {
            self.touch(old);
        }
        self.touch(at);
    }

    fn stroke_panel(&self, u: &mut Ui) {
        let t = self.tools.tool;
        let mut y = u.s(MD);
        if t.has_ink() {
            for (n, (c, _)) in INKS.iter().enumerate() {
                let b = r(u.s(MD + n as f32 * 28.0), y, u.s(20.0), u.s(20.0));
                let on = self.tools.ink[t.n()] == *c;
                self.swatch(u, b, Id(INK, n as u32), *c, on, on.then_some((icons::CHECK, 12.0)));
            }
            y += u.s(28.0);
        }
        let on = (0..3).find(|n| self.tools.width[t.n()] == Tool::ALL[t.n()].2 * SIZES[*n].0).unwrap_or(9);
        u.tabs_of(u.s(MD), y, SIZE, &[('\0', "S"), ('\0', "M"), ('\0', "L")], on, None, CAPTION);
        let (d, end) = (u.s(CONTROL_SM), u.c.w as f32 - u.s(MD));
        u.button(r(end - d, y, d, d), Id(WIDTH, 1), Look::Ghost, Some(icons::PLUS), BODY, "", false, true);
        u.button(r(end - 2.0 * d - u.s(34.0), y, d, d), Id(WIDTH, 0), Look::Ghost, Some(icons::MINUS), BODY, "", false, true);
        let v = format!("{}", self.tools.width[t.n()] as i32);
        u.centred(Face::Regular, CAPTION, &v, end - d - u.s(17.0), y + d / 2.0, u.s(34.0), self.look.on_surface, 1.0);
    }

    fn zoom_panel(&self, u: &mut Ui) {
        let (d, y) = (u.s(CONTROL_SM), u.s(SM));
        for (n, (i, x)) in [(icons::ZOOM_OUT, 8.0), (icons::ZOOM_IN, 88.0), (icons::ZOOM_RESET, 124.0)].into_iter().enumerate() {
            u.button(r(u.s(x), y, d, d), Id(VIEW, n as u32), Look::Ghost, Some(i), BODY, "", false, true);
        }
        let v = format!("{}%", round(self.view.k / self.k * 100.0) as i32);
        u.centred(Face::Regular, CAPTION, &v, u.s(64.0), y + d / 2.0, u.s(48.0), self.look.on_surface, 1.0);
    }

    fn back_panel(&self, u: &mut Ui) {
        let (b, x, end, line) = (&self.tools.back, u.s(MD), u.c.w as f32 - u.s(MD), u.s(BORDER).max(1.0));
        let toggle = |u: &mut Ui, cy: f32, n: u32, t: &str, on: bool| {
            let (face, size) = if n == 0 { (Face::Bold, BODY) } else { (Face::Regular, CAPTION) };
            u.label(face, size, t, x, u.s(cy), end - x, self.look.on_surface, 1.0);
            u.small_toggle(end - u.s(30.0), u.s(cy), Id(SWITCH, n), on as u32 as f32);
        };
        toggle(u, 22.0, 0, "Backdrop", b.on);
        if !b.on {
            return;
        }
        let row = |u: &mut Ui, cy: f32, n: usize| {
            let (name, low, high, _) = SLIDES[n];
            u.label(Face::Regular, CAPTION, name, x, u.s(cy), u.s(72.0), self.look.on_surface, 1.0);
            let (l, e, w) = (x + u.s(80.0), end - u.s(58.0), u.s(50.0));
            let v = (get(b, n) - low) as f32 / (high - low) as f32;
            u.slider(r(l, u.s(cy - 19.0), e - l, u.s(CONTROL)), Id(SLIDE, n as u32), v, 8.0, 18.0, true);
            let (q, id) = (r(end - w, u.s(cy - 16.0), w, u.s(CONTROL_SM)), Id(VALUE, n as u32));
            match self.typing.as_ref().filter(|t| t.0 == n) {
                Some((_, t, good)) => {
                    u.entry(q, id, t, true, true, "", CAPTION, VALUE_PAD, 0.0);
                    if !good {
                        u.c.border(q, u.rad(RADIUS_MD), u.s(RING), self.look.error, 1.0);
                    }
                }
                None => {
                    let mut t = Field::default();
                    t.set(&said(b, n));
                    u.entry(q, id, &t, false, false, "", CAPTION, VALUE_PAD, 0.0);
                }
            }
        };
        let rule = |u: &mut Ui, y: f32| u.c.rule(r(x, u.s(y), end - x, line), self.look.outline_variant, 1.0);
        rule(u, 41.0);
        toggle(u, 60.0, 1, "Gradient", b.gradient);
        let mut y = 97.0;
        if b.gradient {
            let d = u.s(22.0);
            for n in 0..GRADIENTS.len() {
                let q = r(x + round((end - x - d) * n as f32 / 8.0), u.s(78.0), d, d);
                let ((from, to), on) = (gradient(n, &self.look), b.colours == n);
                u.c.slope(q, u.rad(RADIUS_SM), from, to);
                let (wide, c) = if on { (2.5 * u.k, self.look.primary) } else { (line, self.look.outline_variant) };
                u.c.border(q, u.rad(RADIUS_SM), wide, c, 1.0);
                u.hit(q, Id(CHIP, n as u32));
            }
            row(u, 127.0, 0);
            y = 173.0;
        }
        row(u, y, 1);
        row(u, y + 46.0, 2);
        rule(u, y + 73.0);
        toggle(u, y + 92.0, 2, "Shadow", b.shadow);
        if b.shadow {
            (0..4).for_each(|n| row(u, y + 129.0 + 46.0 * n as f32, 3 + n));
        }
    }

    fn draw_tip(&mut self, f: &mut Fonts) {
        let Some((id, words)) = self.told.and_then(|id| Some((id, self.words(id)?))) else { return };
        let Some(of) = self.panel.place(id).filter(|_| self.open != Open::None).or(self.bar.place(id)) else { return };
        let room = self.screen().inset(self.s(EDGE));
        let at = tip_box(f, self.k, &of, words, &room);
        let mut tile = core::mem::replace(&mut self.tip, Tile::new());
        self.on_tile(&mut tile, at, f, 0.0, |_, u| {
            let of = r(of.x - at.x, of.y - at.y, of.w, of.h);
            u.tip(&of, words, &r(room.x - at.x, room.y - at.y, room.w, room.h));
        });
        self.tip = tile;
        self.touch(at);
    }

    // ---- what comes out ----

    /// The picture as it is to be kept, without its frame, which takes long: see `Editor::frame_of`.
    pub fn result(&mut self, f: &mut Fonts) -> Picture {
        self.commit(f);
        self.valued();
        let (w, h) = (self.base.w as f32, self.base.h as f32);
        let all = r(0.0, 0.0, w, h);
        let part = self.sheaf.crop.map(|c| View { x: 0.0, y: 0.0, k: self.fit }.rect(&c).whole().both(&all)).filter(|c| !c.is_empty());
        let q = part.unwrap_or(all);
        if q == all {
            return self.flat.clone();
        }
        let px = (q.y as usize..q.bottom() as usize).flat_map(|y| &self.flat.px[y * w as usize + q.x as usize..][..q.w as usize]).copied().collect();
        Picture { w: q.w as i32, h: q.h as i32, px }
    }

    /// What is to go around it, if anything: for `mark::framed`.
    pub fn frame_of(&self) -> Option<(Backdrop, (u32, u32))> {
        let b = self.tools.back;
        b.on.then(|| (b, gradient(b.colours, &self.look)))
    }
}

/// From the edge of a value's box to its text.
const VALUE_PAD: f32 = XS + 3.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::TOKYO_NIGHT_MOON;

    const NO: Mods = Mods { shift: false, ctrl: false, alt: false };
    const CTRL: Mods = Mods { ctrl: true, ..NO };
    const W: i32 = 1300;
    const H: i32 = 700;

    struct Desk {
        e: Editor,
        px: Vec<u32>,
        f: Fonts,
        now: f32,
    }

    fn desk(tools: Tools, k: f32) -> Desk {
        let (w, h) = (300, 200);
        let base = Picture { w, h, px: (0..w * h).map(|n| 0xFF00_0000 | (n % w * 255 / w) as u32 * 0x1_0001 | (n / w * 255 / h) as u32 * 0x100 & 0xFF00).collect() };
        let mut d = Desk { e: Editor::new(base, (W, H, k), "one", tools, &TOKYO_NIGHT_MOON.derive()), px: alloc::vec![0; (W * H) as usize], f: Fonts::new(), now: 0.0 };
        d.frame();
        d
    }

    impl Desk {
        fn frame(&mut self) {
            self.now += 200.0;
            while self.e.moves() {
                self.e.frame(&mut self.px, &mut self.f, self.now);
            }
        }
        fn key(&mut self, k: Key, m: Mods) -> Ask {
            self.e.key(k, m, &mut self.f)
        }
        fn keys(&mut self, s: &str) {
            s.chars().for_each(|c| _ = self.key(Key::Char(c), NO));
        }
        /// Places of the picture.
        fn drag(&mut self, v: &[P], m: Mods) -> Ask {
            let v: Vec<P> = v.iter().map(|p| self.e.view.at(*p)).collect();
            self.go(&v, m)
        }
        /// Places of the screen.
        fn go(&mut self, v: &[P], m: Mods) -> Ask {
            self.e.moved(v[0].0, v[0].1, m, &mut self.f, self.now);
            self.e.press(v[0].0, v[0].1, m, &mut self.f);
            v[1..].iter().for_each(|p| self.e.moved(p.0, p.1, m, &mut self.f, self.now));
            let l = v[v.len() - 1];
            self.e.release(l.0, l.1, &mut self.f)
        }
        fn click(&mut self, id: Id) -> Ask {
            self.frame();
            let b = self.e.panel.place(id).or(self.e.bar.place(id)).unwrap_or_else(|| panic!("{id:?} is not there"));
            self.go(&[(b.cx(), b.cy())], NO)
        }
    }

    #[test]
    fn a_part_drawn_again_is_as_the_whole() {
        // Always the same numbers.
        let mut seed = 7u32;
        let mut any = |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) % n
        };
        for k in [1.0, 1.5] {
            let (mut d, mut most) = (desk(Tools::default(), k), 0);
            for step in 0..400 {
                let what = any(14);
                let shift = Mods { shift: any(3) == 0, ..NO };
                let mut spot = || (450.0 + any(400) as f32, 200.0 + any(300) as f32);
                let (a, b, c, e) = (spot(), spot(), spot(), spot());
                let n = any(12);
                match what {
                    0..=5 => _ = d.key(Key::Char(TOOLS[n as usize].2), NO),
                    6 => _ = d.key(Key::Char(['f', '1', '3', '[', ']', '7'][n as usize % 6]), NO),
                    7 => _ = d.key(Key::Char('z'), Mods { shift: n < 4, ..CTRL }),
                    8 => d.e.wheel(a.0, a.1, if n < 6 { 1.0 } else { -1.0 }, CTRL),
                    9 => _ = d.go(&[a, b], CTRL),
                    10 => _ = d.key(if n < 6 { Key::Escape } else { Key::Enter }, NO),
                    11 => _ = d.click([ZOOM, BACK, STROKE, CAPTURE][n as usize % if d.e.tools.tool.has_size() { 4 } else { 2 }]),
                    12 if d.e.open == Open::Back => _ = d.click(Id(SWITCH, if d.e.tools.back.on { n % 3 } else { 0 })),
                    _ => d.keys("é2 "),
                }
                d.go(&[a, b, c, e], shift);
                d.frame();
                most = most.max(d.e.sheaf.marks.len());
                let mut whole = alloc::vec![0; d.px.len()];
                let all = d.e.screen();
                d.e.paint(&mut whole, &mut d.f, all);
                if let Some(n) = whole.iter().zip(&d.px).position(|(a, b)| a != b) {
                    panic!("step {step} ({what}, {:?}) at {k}: {:x} instead of {:x} at {}, {}", d.e.tools.tool, d.px[n], whole[n], n % W as usize, n / W as usize);
                }
                // The marks as if they were all made at once.
                let had = d.e.flat.px.clone();
                d.e.rebuild(&mut d.f, &{ d.e.all });
                if let Some(n) = had.iter().zip(&d.e.flat.px).position(|(a, b)| a != b) {
                    panic!("step {step} ({what}, {:?}) at {k}: the marks are not the same at {}, {}", d.e.tools.tool, n % 300, n / 300);
                }
                d.frame();
            }
            assert!(most > 3, "{most}");
        }
    }

    #[test]
    fn a_text_is_typed() {
        let mut d = desk(Tools::default(), 1.0);
        d.keys("t");
        d.drag(&[(50.0, 100.0)], NO);
        d.keys("Été 12b");
        d.key(Key::Back, NO);
        d.key(Key::Char('z'), CTRL);
        d.key(Key::Char('€'), Mods { ctrl: true, alt: true, shift: false });
        assert_eq!(d.e.sheaf.marks[0].text, "Été 12€");
        // Another size and colour while typing.
        d.click(STROKE);
        d.click(Id(SIZE, 2));
        d.click(Id(INK, 3));
        assert_eq!((d.e.sheaf.marks[0].width, d.e.sheaf.marks[0].ink), (48.0, INKS[3].0));
        assert_eq!(d.e.doing, Doing::Writing);
        assert_eq!(d.key(Key::Enter, NO), Ask::Stay);
        assert_eq!((d.e.doing, d.e.live), (Doing::Nothing, None));
        // Without a letter it was nothing; Escape leaves it.
        d.drag(&[(50.0, 150.0)], NO);
        d.drag(&[(80.0, 150.0)], NO);
        d.keys("no");
        d.key(Key::Escape, NO);
        assert_eq!(d.e.sheaf.marks.len(), 1);
        assert_eq!(d.key(Key::Enter, NO), Ask::Done);
        // The one being typed counts when one is done with the mouse.
        d.drag(&[(80.0, 180.0)], NO);
        d.keys("yes");
        assert_eq!(d.click(COPY), Ask::Copy);
        assert_eq!(d.e.sheaf.marks[1].text, "yes");
    }

    #[test]
    fn undone_marks_leave_nothing() {
        let mut d = desk(Tools::default(), 1.0);
        let clear = d.px.clone();
        for t in ["b", "h", "l", "a", "s", "o", "n", "u"] {
            d.keys(t);
            d.drag(&[(20.0, 20.0), (90.0, 120.0), (200.0, 60.0)], NO);
        }
        assert_eq!(d.e.sheaf.marks.len(), 8);
        // Take away the number and what else is there, then get it back.
        d.keys("e");
        d.drag(&[(20.0, 20.0)], NO);
        assert_eq!(d.e.sheaf.marks.len(), 0);
        d.key(Key::Char('z'), CTRL);
        assert_eq!(d.e.sheaf.marks.len(), 8);
        for _ in 0..12 {
            d.key(Key::Char('z'), CTRL);
        }
        assert!(d.e.flat.px == d.e.base.px);
        d.keys("b");
        d.e.sheaf = Sheaf::default();
        d.e.stale();
        d.e.left(d.now);
        d.frame();
        d.frame();
        assert!(clear == d.px, "something is left on the screen");
    }

    #[test]
    fn marks_can_be_moved_and_the_export_cropped() {
        let mut d = desk(Tools::default(), 1.0);
        d.keys("s");
        d.drag(&[(20.0, 20.0), (60.0, 60.0)], Mods { shift: true, ..NO });
        d.keys("m");
        d.drag(&[(20.0, 40.0), (50.0, 45.0), (120.0, 90.0)], NO);
        assert_eq!(d.e.sheaf.marks[0].points, [(120.0, 70.0), (160.0, 110.0)]);
        // Nothing to undo when it did not move.
        d.drag(&[(120.0, 90.0)], NO);
        d.key(Key::Char('z'), CTRL);
        assert_eq!(d.e.sheaf.marks[0].points[0], (20.0, 20.0));
        d.keys("c");
        d.drag(&[(10.0, 10.0), (110.0, 90.0)], NO);
        let p = d.e.result(&mut d.f);
        assert_eq!((p.w, p.h), (100, 80));
        assert_eq!(p.px[10 * 100 + 10], 0xFFF5_3347);
        assert_eq!(p.px[79 * 100 + 99], d.e.base.px[89 * 300 + 109]);
        // Beyond the picture there is nothing to keep.
        d.drag(&[(250.0, 150.0), (900.0, 900.0)], NO);
        let p = d.e.result(&mut d.f);
        assert_eq!((p.w, p.h), (50, 50));
        // Escape: the crop, then the editor.
        assert_eq!(d.key(Key::Escape, NO), Ask::Stay);
        assert_eq!(d.e.result(&mut d.f).w, 300);
        assert_eq!(d.key(Key::Escape, NO), Ask::Close);
    }

    #[test]
    fn the_view_keeps_what_is_under_the_pointer() {
        let mut d = desk(Tools::default(), 1.0);
        let home = d.e.view;
        let p = d.e.at(700.0, 380.0);
        (0..5).for_each(|_| d.e.wheel(700.0, 380.0, 1.0, CTRL));
        let q = d.e.at(700.0, 380.0);
        assert!((p.0 - q.0).abs() < 0.01 && (p.1 - q.1).abs() < 0.01);
        (0..5).for_each(|_| d.e.wheel(700.0, 380.0, -1.0, CTRL));
        assert_eq!(d.e.view, home);
        (0..50).for_each(|_| d.e.wheel(700.0, 380.0, 1.0, CTRL));
        assert_eq!(d.e.view.k, 16.0);
        (0..50).for_each(|_| d.e.wheel(700.0, 380.0, -1.0, CTRL));
        assert_eq!(d.e.view.k, 0.5);
        d.go(&[(600.0, 300.0), (-5000.0, 9000.0)], CTRL);
        assert!(d.e.shown().both(&d.e.screen()).w >= 63.0 && d.e.shown().both(&d.e.screen()).h >= 63.0);
        d.key(Key::Char('0'), CTRL);
        assert_eq!(d.e.view, home);
        assert!(d.e.sheaf.marks.is_empty());
    }

    #[test]
    fn the_frame_is_set_with_the_mouse_and_the_keyboard() {
        let mut d = desk(Tools::default(), 1.0);
        d.click(BACK);
        d.click(Id(SWITCH, 0));
        assert!(d.e.tools.back.on);
        d.click(Id(CHIP, 6));
        d.click(Id(SLIDE, 1));
        assert_eq!(d.e.tools.back.pad, 128);
        d.click(Id(VALUE, 1));
        d.key(Key::Char('a'), CTRL);
        d.keys("4x");
        d.key(Key::Enter, NO);
        assert!(d.e.typing.as_ref().is_some_and(|t| !t.2), "not a number");
        d.key(Key::Back, NO);
        d.keys("1");
        d.key(Key::Enter, NO);
        assert_eq!((d.e.tools.back.pad, d.e.typing.is_none()), (40, true));
        d.click(Id(VALUE, 4));
        d.key(Key::Char('a'), CTRL);
        d.keys("0,3");
        // Clicking elsewhere takes it.
        d.click(BACK);
        assert_eq!((d.e.tools.back.dark, d.e.open), (30, Open::None));
        let (b, (from, _)) = d.e.frame_of().unwrap();
        assert_eq!((b.colours, from), (6, 0x2F_80ED));
        // All of it, and where the tools were put, comes back.
        d.go(&[(d.e.bar.place(GRIP).unwrap().cx(), 30.0), (200.0, 500.0)], NO);
        d.frame();
        assert_eq!(d.e.bar.at.x, 172.0);
        let t = Tools::read(&d.e.tools.write());
        assert_eq!(t, d.e.tools);
        assert_eq!(Tools::read("nonsense\nbrush x\nfill what\nbackdrop 1 2\ntool saw\n"), Tools::default());
    }

    #[test]
    fn disabled_buttons_do_nothing() {
        let mut d = desk(Tools::default(), 1.0);
        for id in [UNDO, REDO, POINTER] {
            assert_eq!(d.click(id), Ask::Stay);
        }
        // Nor do they let one draw under the tools.
        assert!(d.e.sheaf.marks.is_empty());
        assert_eq!(d.click(CLOSE), Ask::Close);
        assert_eq!(d.click(DONE), Ask::Done);
        d.click(CAPTURE);
        assert_eq!(d.click(Id(SHOOT, 1)), Ask::Window);
        // Explained after a while, until something moves.
        let b = d.e.bar.place(POINTER).unwrap();
        d.e.moved(b.cx(), b.cy(), NO, &mut d.f, d.now);
        d.frame();
        let before = d.px.clone();
        assert!(d.e.puzzled());
        d.e.explain();
        d.frame();
        assert!(before != d.px && !d.e.puzzled());
        d.e.left(d.now);
        d.frame();
        d.frame();
        d.e.moved(b.cx(), b.cy(), NO, &mut d.f, d.now);
        d.frame();
        d.frame();
        assert!(before == d.px);
    }
}
