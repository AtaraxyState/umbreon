//! The settings window, as Noctalia's: sections on the left, cards of settings on the right, and a search over all of them.
//!
//! What can be chosen is in `prefs`. A choice is made there at once; `Ask` tells the program what changed, so that it applies
//! it and writes it down.
use crate::canvas::*;
use crate::edit::{Field, Key, Mods};
use crate::font::Face;
use crate::icons;
use crate::num::*;
use crate::prefs::{self, ALL, ENTRIES, Kept, Kind, S, SECTIONS, Value, WIDGETS, number};
use crate::search::lower;
use crate::style::*;
use crate::ui::*;
use crate::wall::{Choice, Pick, Picker};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const WIDE: f32 = 1020.0;
pub const TALL: f32 = 900.0;

const CLOSE: u16 = 300;
const MORE: u16 = 301;
const FIELD: u16 = 302;
const CLEAR: u16 = 303;
const ADVANCED: u16 = 304;
const CHANGED: u16 = 305;
const PAGE: u16 = 306;
const SIDE: u16 = 307;
const SIDE_ROLL: u16 = 308;
const ROLL: u16 = 309;
const PILL: u16 = 310;
const HEAD: u16 = 311;
const TOGGLE: u16 = 312;
/// One of the choices side by side: the setting, then the choice in the low byte.
const PART: u16 = 313;
const DROP: u16 = 314;
const LINE: u16 = 315;
const RAIL: u16 = 316;
const TYPED: u16 = 317;
const LESS: u16 = 318;
const PLUS: u16 = 319;
const RESET: u16 = 320;
const FOLDER: u16 = 321;
const PUSH: u16 = 322;
const MENU: u16 = 323;
/// A widget: the part of the bar in the high byte, then its place there.
const WIDGET: u16 = 324;
const AWAY_WITH: u16 = 325;
const ADD: u16 = 326;
const LINES_ROLL: u16 = 327;
/// Anywhere outside of what is open.
const AWAY: u16 = 328;
/// Where the window is held to move it.
pub const TOP: Id = Id(329, 0);

/// What the settings want from the program.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    /// These are something else now. The last word, or still under the pointer.
    Changed(Vec<S>, bool),
    /// The palettes to choose from, for `offer`.
    Palettes(S),
    /// A folder to be chosen in Windows' own window.
    Browse(S),
    Push(S),
}

/// The lines of the menu at the top.
const MORE_LINES: [(&str, S); 2] = [("Open Log", S::OpenLog), ("Open Settings File", S::OpenPrefs)];
const LANES: [S; 3] = [S::Start, S::Middle, S::End];

const LEFT: f32 = 257.0;
/// Left free on the right of the cards.
const RIGHT: f32 = 43.0;
const ROW: f32 = 8.0;

/// What a part of the page is, and how high at 100 %.
#[derive(Clone, PartialEq, Debug)]
enum Part {
    /// The name of a section, above what was found in it.
    Title(usize),
    /// A card: its section, its name, whether it opens and closes, and is open.
    Card(usize, &'static str, bool, bool),
    /// A setting, the lines about it, and whether what tells that it was changed goes below them.
    Row(S, Vec<String>, bool),
    Lanes,
}

struct Placed {
    part: Part,
    y: f32,
    high: f32,
}

/// A widget on its way elsewhere.
#[derive(Clone, Copy)]
struct Carry {
    from: (usize, usize),
    /// Where it was taken, and is.
    at: (f32, f32),
    now: (f32, f32),
}

#[derive(Clone, Copy, PartialEq)]
enum Picks {
    Palette(S),
    Widget(usize),
}

#[derive(Default)]
pub struct Settings {
    section: usize,
    /// Cards that are open, and the sections already seen.
    open: Vec<(usize, &'static str)>,
    seen: u32,
    field: Field,
    focus: bool,
    blink: f32,
    simple: bool,
    changed: bool,
    side: Roll,
    body: Roll,
    levers: Vec<(Id, bool, Move)>,
    typed: Option<(S, Field)>,
    drop: Option<(S, Roll)>,
    menu: bool,
    picker: Option<(Picks, Picker)>,
    /// A first click asks, a second one does.
    sure: bool,
    carry: Option<Carry>,
    /// The card to bring to the top once its place is known.
    aim: Option<&'static str>,
    /// Where rails, fields, lists and lanes were drawn, for what follows the pointer.
    places: Vec<(Id, R)>,
    box_: R,
    k: f32,
}

fn id(kind: u16, s: S) -> Id {
    Id(kind, s as u32)
}

fn of(n: u32) -> S {
    ALL[(n as usize).min(ALL.len() - 1)]
}

/// Whether it means something with what is chosen elsewhere.
fn matters(s: S) -> bool {
    use S::*;
    match s {
        Builtin => prefs::pick(Source) == 0,
        Scheme => prefs::pick(Source) == 1,
        Community => prefs::pick(Source) == 2,
        Speed => prefs::on(Animate),
        PanelInk | PanelLine => prefs::on(PanelBorders),
        NoteInk | NoteEdge => prefs::on(NoteBorder),
        OsdInk | OsdEdge => prefs::on(OsdBorder),
        OsdTall => prefs::pick(OsdWay) == 1,
        BarWait => prefs::pick(BarHide) == 1,
        BarSwitch => prefs::pick(BarHide) != 0,
        BarRoom => prefs::pick(BarHide) == 0,
        BarFar => prefs::pick(BarHide) == 0 && prefs::on(BarRoom),
        BarEdgeInk => prefs::num(BarEdge) > 0.0,
        CapTall | CapRound | CapPad | CapFill | CapAlpha | CapInk | CapEdge => prefs::on(Capsules),
        CapLine => prefs::on(Capsules) && prefs::pick(CapEdge) != 0,
        TuneFirst => !prefs::on(TuneWho),
        ShotHint => prefs::on(ShotAsk) || prefs::on(ShotAgain),
        ShotFormat | ShotKind | ShotForget => prefs::on(ShotSave),
        ShotFine => prefs::on(ShotSave) && prefs::pick(ShotFormat) == 1,
        ShowPlace | WeatherEvery => prefs::on(WeatherOn),
        Sunrise | Sunset => prefs::on(DayOwn),
        LightDay | LightNight => prefs::on(LightPlan),
        RoundSize => prefs::on(Rounds),
        VolMute => prefs::on(VolLabel),
        ShadowWay => prefs::num(ShadowAlpha) > 0.0,
        RotateEvery | RotateOrder | RotateDeep | RotatePause => prefs::on(Rotate),
        SortByUsage => prefs::on(TrackUsage),
        SessionColumns => prefs::on(SessionGrid),
        ShotFolder | ShotName => prefs::on(ShotSave),
        ClipMost | ClipAsk | ClipPaste => prefs::on(ClipOn),
        SoundVolume | SoundNotes | SoundPower | SoundShots | SoundLevel => prefs::on(Sounds),
        _ => true,
    }
}

/// What a setting shows, as words.
fn said(s: S) -> String {
    match (s.entry().kind, prefs::all().get(s)) {
        (Kind::Side(o, _) | Kind::Drop(o, _), Value::Pick(n)) => o[*n].1.into(),
        (Kind::Schemes, Value::Text(t)) => crate::theme::SCHEMES.iter().find(|x| x.0 == t.as_str()).map_or(t.clone(), |x| x.1.into()),
        (Kind::Slider(_, _, step, ..), Value::Num(v)) => number(*v, step),
        (Kind::Stepper(_, _, step, _, unit), Value::Num(v)) => format!("{}{unit}", number(*v, step)),
        (Kind::Boxes(o), Value::List(l)) => format!("{} of {}", o.len() - l.len(), o.len()),
        (_, Value::Text(t)) => t.clone(),
        _ => String::new(),
    }
}

/// The icon and the name of a widget, and whether it means something here.
fn widget(name: &str) -> (char, &str, bool) {
    match WIDGETS.iter().find(|w| w.0 == name) {
        Some(w) => (icons::CUBE, w.2, true),
        None => (icons::TAG, name, false),
    }
}

impl Settings {
    /// Shows this section. Its name is as in the commands.
    pub fn go(&mut self, name: &str) {
        if let Some(n) = SECTIONS.iter().position(|s| s.0 == name) {
            self.turn(n);
        }
    }

    pub fn section(&self) -> usize {
        self.section
    }

    fn turn(&mut self, n: usize) {
        (self.section, self.body, self.sure, self.drop, self.menu, self.typed, self.aim) = (n, Roll::default(), false, None, false, None, None);
        self.field.set("");
        self.focus = false;
        // The first card is open the first time.
        if self.seen >> n & 1 == 0 {
            self.seen |= 1 << n;
            let mut groups = self.groups(n);
            groups.truncate(if prefs::on(S::ExpandAll) { groups.len() } else { 1 });
            self.open.extend(groups.iter().map(|g| (n, *g)));
        }
    }

    fn query(&self) -> String {
        lower(self.field.text.trim())
    }

    fn fits(&self, s: S, q: &str) -> bool {
        let e = s.entry();
        let found = || {
            let all = lower(&format!("{} {} {} {} {}", e.label, e.about, e.group, e.path, SECTIONS[e.section].2));
            q.split_whitespace().all(|w| all.contains(w))
        };
        !(self.simple && e.advanced) && !(self.changed && !prefs::all().chosen(s)) && matters(s) && (q.is_empty() || found())
    }

    /// The cards of a section with something in them.
    fn groups(&self, section: usize) -> Vec<&'static str> {
        let q = self.query();
        let mut v: Vec<&'static str> = Vec::new();
        for s in ALL.iter().filter(|s| s.entry().section == section && self.fits(**s, &q)) {
            if v.last() != Some(&s.entry().group) {
                v.push(s.entry().group);
            }
        }
        v
    }

    /// How wide the control of a setting is.
    fn control(&self, u: &Ui, s: S) -> f32 {
        let text = |t: &str, size: f32| u.wide(Face::Regular, size, t) / u.k;
        match s.entry().kind {
            Kind::Toggle(_) => 40.0,
            Kind::Side(o, _) => o.iter().map(|o| text(o.1, BODY) + 2.0 * MD).sum::<f32>() + (o.len() - 1) as f32,
            Kind::Drop(..) | Kind::Boxes(_) | Kind::Palettes | Kind::Schemes | Kind::Shared => 190.0,
            Kind::Slider(.., unit) => 236.0 + if unit.is_empty() { 0.0 } else { 44.0 },
            Kind::Stepper(..) => 2.0 * CONTROL + (text(&said(s), BODY) + 33.0).max(63.0),
            Kind::Text(_) => 280.0,
            Kind::Folder | Kind::Picture => 280.0 + SM + CONTROL,
            Kind::Lane(_) => 0.0,
            Kind::Push(t) => text(t, BODY) + 2.0 * MD,
        }
    }

    /// The parts of the page, from the top.
    fn parts(&self, u: &Ui, wide: f32) -> (Vec<Placed>, f32) {
        let q = self.query();
        let mut v: Vec<Placed> = Vec::new();
        let searching = !q.is_empty();
        let mut y = if searching { 1.0 } else { 16.0 };
        let sections = if searching { 0..SECTIONS.len() } else { self.section..self.section + 1 };
        for section in sections {
            let groups = self.groups(section);
            if groups.is_empty() {
                continue;
            }
            if searching {
                v.push(Placed { part: Part::Title(section), y, high: 54.0 });
                y += 54.0;
            }
            for g in groups {
                let open = searching || self.open.contains(&(section, g));
                let card = v.len();
                v.push(Placed { part: Part::Card(section, g, !searching, open), y, high: 60.0 });
                if open {
                    let mut at = y + if searching { 44.0 } else { 54.0 };
                    let mut lanes = false;
                    for s in ALL.iter().filter(|s| s.entry().section == section && s.entry().group == g && self.fits(**s, &q)) {
                        if matches!(s.entry().kind, Kind::Lane(_)) {
                            if !lanes {
                                let most = LANES.iter().map(|l| prefs::list(*l).len()).max().unwrap_or(0) as f32;
                                let high = 58.0 + 84.0 + 37.0 * most;
                                v.push(Placed { part: Part::Lanes, y: at, high });
                                at += high + ROW;
                                lanes = true;
                            }
                            continue;
                        }
                        let mut room = wide - 2.0 * PADDING - self.control(u, *s) - SM;
                        // In a narrow window there is no room beside the text: they go below it.
                        let marks = if prefs::all().chosen(*s) { self.marks(u) + ROW } else { 0.0 };
                        let below = marks > 0.0 && room - marks < self.least(u, *s);
                        if !below {
                            room -= marks;
                        }
                        let about = u.f.wrap(Face::Regular, s.entry().about, crate::style::text(CAPTION) * u.k, room.max(120.0) * u.k, 9);
                        let high = 49.0 + match about.len() {
                            0 | 1 => 0.0,
                            n => 16.0 + 18.0 * (n - 2) as f32,
                        } + if below { CONTROL_SM + XS } else { 0.0 };
                        v.push(Placed { part: Part::Row(*s, about, below), y: at, high });
                        at += high + ROW;
                    }
                    v[card].high = at - ROW + PADDING - y;
                }
                y += v[card].high + ROW;
            }
            if searching {
                y += 28.0 - ROW;
            }
        }
        (v, y + ROW)
    }

    /// The badge and the button beside what was changed.
    fn marks(&self, u: &Ui) -> f32 {
        (u.wide(Face::Bold, CAPTION, "Override") + u.wide(Face::Regular, CAPTION, "Reset")) / u.k + 2.0 * XS + SM + 2.0 * SM
    }

    /// The least the name of a setting and what it says about itself can do with.
    fn least(&self, u: &Ui, s: S) -> f32 {
        let more = if s.entry().advanced { SM + u.wide(Face::Bold, CAPTION, "Advanced") / u.k + 2.0 * XS } else { 0.0 };
        (u.wide(Face::Bold, BODY, s.entry().label) / u.k + more).max(120.0)
    }

    fn lever(&mut self, u: &mut Ui, id: Id, on: bool) -> f32 {
        let n = self.levers.iter().position(|l| l.0 == id).unwrap_or_else(|| {
            self.levers.push((id, on, Move::default()));
            self.levers.len() - 1
        });
        let l = &mut self.levers[n];
        if l.1 != on {
            (l.1, l.2) = (on, Move::new(u.now, NORMAL));
        }
        let (t, more) = l.2.at(u.now);
        u.busy |= more;
        if on { t } else { 1.0 - t }
    }

    /// The setting is this now.
    fn set(&mut self, s: S, v: Value, last: bool) -> Go {
        if prefs::all().put(s, v) || last { Go::Settings(Ask::Changed([s].into(), last)) } else { Go::Stay }
    }

    fn reset(&mut self, all: Vec<S>) -> Go {
        for s in &all {
            prefs::all().put(*s, s.first());
        }
        self.typed = None;
        Go::Settings(Ask::Changed(all, true))
    }

    /// What was changed on this page.
    fn altered(&self) -> Vec<S> {
        ALL.iter().copied().filter(|s| s.entry().section == self.section && prefs::all().chosen(*s)).collect()
    }

    /// These are the choices asked for.
    pub fn offer(&mut self, s: S, title: &'static str, all: Vec<Choice>, now: f32) {
        self.picker = Some((Picks::Palette(s), Picker::new(title, all, &said_raw(s), now)));
    }

    /// The folder chosen in Windows' window.
    pub fn found(&mut self, s: S, path: &str) -> Go {
        self.typed = None;
        self.set(s, Value::Text(path.into()), true)
    }

    // ---- drawing ----

    fn draw_all(&mut self, u: &mut Ui, b: R) {
        (self.box_, self.k) = (b, u.k);
        self.places.clear();
        if self.seen == 0 {
            self.turn(self.section);
        }
        u.c.fill(b, 0.0, u.p.surface, 1.0);
        u.hit(r(b.x, b.y, b.w, u.s(60.0)), TOP);
        self.toolbar(u, &b);
        self.sidebar(u, &b);
        self.page(u, &b);
        if let Some((s, mut roll)) = self.drop.take() {
            self.lines(u, &b, s, &mut roll);
            self.drop = Some((s, roll));
        }
        if self.menu {
            u.hits.clear();
            u.hit(b, Id(AWAY, 0));
            u.menu(b.right() - u.s(196.0), b.y + u.s(52.0), 180.0, &b, MENU, &MORE_LINES.map(|l| l.0));
        }
        if let Some((_, p)) = &mut self.picker {
            u.hits.clear();
            u.hit(b, Id(AWAY, 0));
            p.draw(u, &b);
        }
        self.levers.retain(|l| l.2.at(u.now).1 || self.places.iter().any(|p| p.0 == l.0));
    }

    fn toolbar(&mut self, u: &mut Ui, b: &R) {
        let (edge, small) = (u.s(LG), u.s(CONTROL_SM));
        u.label(Face::Bold, TITLE, "Settings", b.x + edge, b.y + u.s(32.0), b.w, u.p.on_surface, 1.0);
        let mut x = b.right() - edge;
        if prefs::on(S::Crosses) {
            u.button(r(x - small, b.y + edge, small, small), Id(CLOSE, 0), Look::Default, Some(icons::CLOSE), BODY, "", false, true);
            x -= small + u.s(SM);
        }
        u.button(r(x - small, b.y + edge, small, small), Id(MORE, 0), Look::Ghost, Some(icons::MORE_VERTICAL), BODY, "", false, true);

        let lit = ((u.now - self.blink) / 530.0) as i32 % 2 == 0;
        let f = r(b.x + edge, b.y + u.s(60.0), u.s(320.0), u.s(CONTROL));
        self.places.push((Id(FIELD, 0), f));
        let cross = if self.field.text.is_empty() { 0.0 } else { small };
        u.entry(f, Id(FIELD, 0), &self.field, self.focus && self.picker.is_none(), lit, "Search settings…", BODY, 11.0, cross);
        if cross > 0.0 {
            u.button(r(f.right() - small - u.s(3.0), f.y + u.s(3.0), small, f.h - u.s(6.0)), Id(CLEAR, 0), Look::Ghost, Some(icons::CLOSE), BODY * 0.85, "", false, true);
        }
        let mut x = b.right() - edge;
        let cy = f.cy();
        if !self.altered().is_empty() && self.field.text.is_empty() {
            let t = if self.sure { "Confirm Reset" } else { "Reset Page" };
            let w = u.wide(Face::Regular, CAPTION, t) + 2.0 * u.s(SM);
            self.words(u, r(round(x - w), round(cy - small / 2.0), round(w), small), Id(PAGE, 0), if self.sure { Look::Danger } else { Look::Ghost }, t, SM, false);
            x = round(x - w) - u.s(MD);
        }
        for (kind, text, on) in [(CHANGED, "Overridden", self.changed), (ADVANCED, "Advanced", !self.simple)] {
            let i = Id(kind, 0);
            let t = self.lever(u, i, on);
            x -= u.s(40.0);
            self.places.push((i, r(x, cy, 0.0, 0.0)));
            u.toggle(x, cy, i, t, true);
            x -= u.s(MD);
            u.label_end(Face::Regular, BODY, text, x, cy, u.p.on_surface, 1.0);
            x -= round(u.wide(Face::Regular, BODY, text)) + u.s(MD);
        }
    }

    /// A button that is only a text, of a smaller size.
    #[allow(clippy::too_many_arguments)]
    fn words(&self, u: &mut Ui, b: R, id: Id, look: Look, text: &str, pad: f32, on: bool) {
        let s = u.skin(look, id, on, true);
        u.wear(b, u.rad(RADIUS_MD), &s, 1.0);
        u.label(Face::Regular, CAPTION, text, b.x + u.s(pad), b.cy(), b.w, s.ink, 1.0);
        u.hit(b, id);
    }

    fn sidebar(&mut self, u: &mut Ui, b: &R) {
        let v = r(b.x + u.s(16.0), b.y + u.s(110.0), u.s(200.0), b.h - u.s(110.0) - u.s(LG));
        let all = u.s(6.0) * 2.0 + SECTIONS.len() as f32 * u.s(34.0);
        let (down, more) = self.side.at(v, all, u.now);
        u.busy |= more;
        let old = u.c.clip;
        u.c.clip = old.both(&v);
        for (n, (_, icon, name)) in SECTIONS.iter().enumerate() {
            let q = r(b.x + u.s(22.0), v.y + u.s(6.0) + n as f32 * u.s(34.0) - down, u.s(177.0), u.s(CONTROL_SM));
            let i = Id(SIDE, n as u32);
            let s = u.skin(Look::Ghost, i, n == self.section && self.field.text.is_empty(), true);
            u.wear(q, u.rad(RADIUS_MD), &s, 1.0);
            u.icon(*icon, 18.0, b.x + u.s(40.0), q.cy(), s.ink, 1.0);
            u.label(Face::Bold, CAPTION, name, b.x + u.s(56.0), q.cy(), q.right() - b.x - u.s(60.0), s.ink, 1.0);
            u.hit(q, i);
        }
        u.c.clip = old;
        u.scrollbar(v, Id(SIDE_ROLL, 0), all, down);
        u.c.rule(r(b.x + u.s(228.0), v.y, u.s(BORDER).max(1.0), v.h), u.p.outline_variant, 1.0);
    }

    fn page(&mut self, u: &mut Ui, b: &R) {
        let left = b.x + u.s(LEFT);
        let wide = b.w / u.k - LEFT - RIGHT;
        let searching = !self.query().is_empty();
        let mut top = 118.0;
        if !searching {
            let (_, icon, name) = SECTIONS[self.section];
            u.icon(icon, HEADER, b.x + u.s(267.0), b.y + u.s(137.0), u.p.primary, 1.0);
            u.label(Face::Bold, HEADER, name, b.x + u.s(285.0), b.y + u.s(137.0), b.w, u.p.primary, 1.0);
            // The cards, to go to them at once: on as many lines as it takes.
            let (mut x, mut y) = (left, b.y + u.s(168.0));
            for (n, g) in self.groups(self.section).iter().enumerate() {
                let w = round(u.wide(Face::Regular, CAPTION, g)) + 2.0 * u.s(MD);
                if x + w > left + u.s(wide) && x > left {
                    (x, y) = (left, y + u.s(CONTROL + XS));
                }
                self.words(u, r(x, y, w, u.s(CONTROL)), Id(PILL, n as u32), Look::Default, g, MD, self.open.contains(&(self.section, *g)));
                x += w + u.s(XS);
            }
            top = (y - b.y) / u.k + CONTROL + LG;
        }
        let v = r(left - u.s(XS), b.y + round(top * u.k), b.w - u.s(LEFT - XS) - u.s(LG), b.h - round(top * u.k) - u.s(LG));
        let (parts, all) = self.parts(u, wide);
        if let Some(g) = self.aim.take()
            && let Some(p) = parts.iter().find(|p| matches!(p.part, Part::Card(_, n, ..) if n == g))
        {
            (self.body.reach, self.body.room) = ((all * u.k - v.h).max(0.0), v);
            self.body.to((p.y - 16.0) * u.k, u.now);
        }
        let (down, more) = self.body.at(v, all * u.k, u.now);
        u.busy |= more;
        let old = u.c.clip;
        u.c.clip = old.both(&v);
        if parts.is_empty() {
            let (title, why) = if searching { ("No settings found", "Try a different setting name or config key.") } else { ("Nothing here", "No setting of this page was changed") };
            u.nothing(left, v.y + u.s(LG), u.s(wide), title, why);
        }
        for p in &parts {
            let q = r(left, v.y + round(p.y * u.k) - down, u.s(wide), round((p.y + p.high) * u.k) - round(p.y * u.k));
            if q.bottom() < v.y || q.y > v.bottom() {
                continue;
            }
            match &p.part {
                Part::Title(n) => {
                    u.icon(SECTIONS[*n].1, HEADER, q.x + u.s(10.0), q.y + u.s(30.0), u.p.primary, 1.0);
                    u.label(Face::Bold, HEADER, SECTIONS[*n].2, q.x + u.s(28.0), q.y + u.s(30.0), q.w, u.p.primary, 1.0);
                }
                Part::Card(section, name, folds, open) => {
                    let (rad, line) = (u.rad(RADIUS_XL), u.s(BORDER).max(1.0));
                    u.c.fill(q, rad, u.p.surface_container, 0.45);
                    if prefs::on(S::CardBorders) {
                        u.c.border(q, rad, line, u.p.outline_variant, 1.0);
                    }
                    let cy = q.y + u.s(if *folds { 30.0 } else { 26.0 });
                    let i = Id(HEAD, self.groups(*section).iter().position(|g| g == name).unwrap_or(0) as u32);
                    let ink = if *folds && u.hot == Some(i) { u.p.primary } else { u.p.on_surface };
                    u.label(Face::Bold, TITLE, name, q.x + u.s(PADDING), cy, q.w, ink, 1.0);
                    if *folds {
                        u.icon(if *open { icons::CHEVRON_UP } else { icons::CHEVRON_DOWN }, BODY, q.right() - u.s(21.0), cy, ink, 1.0);
                        u.hit(r(q.x, q.y, q.w, u.s(if *open { 52.0 } else { 60.0 })), i);
                    }
                }
                Part::Row(s, about, below) => self.row(u, &q, *s, about, *below),
                Part::Lanes => self.lanes(u, &q),
            }
        }
        u.c.clip = old;
        u.scrollbar(r(v.x, v.y, v.w, v.h - u.s(SM)), Id(ROLL, 0), all * u.k, down);
        if let Some(c) = self.carry.filter(|c| c.now != c.at) {
            self.carried(u, &c);
        }
    }

    fn badge(&self, u: &mut Ui, x: f32, cy: f32, text: &str, fill: u32, alpha: f32, ink: u32) -> f32 {
        let w = round(u.wide(Face::Bold, CAPTION, text)) + 2.0 * u.s(XS);
        u.c.fill(r(x, round(cy - u.s(10.0)), w, u.s(20.0)), u.rad(RADIUS_SM), fill, alpha);
        u.label(Face::Bold, CAPTION, text, x + u.s(XS), cy, w, ink, 1.0);
        w
    }

    fn row(&mut self, u: &mut Ui, q: &R, s: S, about: &[String], below: bool) {
        let e = s.entry();
        let pad = u.s(PADDING);
        let x = q.x + pad;
        let y = |v: f32| q.y + round(v * u.k);
        let (first, next, label) = (y(if about.len() > 1 { 36.0 } else { 36.5 }), 18.0 * u.k, y(12.5));
        let w = u.label(Face::Bold, BODY, e.label, x, label, q.w, u.p.on_surface, 1.0);
        if e.advanced {
            self.badge(u, round(x + w) + u.s(SM), label, "Advanced", u.p.surface_container, 1.0, u.p.on_surface);
        }
        for (n, l) in about.iter().enumerate() {
            u.label(Face::Regular, CAPTION, l, x, first + round(n as f32 * next), q.w, u.p.on_surface_variant, 1.0);
        }
        let end = q.right() - pad;
        let wide = round(self.control(u, s) * u.k);
        let b = r(end - wide, q.y, wide, q.h);
        if prefs::all().chosen(s) {
            let t = round(u.wide(Face::Regular, CAPTION, "Reset")) + 2.0 * u.s(SM);
            let w = round(u.wide(Face::Bold, CAPTION, "Override")) + 2.0 * u.s(XS);
            let (at, cy) = if below { (x + w + u.s(SM), q.bottom() - u.s(CONTROL_SM) / 2.0) } else { (b.x - u.s(SM) - t, b.cy()) };
            self.words(u, r(at, round(cy - u.s(CONTROL_SM) / 2.0), t, u.s(CONTROL_SM)), id(RESET, s), Look::Ghost, "Reset", SM, false);
            self.badge(u, at - u.s(SM) - w, cy, "Override", u.p.primary, 0.25, u.p.primary);
        }
        self.controls(u, &b, s);
    }

    fn controls(&mut self, u: &mut Ui, b: &R, s: S) {
        let high = u.s(CONTROL);
        let line = r(b.x, round(b.cy() - high / 2.0), b.w, high);
        match s.entry().kind {
            Kind::Toggle(_) => {
                let i = id(TOGGLE, s);
                let t = self.lever(u, i, prefs::on(s));
                self.places.push((i, *b));
                u.toggle(b.x, b.cy(), i, t, true);
            }
            Kind::Side(o, _) => self.sides(u, &line, s, o),
            Kind::Drop(..) | Kind::Boxes(_) => {
                self.places.push((id(DROP, s), line));
                u.drop(line, id(DROP, s), &said(s), BODY, MD, self.drop.as_ref().is_some_and(|d| d.0 == s));
            }
            Kind::Palettes | Kind::Schemes | Kind::Shared => {
                u.button(line, id(DROP, s), Look::Default, None, BODY, "", false, true);
                let ink = u.skin(Look::Default, id(DROP, s), false, true).ink;
                u.label(Face::Regular, BODY, &said(s), line.x + u.s(MD), line.cy(), line.w - 2.0 * u.s(MD), ink, 1.0);
            }
            Kind::Slider(from, to, _, _, unit) => {
                let rail = r(b.x, round(b.cy() - u.s(18.0) / 2.0), u.s(176.0), u.s(18.0));
                self.places.push((id(RAIL, s), rail));
                // `slider` keeps two pixels at each end.
                let q = r(rail.x - 2.0 * u.k, rail.y, rail.w + 4.0 * u.k, rail.h);
                u.slider(q, id(RAIL, s), (prefs::num(s) - from) / (to - from), 8.0, 18.0, true);
                let q = r(b.x + u.s(186.0), round(b.cy() - u.s(CONTROL_SM) / 2.0), u.s(50.0), u.s(CONTROL_SM));
                self.entry(u, q, s, CAPTION, 7.0);
                if !unit.is_empty() {
                    u.label(Face::Regular, CAPTION, unit, q.right() + u.s(SM), b.cy(), u.s(40.0), u.p.on_surface, 1.0);
                }
            }
            Kind::Stepper(..) => self.stepper(u, &line, s),
            Kind::Text(_) => self.entry(u, line, s, BODY, 11.0),
            Kind::Folder | Kind::Picture => {
                self.entry(u, r(line.x, line.y, u.s(280.0), high), s, BODY, 11.0);
                u.button(r(line.right() - high, line.y, high, high), id(FOLDER, s), Look::Default, Some(icons::FOLDER_OPEN), TITLE, "", false, true);
            }
            Kind::Push(t) => u.button(line, id(PUSH, s), Look::Default, None, BODY, t, false, true),
            Kind::Lane(_) => {}
        }
    }

    /// Choices side by side, each as wide as its text.
    fn sides(&self, u: &mut Ui, b: &R, s: S, o: &[(&str, &str)]) {
        let (rad, thin) = (u.rad(RADIUS_MD), u.s(BORDER).max(1.0));
        u.c.fill(*b, rad, u.p.surface_container, 1.0);
        let (mut at, on) = (b.x, prefs::pick(s));
        let mut sum = 0.0;
        for (n, (_, t)) in o.iter().enumerate() {
            sum += u.wide(Face::Regular, BODY, t) + 2.0 * MD * u.k;
            let end = if n + 1 == o.len() { b.right() } else { b.x + round(sum) + n as f32 * thin };
            let (q, i) = (r(at, b.y, end - at, b.h), Id(PART, (s as u32) << 8 | n as u32));
            let (fill, ink) = match (n == on, u.hot == Some(i)) {
                (true, _) => (Some(u.p.primary), u.p.on_primary),
                (_, true) => (Some(u.p.hover), u.p.on_hover),
                _ => (None, u.p.on_surface),
            };
            if let Some(c) = fill {
                let (l, e) = (if n == 0 { rad } else { 0.0 }, if n + 1 == o.len() { rad } else { 0.0 });
                u.c.corners(q, [l, e, e, l], c, 1.0);
            }
            u.centred(Face::Regular, BODY, t, q.cx(), q.cy(), q.w, ink, 1.0);
            u.hit(q, i);
            at = end + thin;
            if n + 1 < o.len() {
                u.c.rule(r(end, b.y, thin, b.h), u.p.outline_variant, 1.0);
            }
        }
    }

    fn stepper(&mut self, u: &mut Ui, b: &R, s: S) {
        let (rad, thin, side) = (u.rad(RADIUS_MD), u.s(BORDER).max(1.0), b.h);
        let Kind::Stepper(from, to, ..) = s.entry().kind else { return };
        let v = prefs::num(s);
        u.c.fill(*b, rad, u.p.surface_container, 1.0);
        for (x, i, g, can) in [(b.x, id(LESS, s), icons::MINUS, v > from), (b.right() - side, id(PLUS, s), icons::PLUS, v < to)] {
            let q = r(x, b.y, side, b.h);
            let lit = can && u.hot == Some(i);
            if lit {
                let (l, e) = if x == b.x { (rad, 0.0) } else { (0.0, rad) };
                u.c.corners(q, [l, e, e, l], u.p.hover, 1.0);
            }
            u.icon(g, BODY, q.cx(), q.cy(), if lit { u.p.on_hover } else { u.p.on_surface }, if can { 1.0 } else { DISABLED });
            u.hit(q, i);
        }
        let q = r(b.x + side, b.y, b.w - 2.0 * side, b.h);
        self.places.push((id(TYPED, s), q));
        match &self.typed {
            Some((t, f)) if *t == s => {
                let lit = ((u.now - self.blink) / 530.0) as i32 % 2 == 0;
                u.typed(q, id(TYPED, s), f, lit, "", BODY, 8.0);
            }
            _ => {
                u.centred(Face::Regular, BODY, &said(s), q.cx(), q.cy() + 1.0, q.w, u.p.on_surface, 1.0);
                u.hit(q, id(TYPED, s));
            }
        }
        u.c.rule(r(q.x, b.y, thin, b.h), u.p.outline_variant, 1.0);
        u.c.rule(r(q.right() - thin, b.y, thin, b.h), u.p.outline_variant, 1.0);
    }

    /// Where a value is written, and can be typed.
    fn entry(&mut self, u: &mut Ui, b: R, s: S, size: f32, pad: f32) {
        self.places.push((id(TYPED, s), b));
        let lit = ((u.now - self.blink) / 530.0) as i32 % 2 == 0;
        let hint = match s.entry().kind {
            Kind::Text(t) => t,
            Kind::Folder => "Pictures",
            Kind::Picture => "Windows account picture",
            _ => "",
        };
        match &self.typed {
            Some((t, f)) if *t == s => u.entry(b, id(TYPED, s), f, true, lit, hint, size, pad, 0.0),
            _ => {
                let f = Field { text: said(s), ..Field::default() };
                u.entry(b, id(TYPED, s), &f, false, false, hint, size, pad, 0.0);
            }
        }
    }

    /// The list that is open.
    fn lines(&mut self, u: &mut Ui, b: &R, s: S, roll: &mut Roll) {
        let (Kind::Drop(o, _) | Kind::Boxes(o), Some(at)) = (s.entry().kind, self.place(id(DROP, s))) else { return };
        let ticked = |n: usize| match s.entry().kind {
            Kind::Boxes(_) => !prefs::list(s).iter().any(|x| x == o[n].0),
            _ => n == prefs::pick(s),
        };
        u.hits.clear();
        u.hit(*b, Id(AWAY, 0));
        let k = BODY / CAPTION;
        let (pad, h, most) = (6.0 * k * u.k, CONTROL_SM * k * u.k, 6.0);
        let all = 2.0 * pad + h * o.len() as f32;
        let high = round(all.min(2.0 * pad + h * most));
        let below = at.bottom() + u.s(XS);
        let y = if below + high <= b.bottom() { below } else { (at.y - u.s(XS) - high).max(b.y) };
        let q = r(at.x, round(y), at.w, high);
        u.popup(q, u.rad(RADIUS_LG), u.p.surface_container);
        u.hit(q, Id(LINE, u32::MAX));
        let v = r(q.x + 1.0, q.y + pad, q.w - 2.0, q.h - 2.0 * pad);
        let (down, more) = roll.at(v, all - 2.0 * pad, u.now);
        u.busy |= more;
        let old = u.c.clip;
        u.c.clip = old.both(&v);
        for (n, (_, t)) in o.iter().enumerate() {
            let (y0, y1) = (round(v.y + n as f32 * h) - down, round(v.y + (n + 1) as f32 * h) - down);
            let (line, i) = (r(round(q.x + pad), y0, round(q.w - 2.0 * pad), y1 - y0), Id(LINE, n as u32));
            let mut ink = u.p.on_surface;
            if u.hot == Some(i) {
                u.c.fill(line, u.rad(RADIUS_MD), u.p.hover, 1.0);
                ink = u.p.on_hover;
            }
            let x = q.x + pad + SM * k * u.k;
            if ticked(n) {
                u.icon(icons::CHECK, (CAPTION - 1.0) * k, x + 6.0 * k * u.k, line.cy(), ink, 1.0);
            }
            u.label(Face::Regular, BODY, t, x + (CAPTION - 1.0 + XS) * k * u.k, line.cy(), line.w, ink, 1.0);
            u.hit(line, i);
        }
        u.c.clip = old;
        u.scrollbar(v, Id(LINES_ROLL, 0), all - 2.0 * pad, down);
    }

    // ---- the parts of the bar ----

    fn lane(&self, u: &Ui, q: &R, n: usize) -> R {
        let (x, w, gap) = (q.x + u.s(PADDING), q.w - 2.0 * u.s(PADDING), u.s(SM));
        let one = (w - 2.0 * gap) / 3.0;
        let from = round(x + n as f32 * (one + gap));
        r(from, q.y + u.s(58.0), round(x + n as f32 * (one + gap) + one) - from, q.h - u.s(58.0))
    }

    fn lanes(&mut self, u: &mut Ui, q: &R) {
        let x = q.x + u.s(PADDING);
        u.label(Face::Regular, BODY, "Bar Widgets", x, q.y + u.s(13.5), q.w, u.p.on_surface, 1.0);
        u.label(Face::Regular, CAPTION, S::Start.entry().about, x, q.y + u.s(41.5), q.w, u.p.on_surface_variant, 1.0);
        let aim = self.carry.filter(|c| c.now != c.at).and_then(|c| self.aimed(c.now));
        for (n, s) in LANES.iter().enumerate() {
            let b = self.lane(u, q, n);
            self.places.push((id(WIDGET, *s), b));
            u.c.fill(b, u.rad(RADIUS_MD), u.p.surface_container, 0.2);
            if prefs::on(S::CardBorders) {
                u.c.border(b, u.rad(RADIUS_MD), u.s(BORDER).max(1.0), u.p.outline_variant, 1.0);
            }
            let cy = b.y + u.s(24.0);
            let w = u.label(Face::Bold, BODY, s.entry().label, b.x + u.s(SM), cy, b.w, u.p.on_surface, 1.0);
            if prefs::all().chosen(*s) {
                self.badge(u, round(b.x + u.s(SM) + w) + u.s(XS), cy, "Override", u.p.primary, 0.25, u.p.primary);
                let t = round(u.wide(Face::Regular, CAPTION, "Reset")) + 2.0 * u.s(SM);
                self.words(u, r(b.right() - u.s(SM) - t, round(cy - u.s(CONTROL_SM) / 2.0), t, u.s(CONTROL_SM)), id(RESET, *s), Look::Ghost, "Reset", SM, false);
            }
            let list = prefs::list(*s);
            let (edge, head, step, high) = (u.s(SM), u.s(44.0), u.s(37.0), u.s(33.0));
            let row = |i: usize| r(b.x + edge, b.y + head + i as f32 * step, b.w - 2.0 * edge, high);
            for (i, name) in list.iter().enumerate() {
                let (line, me) = (row(i), Id(WIDGET, (n as u32) << 8 | i as u32));
                let away = self.carry.is_some_and(|c| c.from == (n, i) && c.now != c.at);
                self.item(u, &line, name, me, if away { 0.35 } else { 1.0 });
                let side = u.s(28.0);
                u.button(r(line.right() - side - u.s(3.0), line.y + u.s(2.0), side, line.h - 2.0 * u.s(2.0)), Id(AWAY_WITH, me.1), Look::Ghost, Some(icons::CLOSE), CAPTION, "", false, true);
            }
            if let Some((lane, i)) = aim
                && lane == n
            {
                let line = row(i);
                u.c.fill(r(line.x, line.y - u.s(3.0), line.w, u.s(2.0)), u.s(1.0), u.p.primary, 1.0);
            }
            let line = row(list.len());
            let i = Id(ADD, n as u32);
            let s = u.skin(Look::Ghost, i, false, true);
            u.wear(line, u.rad(RADIUS_MD), &s, 1.0);
            let w = u.wide(Face::Regular, CAPTION, "Add Widget") + u.s(16.0);
            let x = line.cx() - w / 2.0;
            u.icon(icons::PLUS, CAPTION, x + u.s(5.0), line.cy(), s.ink, 1.0);
            u.label(Face::Regular, CAPTION, "Add Widget", x + u.s(16.0), line.cy(), w, s.ink, 1.0);
            u.hit(line, i);
        }
    }

    fn item(&self, u: &mut Ui, line: &R, name: &str, me: Id, alpha: f32) {
        let (icon, name, known) = widget(name);
        let near = u.hot == Some(me);
        u.c.fill(*line, u.rad(RADIUS_SM), u.p.surface, alpha);
        if near {
            u.c.border(*line, u.rad(RADIUS_SM), u.s(BORDER).max(1.0), u.p.outline_variant, 1.0);
        }
        u.icon(icons::MENU_2, BODY, line.x + u.s(17.0), line.cy(), u.p.on_surface, alpha);
        u.icon(icon, CAPTION, line.x + u.s(39.0), line.cy(), if known { u.p.primary } else { u.p.secondary }, alpha);
        u.label(Face::Bold, CAPTION, name, line.x + u.s(48.0), line.cy(), line.w - u.s(82.0), if known { u.p.on_surface } else { u.p.on_surface_variant }, alpha);
        u.hit(*line, me);
    }

    fn carried(&self, u: &mut Ui, c: &Carry) {
        let Some(name) = prefs::list(LANES[c.from.0]).get(c.from.1) else { return };
        let (w, h) = (u.s(209.0), u.s(33.0));
        let b = r(round(c.now.0 - u.s(17.0)), round(c.now.1 - h / 2.0), w, h);
        u.popup(b, u.rad(RADIUS_SM), u.p.surface);
        self.item(u, &b, name, Id(0, 0), 1.0);
        u.hits.pop();
    }

    /// The part of the bar and the place in it at this point.
    fn aimed(&self, (x, y): (f32, f32)) -> Option<(usize, usize)> {
        let s = |v: f32| round(v * self.k);
        LANES.iter().enumerate().find_map(|(n, l)| {
            let b = self.place(id(WIDGET, *l)).filter(|b| b.has(x, y.clamp(b.y, b.bottom() - 1.0)))?;
            let i = round((y - b.y - s(44.0)) / s(37.0)).max(0.0) as usize;
            Some((n, i.min(prefs::list(*l).len())))
        })
    }

    fn drop_widget(&mut self, c: Carry) -> Go {
        let Some((to, at)) = self.aimed(c.now) else { return Go::Draw };
        let (from, i) = c.from;
        let mut lists = LANES.map(|l| prefs::list(l).to_vec());
        if i >= lists[from].len() {
            return Go::Draw;
        }
        let name = lists[from].remove(i);
        let at = if from == to && at > i { at - 1 } else { at };
        lists[to].insert(at.min(lists[to].len()), name);
        let mut all = Vec::new();
        for (l, v) in LANES.iter().zip(lists) {
            if prefs::all().put(*l, Value::List(v)) {
                all.push(*l);
            }
        }
        if all.is_empty() { Go::Draw } else { Go::Settings(Ask::Changed(all, true)) }
    }

    // ---- what the user does ----

    fn place(&self, i: Id) -> Option<R> {
        self.places.iter().find(|p| p.0 == i).map(|p| p.1)
    }

    /// What was typed is the value, if it is one.
    fn commit(&mut self) -> Go {
        let Some((s, f)) = self.typed.take() else { return Go::Draw };
        match s.entry().kind {
            Kind::Slider(..) | Kind::Stepper(..) => {
                let t: String = f.text.chars().map(|c| if c == ',' { '.' } else { c }).filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect();
                match t.parse::<f32>() {
                    Ok(v) => self.set(s, Value::Num(v), true),
                    _ => Go::Draw,
                }
            }
            _ => self.set(s, Value::Text(f.text.trim().into()), true),
        }
    }

    fn begin(&mut self, s: S, a: &At) {
        let mut f = Field::default();
        f.set(match s.entry().kind {
            Kind::Stepper(_, _, step, ..) => number(prefs::num(s), step),
            _ => said(s),
        }.as_str());
        if !matches!(s.entry().kind, Kind::Text(_) | Kind::Folder | Kind::Picture) {
            f.anchor = 0;
        } else if let Some(b) = self.place(id(TYPED, s)) {
            f.caret = caret_in(a.f, self.k, &b, &f, a.x, BODY, 11.0);
            f.anchor = f.caret;
        }
        (self.typed, self.focus, self.blink) = (Some((s, f)), false, a.now);
    }

    fn slide(&mut self, s: S, x: f32, last: bool) -> Go {
        let (Some(b), Kind::Slider(from, to, step, ..)) = (self.place(id(RAIL, s)), s.entry().kind) else { return Go::Stay };
        let t = ((x - b.x) / b.w).clamp(0.0, 1.0);
        // On whole steps from the start, so that 0.05 and 0.5 are what they say.
        let v = from + round((to - from) * t / step) * step;
        self.set(s, Value::Num(v), last)
    }

    fn step(&mut self, s: S, by: f32) -> Go {
        let Kind::Stepper(_, _, step, ..) = s.entry().kind else { return Go::Stay };
        self.set(s, Value::Num(prefs::num(s) + by * step), false)
    }

    fn picked(&mut self, p: Pick) -> Go {
        match p {
            Pick::Stay => Go::Stay,
            Pick::Draw => Go::Draw,
            Pick::Copy(t) => Go::Copy(t),
            Pick::Close => {
                self.picker = None;
                Go::Draw
            }
            Pick::Chosen(v) => match self.picker.as_ref().map(|p| p.0) {
                // It stays open, to try one after the other.
                Some(Picks::Palette(s)) => self.set(s, Value::Text(v), true),
                Some(Picks::Widget(n)) => {
                    self.picker = None;
                    let mut l = prefs::list(LANES[n]).to_vec();
                    l.push(v);
                    self.set(LANES[n], Value::List(l), true)
                }
                None => Go::Stay,
            },
        }
    }
}

/// The value itself of what is chosen by name.
fn said_raw(s: S) -> String {
    if let Value::Text(t) = prefs::all().get(s) { t.clone() } else { String::new() }
}

impl Panel for Settings {
    fn size(&self) -> (f32, f32) {
        (WIDE, TALL)
    }

    /// `context`: the section to show.
    fn open(&mut self, context: &str, now: f32) {
        (self.drop, self.menu, self.picker, self.typed, self.carry, self.sure) = (None, false, None, None, None, false);
        (self.focus, self.blink, self.levers) = (false, now, Vec::new());
        self.field.set("");
        // The time starts again: nothing is on its way.
        for r in [&mut self.side, &mut self.body] {
            (r.from, r.run) = (r.down, Move::default());
        }
        self.go(context);
    }

    fn draw(&mut self, u: &mut Ui, b: R, _: &mut dyn Pictures) {
        self.draw_all(u, b);
    }

    fn blinks(&self) -> bool {
        self.focus || self.typed.is_some() || self.picker.is_some()
    }

    fn key(&mut self, k: Key, m: Mods, now: f32) -> Go {
        self.blink = now;
        if let Some((_, p)) = &mut self.picker {
            let field = p.field();
            return match k {
                Key::Char('c') if m.ctrl && !m.alt => Go::Copy(field.selected().into()),
                Key::Char('v') if m.ctrl && !m.alt => Go::Paste,
                _ => {
                    let g = p.key(k, m, now);
                    self.picked(g)
                }
            };
        }
        if k == Key::Escape {
            if self.drop.take().is_some() || core::mem::take(&mut self.menu) || self.typed.take().is_some() || self.carry.take().is_some() {
                return Go::Draw;
            }
            if self.field.text.is_empty() {
                return Go::Close;
            }
            self.field.set("");
            self.body = Roll::default();
            return Go::Draw;
        }
        if matches!(k, Key::Char('f')) && m.ctrl && !m.alt {
            let end = self.field.text.len();
            (self.focus, self.field.anchor, self.field.caret) = (true, 0, end);
            self.typed = None;
            return Go::Draw;
        }
        if let Some((s, _)) = self.typed {
            let step = matches!(s.entry().kind, Kind::Stepper(..));
            match k {
                Key::Enter | Key::Tab => return self.commit(),
                Key::Up | Key::Down if step => {
                    let g = self.commit();
                    let by = self.step(s, if k == Key::Up { 1.0 } else { -1.0 });
                    return if by == Go::Stay { g } else { by };
                }
                _ => {}
            }
        }
        let room = self.body.room.h;
        let field = match &mut self.typed {
            Some((_, f)) => Some(f),
            // Whatever is typed is looked for.
            None if self.focus || matches!(k, Key::Char(c) if !m.ctrl && !m.alt && c > ' ') => Some(&mut self.field),
            None => None,
        };
        if let Some(f) = field {
            match k {
                Key::Char('c' | 'x') if m.ctrl && !m.alt => {
                    let t = String::from(f.selected());
                    if k == Key::Char('x') {
                        f.insert("");
                    }
                    return if t.is_empty() { Go::Stay } else { Go::Copy(t) };
                }
                Key::Char('v') if m.ctrl && !m.alt => return Go::Paste,
                _ => {}
            }
            if let Some(other) = f.key(k, m) {
                if self.typed.is_none() {
                    self.focus = true;
                    if other {
                        self.body = Roll::default();
                    }
                }
                return Go::Draw;
            }
        }
        let by = match k {
            Key::PageUp => -room * 0.9,
            Key::PageDown => room * 0.9,
            Key::Up => -60.0 * self.k,
            Key::Down => 60.0 * self.k,
            Key::Home => -1e6,
            Key::End => 1e6,
            _ => return Go::Stay,
        };
        if self.body.to(self.body.down + by, now) { Go::Draw } else { Go::Stay }
    }

    fn paste(&mut self, t: &str, now: f32) {
        self.blink = now;
        if let Some((_, p)) = &mut self.picker {
            p.field().insert(t);
            return p.typed(now);
        }
        match &mut self.typed {
            Some((_, f)) => f.insert(t),
            None => {
                self.field.insert(t);
                (self.focus, self.body) = (true, Roll::default());
            }
        }
    }

    fn press(&mut self, a: &At) -> Go {
        if let Some((_, p)) = &mut self.picker {
            let g = p.press(a);
            return self.picked(g);
        }
        // A click elsewhere is enough to have what was typed.
        let typing = self.typed.as_ref().map(|t| id(TYPED, t.0));
        let mut done = Go::Draw;
        if typing.is_some() && a.id != typing {
            done = self.commit();
        }
        if a.id != Some(Id(PAGE, 0)) {
            self.sure = false;
        }
        self.focus = a.id == Some(Id(FIELD, 0));
        self.blink = a.now;
        match a.id {
            Some(Id(SIDE_ROLL, _)) => self.side.drag(a.y),
            Some(Id(ROLL, _)) => self.body.drag(a.y),
            Some(Id(LINES_ROLL, _)) => {
                if let Some((_, r)) = &mut self.drop {
                    r.drag(a.y);
                }
            }
            Some(Id(FIELD, _)) => {
                if let Some(b) = self.place(Id(FIELD, 0)) {
                    self.field.caret = caret_in(a.f, self.k, &b, &self.field, a.x, BODY, 11.0);
                    self.field.anchor = self.field.caret;
                }
            }
            Some(Id(RAIL, n)) => return self.slide(of(n), a.x, false),
            Some(Id(TYPED, n)) if typing != a.id => self.begin(of(n), a),
            Some(Id(TYPED, n)) => {
                let (b, stepper) = (self.place(id(TYPED, of(n))), !matches!(of(n).entry().kind, Kind::Text(_) | Kind::Folder | Kind::Picture));
                if let (Some(b), Some((_, f)), false) = (b, &mut self.typed, stepper) {
                    f.caret = caret_in(a.f, self.k, &b, f, a.x, BODY, 11.0);
                    f.anchor = f.caret;
                }
            }
            Some(Id(WIDGET, n)) if n != u32::MAX => self.carry = Some(Carry { from: ((n >> 8) as usize, (n & 0xFF) as usize), at: (a.x, a.y), now: (a.x, a.y) }),
            _ => {}
        }
        done
    }

    fn moved(&mut self, a: &At) -> Go {
        if let Some((_, p)) = &mut self.picker {
            let g = p.moved(a);
            return self.picked(g);
        }
        match a.held {
            Some(Id(SIDE_ROLL, _)) => self.side.drag(a.y),
            Some(Id(ROLL, _)) => self.body.drag(a.y),
            Some(Id(LINES_ROLL, _)) => {
                if let Some((_, r)) = &mut self.drop {
                    r.drag(a.y);
                }
            }
            Some(Id(RAIL, n)) => return self.slide(of(n), a.x, false),
            Some(Id(FIELD, _)) => {
                if let Some(b) = self.place(Id(FIELD, 0)) {
                    self.field.caret = caret_in(a.f, self.k, &b, &self.field, a.x, BODY, 11.0);
                }
            }
            Some(Id(WIDGET, _)) => {
                let Some(c) = &mut self.carry else { return Go::Stay };
                // A hand that shakes carries nothing.
                if c.now == c.at && hypot(a.x - c.at.0, a.y - c.at.1) < 5.0 * self.k {
                    return Go::Stay;
                }
                c.now = (a.x, a.y);
                // Near an end of the page, it follows.
                let (v, step) = (self.body.room, 12.0 * self.k);
                if a.y < v.y + 30.0 * self.k {
                    self.body.to(self.body.down - step, a.now);
                } else if a.y > v.bottom() - 30.0 * self.k {
                    self.body.to(self.body.down + step, a.now);
                }
            }
            _ => return Go::Stay,
        }
        Go::Draw
    }

    fn click(&mut self, a: &At, right: bool) -> Go {
        if right {
            return Go::Stay;
        }
        if let Some((_, p)) = &mut self.picker {
            let g = if a.id == Some(Id(AWAY, 0)) { Pick::Close } else { p.click(a) };
            return self.picked(g);
        }
        if let Some(c) = self.carry.take().filter(|c| c.now != c.at) {
            return self.drop_widget(c);
        }
        let Some(Id(kind, n)) = a.id else {
            // Let go beside the rail: that is the last word.
            return match a.held {
                Some(Id(RAIL, n)) => self.set(of(n), Value::None, true),
                _ => Go::Stay,
            };
        };
        match kind {
            CLOSE => return Go::Close,
            MORE => self.menu = true,
            MENU | LINE if n == u32::MAX => return Go::Stay,
            MENU => {
                self.menu = false;
                return Go::Settings(Ask::Push(MORE_LINES[n as usize].1));
            }
            AWAY => (self.menu, self.drop) = (false, None),
            CLEAR => {
                self.field.set("");
                (self.focus, self.body) = (true, Roll::default());
            }
            ADVANCED => self.simple = !self.simple,
            CHANGED => (self.changed, self.body) = (!self.changed, Roll::default()),
            PAGE if self.sure => {
                self.sure = false;
                let all = self.altered();
                return self.reset(all);
            }
            PAGE => self.sure = true,
            SIDE => self.turn(n as usize),
            PILL | HEAD => {
                let Some(g) = self.groups(self.section).get(n as usize).copied() else { return Go::Stay };
                let it = (self.section, g);
                if self.open.contains(&it) {
                    self.open.retain(|o| *o != it);
                } else {
                    self.open.push(it);
                    self.aim = (kind == PILL).then_some(g);
                }
            }
            TOGGLE => return self.set(of(n), Value::On(!prefs::on(of(n))), true),
            PART => return self.set(of(n >> 8), Value::Pick((n & 0xFF) as usize), true),
            DROP if !matches!(of(n).entry().kind, Kind::Drop(..) | Kind::Boxes(_)) => return Go::Settings(Ask::Palettes(of(n))),
            DROP => self.drop = Some((of(n), Roll::default())),
            // Several may be wanted: the list stays open.
            LINE if let Some((s, Kind::Boxes(o))) = self.drop.as_ref().map(|d| (d.0, d.0.entry().kind)) => {
                let mut l = prefs::list(s).to_vec();
                let name = o[n as usize].0;
                if l.iter().any(|x| x == name) { l.retain(|x| x != name) } else { l.push(name.into()) }
                return self.set(s, Value::List(l), true);
            }
            LINE => {
                let Some((s, _)) = self.drop.take() else { return Go::Stay };
                return self.set(s, Value::Pick(n as usize), true);
            }
            RAIL => return self.slide(of(n), a.x, true),
            LESS | PLUS => return self.step(of(n), if kind == PLUS { 1.0 } else { -1.0 }),
            RESET => return self.reset([of(n)].into()),
            FOLDER => return Go::Settings(Ask::Browse(of(n))),
            PUSH => return Go::Settings(Ask::Push(of(n))),
            AWAY_WITH => {
                let (lane, i) = ((n >> 8) as usize, (n & 0xFF) as usize);
                let mut l = prefs::list(LANES[lane]).to_vec();
                if i < l.len() {
                    l.remove(i);
                }
                return self.set(LANES[lane], Value::List(l), true);
            }
            ADD => {
                let all = WIDGETS.iter().map(|w| Choice { value: w.0.into(), label: w.2.into(), about: w.0.into(), icon: w.1, ..Choice::default() }).collect();
                let title = ["Add Widget to Start", "Add Widget to Center", "Add Widget to End"][n as usize];
                self.picker = Some((Picks::Widget(n as usize), Picker::new(title, all, "", a.now)));
            }
            _ => return Go::Stay,
        }
        Go::Draw
    }

    fn wheel(&mut self, a: &At, up: f32) -> Go {
        if let Some((_, p)) = &mut self.picker {
            let g = p.wheel(a, up);
            return self.picked(g);
        }
        let moved = match &mut self.drop {
            Some((_, r)) => r.wheel(up, a.now),
            None if self.side.room.has(a.x, a.y) => self.side.wheel(up, a.now),
            None => self.body.wheel(up, a.now),
        };
        if moved { Go::Draw } else { Go::Stay }
    }

    fn tip(&self, i: Id) -> Option<&'static str> {
        match i {
            Id(MORE, _) => Some("More"),
            Id(FOLDER, n) if of(n).entry().kind == Kind::Picture => Some("Choose a picture"),
            Id(FOLDER, _) => Some("Choose a folder"),
            _ => None,
        }
    }
}

/// How a setting that another part keeps is said to be.
pub fn mirror(s: S, v: Value) {
    debug_assert!(ENTRIES[s as usize].kept == Kept::Elsewhere);
    prefs::all().put(s, v);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_and_sections() {
        let mut s = Settings::default();
        s.go("osd");
        assert_eq!((s.section, s.groups(6)), (6, ["OSD", "Kinds"].to_vec()));
        assert_eq!(s.open, [(6, "OSD")]);
        s.go("nowhere");
        assert_eq!(s.section, 6);
        s.field.set("borders card");
        assert_eq!((s.groups(0), s.groups(6)), (["Borders"].to_vec(), Vec::<&str>::new()));
        // A page is only filled in for the first time once.
        s.go("bar");
        s.open.clear();
        s.go("osd");
        s.go("bar");
        assert!(s.open.is_empty() && s.field.text.is_empty());
    }

    /// What tells that a setting was changed stays clear of its control, and goes below its text where there is no room beside it.
    #[test]
    fn marks_in_a_narrow_window() {
        mirror(S::Source, Value::Pick(1));
        for (wide, below) in [(1020, false), (784, true)] {
            let mut s = Settings::default();
            s.go("appearance");
            let (mut f, p, mut hits, mut px) = (crate::font::Fonts::new(), TOKYO_NIGHT_MOON.derive(), Vec::new(), alloc::vec![0u32; wide * 900]);
            let mut u = Ui { c: Canvas::new(&mut px, wide as i32, 900), f: &mut f, p: &p, k: 1.0, hot: None, was: None, turn: 1.0, held: None, hits: &mut hits, now: 1e4, busy: false, inside: 1.0 };
            s.draw_all(&mut u, r(0.0, 0.0, wide as f32, 900.0));
            let find = |i: Id| hits.iter().find(|h| h.1 == i).unwrap().0;
            let (reset, first) = (find(id(RESET, S::Source)), find(Id(PART, (S::Source as u32) << 8)));
            assert_eq!(reset.x < LEFT + 120.0, below);
            assert!(reset.right() <= first.x);
        }
    }
}
