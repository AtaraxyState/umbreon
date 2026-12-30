//! The control centre: a column of icons, and the page of the chosen one.
//!
//! What it shows comes ready in `Info`; whoever holds the panel fills it and does what `Act` asks for.
use crate::bar::{Net, wifi_icon};
use crate::canvas::*;
use crate::edit::{Field, Key, Mods};
use crate::font::Face;
use crate::icons;
use crate::num::*;
use crate::prefs::{self, S};
use crate::style::*;
use crate::ui::*;
use alloc::string::String;
use alloc::vec::Vec;

mod audio;
mod calendar;
mod home;
mod media;
mod network;
mod notes;
mod power;
mod system;

pub use calendar::{Date, Words, weekday};
pub use network::{Gadget, Known, Pairing, Station};
pub use notes::Note;
pub use power::{Battery, Screen};
pub use system::Machine;

pub const TABS: [(&str, char, &str); 11] = [
    ("home", icons::HOME, "Home"),
    ("media", icons::DISC, "Media"),
    ("audio", icons::VOLUME, "Audio"),
    ("monitor", icons::DEVICE_DESKTOP, "Monitor"),
    ("system", icons::ACTIVITY_HEARTBEAT, "System"),
    ("power", icons::BATTERY_CHARGING_2, "Power"),
    ("network", icons::WIFI, "Network"),
    ("bluetooth", icons::BLUETOOTH, "Bluetooth"),
    ("weather", icons::WEATHER_CLOUD_SUN, "Weather"),
    ("calendar", icons::CALENDAR_EVENT, "Calendar"),
    ("notifications", icons::BELL, "Notifications"),
];
const HOME: usize = 0;
const WEATHER: usize = 8;

/// Whether this page has its button. A hidden one still opens from the bar.
fn there(n: usize) -> bool {
    n == HOME || !prefs::list(S::HiddenTabs).iter().any(|t| t == TABS[n].0) && (n != WEATHER || prefs::on(S::WeatherOn))
}

/// Something to do that leaves the panel open.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// This page is shown now: what it needs must be looked up.
    Tab(usize),
    Wifi(bool),
    Bluetooth(bool),
    Caffeine(bool),
    NightLight(bool),
    Quiet(bool),
    /// 0: saver, 1: balanced, 2: performance.
    Power(u8),
    Volume(Voice, f32),
    Mute(Voice, bool),
    /// Sound goes to, or comes from, another device: its place in the list.
    Output(u32),
    Input(u32),
    Play(Play),
    /// Which player the page shows: its place in the list, from 1. 0: the one that plays.
    Player(u32),
    /// Brightness of a screen.
    Light(u32, f32),
    Rescan,
    /// Wi-Fi: leave, connect with a password if it is a new one, forget, look around, change the order.
    Leave,
    Join(String, Option<String>),
    Forget(String),
    Scan,
    Place(String, i32),
    Vpn(u32, bool),
    /// Bluetooth: be seen, look around; a device by its address: connect or not, forget, connect by itself.
    Discoverable(bool),
    Search,
    Link(u64, bool),
    Unpair(u64),
    Auto(u64, bool),
    /// Notifications thrown away; the answer to one, by its key.
    Drop(Vec<u32>),
    Answer(u32, String),
    /// The answer to a device that wants to be paired.
    Pair(bool),
    /// The program the bar follows, by its name; empty: none.
    Watch(String),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Voice {
    Out,
    In,
    /// An application, by its number in `Info::apps`.
    App(u32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Play {
    Toggle,
    Next,
    Previous,
    Repeat(u8),
    Shuffle(bool),
    /// Microseconds.
    Seek(i64),
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Level {
    /// 0 to 1.
    pub at: f32,
    pub mute: bool,
}

/// A device that plays or records.
#[derive(Clone, PartialEq, Debug)]
pub struct Device {
    pub name: String,
    pub level: Level,
}

/// An application making sound.
#[derive(Clone, PartialEq, Debug)]
pub struct Noise {
    pub id: u32,
    pub name: String,
    pub what: String,
    pub level: Level,
}

/// The weather of a place, as Open-Meteo tells it. Temperatures and wind are in the unit chosen.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Sky {
    pub place: String,
    pub icon: char,
    pub said: String,
    pub now: f32,
    pub feels: f32,
    pub low: f32,
    pub high: f32,
    pub wind: f32,
    /// "°C" or "°F", then "km/h" or "mph".
    pub units: (&'static str, &'static str),
    pub sunrise: String,
    pub sunset: String,
    pub elevation: f32,
    pub uv: f32,
    pub zone: String,
    /// Day, its sky, lowest and highest.
    pub days: Vec<(String, char, f32, f32)>,
    /// Hour, its sky, temperature.
    pub hours: Vec<(String, char, f32)>,
}

/// The sky for a WMO weather code, and its name.
pub fn sky_of(code: u32, day: bool) -> (char, &'static str) {
    match code {
        0 => (if day { icons::WEATHER_SUN } else { icons::WEATHER_MOON }, "Clear"),
        1 => (if day { icons::WEATHER_SUN } else { icons::WEATHER_MOON_STARS }, "Mainly Clear"),
        2 => (icons::WEATHER_CLOUD_SUN, "Partly Cloudy"),
        3 => (icons::WEATHER_CLOUD, "Overcast"),
        45 | 48 => (icons::WEATHER_CLOUD_HAZE, "Fog"),
        51..=57 => (icons::WEATHER_CLOUD_RAIN, "Drizzle"),
        61..=65 => (icons::WEATHER_CLOUD_RAIN, "Rain"),
        66 | 67 => (icons::WEATHER_CLOUD_RAIN, "Freezing Rain"),
        71..=77 => (icons::WEATHER_CLOUD_SNOW, "Snow"),
        80..=82 => (icons::WEATHER_CLOUD_RAIN, "Rain Showers"),
        85 | 86 => (icons::WEATHER_CLOUD_SNOW, "Snow Showers"),
        95..=99 => (icons::WEATHER_CLOUD_LIGHTNING, "Thunderstorm"),
        _ => (icons::WEATHER_CLOUD, "Unknown"),
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// Microseconds.
    pub at: i64,
    pub long: i64,
    pub previous: bool,
    pub next: bool,
    /// 0: no, 1: the list, 2: the song.
    pub repeat: u8,
    pub shuffle: bool,
}

/// Everything the pages show.
#[derive(Clone, PartialEq, Debug)]
pub struct Info {
    pub user: String,
    /// "name@computer", how long it has been on, versions.
    pub about: [String; 4],
    pub time: String,
    pub date: String,
    /// The sky and what to write next to it.
    pub weather: (char, String),
    /// The weather where the settings say, once asked. None: no place, or no answer yet.
    pub sky: Option<Sky>,
    /// Why there is none: empty while it is being asked.
    pub sky_said: String,
    pub media: Option<Media>,
    pub net: Net,
    pub net_name: String,
    /// None: there is none.
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub caffeine: bool,
    pub night: bool,
    pub quiet: bool,
    pub power: Option<u8>,
    pub output: Option<Device>,
    pub input: Option<Device>,
    /// Names of all of them, and which is used.
    pub outputs: (Vec<String>, usize),
    pub inputs: (Vec<String>, usize),
    pub apps: Vec<Noise>,
    pub players: Vec<String>,
    /// The one asked for, from 1. 0: whichever plays.
    pub player: u32,
    /// Heights of the bars, 0 to 1.
    pub bars: [f32; 32],
    pub screens: Vec<Screen>,
    pub batteries: Vec<Battery>,
    pub machine: Machine,
    /// The connection: its name, then address, strength, band.
    pub link: (String, String),
    pub stations: Vec<Station>,
    pub scanning: bool,
    /// Names, and whether each is on.
    pub vpns: Vec<(String, bool)>,
    pub gadgets: Vec<Gadget>,
    pub discoverable: bool,
    pub searching: bool,
    pub pairing: Option<Pairing>,
    pub today: Date,
    pub words: Words,
    /// Last ones first.
    pub notes: Vec<Note>,
}

impl Default for Info {
    fn default() -> Info {
        Info {
            user: String::new(),
            about: Default::default(),
            time: String::new(),
            date: String::new(),
            weather: (icons::WEATHER_CLOUD, String::new()),
            sky: None,
            sky_said: String::new(),
            media: None,
            net: Net::Off,
            net_name: String::new(),
            wifi: None,
            bluetooth: None,
            caffeine: false,
            night: false,
            quiet: false,
            power: None,
            output: None,
            input: None,
            outputs: (Vec::new(), 0),
            inputs: (Vec::new(), 0),
            apps: Vec::new(),
            players: Vec::new(),
            player: 0,
            bars: [0.0; 32],
            screens: Vec::new(),
            batteries: Vec::new(),
            machine: Machine::default(),
            link: Default::default(),
            stations: Vec::new(),
            scanning: false,
            vpns: Vec::new(),
            gadgets: Vec::new(),
            discoverable: false,
            searching: false,
            pairing: None,
            today: (2026, 1, 1),
            words: Words::default(),
            notes: Vec::new(),
        }
    }
}

/// A page longer than its room.
#[derive(Clone, Copy, Default)]
struct Roll {
    down: f32,
    from: f32,
    run: Move,
    reach: f32,
    room: R,
}

#[derive(Default)]
pub struct Control {
    pub info: Info,
    pub tab: usize,
    /// The page that leaves, and how far the change is.
    from: usize,
    run: Move,
    /// Sliders drawn last: where they are, to follow the pointer.
    rails: Vec<(Id, R)>,
    /// The one being dragged.
    drag: Option<Id>,
    /// The open menu: which one, where.
    menu: Option<(u16, f32, f32)>,
    /// How far down each page is, and the one being drawn.
    rolls: [Roll; TABS.len()],
    drawn: usize,
    clip: R,
    /// How many places could be clicked before the rolling part was drawn.
    since: usize,
    k: f32,
    /// Switches as they were drawn last, to slide from one side to the other.
    levers: [(bool, Move); 3],
    /// The unfolded row.
    open: Option<u32>,
    hide_vpns: bool,
    /// The network whose password is being typed.
    asking: Option<String>,
    secret: Field,
    shown: bool,
    leaf: calendar::Leaf,
    notes: notes::Shown,
    /// Without the moving bars.
    pub plain: bool,
}

pub const WIDE: f32 = 595.0;
pub const TALL: f32 = 520.0;
/// Where the pages are, in the panel.
const PAGE: R = R { x: 84.0, y: 58.0, w: 497.0, h: 448.0 };

const TAB: u16 = 1;
const CLOSE: Id = Id(2, 0);
const SETTINGS: Id = Id(3, 0);
const LEAVE: Id = Id(4, 0);
const BARS: Id = Id(5, 0);
const SCROLL: u16 = 6;
/// Kinds from here on belong to the pages.
const PAGES: u16 = 20;

/// The part of `b` at these places, in sizes at 100 %, with whole pixels: neighbours share their edges.
fn at(u: &Ui, b: &R, x: f32, y: f32, w: f32, h: f32) -> R {
    let (l, t) = (round(x * u.k), round(y * u.k));
    r(b.x + l, b.y + t, round((x + w) * u.k) - l, round((y + h) * u.k) - t)
}

impl Control {
    /// Another page. True if it changed.
    fn go(&mut self, to: usize, now: f32) -> bool {
        if to == self.tab {
            return false;
        }
        (self.from, self.tab, self.run) = (self.tab, to, Move::new(now, NORMAL));
        true
    }

    fn page(&mut self, u: &mut Ui, n: usize, b: R, pics: &mut dyn Pictures) {
        self.drawn = n;
        self.k = u.k;
        match n {
            HOME => self.home(u, b, pics),
            1 => self.media(u, b, pics),
            2 => self.audio(u, b, pics),
            3 => self.monitor(u, b),
            4 => self.system(u, b),
            5 => self.power(u, b),
            6 => self.network(u, b),
            7 => self.bluetooth(u, b),
            8 => self.weather(u, b),
            9 => self.calendar(u, b),
            _ => self.notifications(u, b, pics),
        }
    }

    /// Buttons at the right of the title, from the right. The last one closes.
    fn header(&mut self, u: &mut Ui, b: &R) {
        let q = at(u, b, 84.0, 14.0, 497.0, 32.0);
        u.label(Face::Bold, TITLE, TABS[self.tab].2, q.x, q.cy(), q.w, u.p.primary, 1.0);
        let small = |n: f32| at(u, b, 581.0 - 32.0 - n * 40.0, 14.0, 32.0, 32.0);
        let (one, two, three) = (small(0.0), small(1.0), small(2.0));
        // Without its button the others move up.
        let cross = prefs::on(S::Crosses);
        let small = |n: f32| at(u, b, 581.0 - 32.0 - (n - !cross as u8 as f32) * 40.0, 14.0, 32.0, 32.0);
        let (two, three) = if cross { (two, three) } else { (small(1.0), small(2.0)) };
        if cross {
            u.button(one, CLOSE, Look::Default, Some(icons::X), BODY, "", false, true);
        }
        if self.tab == HOME {
            let session = prefs::on(S::HomeSession);
            if session {
                u.button(two, LEAVE, Look::Default, Some(icons::SHUTDOWN), BODY, "", false, true);
            }
            u.button(if session { three } else { two }, SETTINGS, Look::Default, Some(icons::SETTINGS), BODY, "", false, true);
        }
        match self.tab {
            3 => self.rescan(u, two),
            9 => self.calendar_button(u, two),
            10 => self.note_buttons(u, two, three),
            _ => {}
        }
        if self.tab == 1 {
            u.button(two, BARS, Look::Default, Some(if self.plain { icons::CHART_BAR_OFF } else { icons::CHART_BAR }), BODY, "", !self.plain, true);
        }
    }
}

impl Panel for Control {
    fn size(&self) -> (f32, f32) {
        (WIDE, TALL)
    }

    fn hangs(&self) -> bool {
        prefs::pick(S::ControlAt) == 0
    }

    fn open(&mut self, context: &str, _: f32) {
        self.tab = TABS.iter().position(|t| t.0 == context).unwrap_or(HOME);
        self.run = Move::default();
        (self.menu, self.drag, self.rolls) = (None, None, Default::default());
        (self.open, self.asking, self.shown) = (None, None, false);
        (self.leaf, self.notes) = Default::default();
        self.levers = [(self.info.wifi == Some(true), Move::default()), (self.info.bluetooth == Some(true), Move::default()), (self.info.discoverable, Move::default())];
    }

    fn draw(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures) {
        self.rails.clear();
        u.body(b, self.hangs());
        let side = at(u, &b, 14.0, 14.0, 56.0, 492.0);
        u.card(side);
        for (row, (i, (_, g, _))) in TABS.iter().enumerate().filter(|t| there(t.0)).enumerate() {
            let (q, id) = (at(u, &b, 26.0, 26.0 + 36.0 * row as f32, 32.0, 32.0), Id(TAB, i as u32));
            // The network's icon tells its state.
            let g = match (&self.info.net, i) {
                (Net::Cable, 6) => icons::ETHERNET,
                (Net::Wifi(n), 6) => wifi_icon(*n),
                _ => *g,
            };
            let s = u.skin(Look::Ghost, id, i == self.tab, true);
            u.wear(q, u.rad(RADIUS_LG), &s, 1.0);
            u.icon(g, 21.0, q.cx(), q.cy(), s.ink, 1.0);
            u.hit(q, id);
        }
        self.header(u, &b);

        let page = at(u, &b, PAGE.x, PAGE.y, PAGE.w, PAGE.h);
        let (t, more) = self.run.at(u.now);
        if !more {
            return self.page(u, self.tab, page, pics);
        }
        u.busy = true;
        let (clip, alpha) = (u.c.clip, u.c.alpha);
        u.c.clip = page.both(&clip);
        let way = if self.tab > self.from { page.h } else { -page.h };
        for (n, y, a) in [(self.from, -way * t, 1.0 - 0.3 * t), (self.tab, way * (1.0 - t), 0.7 + 0.3 * t)] {
            u.c.alpha = alpha * a;
            self.page(u, n, r(page.x, page.y + round(y), page.w, page.h), pics);
        }
        (u.c.clip, u.c.alpha) = (clip, alpha);
        // What passes by cannot be clicked.
        u.hits.retain(|h| h.1.0 < PAGES);
    }

    fn key(&mut self, k: Key, m: Mods, now: f32) -> Go {
        let n = TABS.len();
        if self.asking.is_some() && self.tab == 6 {
            match k {
                Key::Escape => self.asking = None,
                Key::Enter => return self.enter(),
                k => {
                    if self.secret.key(k, m).is_none() {
                        return Go::Stay;
                    }
                }
            }
            return Go::Draw;
        }
        let step = match k {
            Key::Escape if self.menu.take().is_some() => return Go::Draw,
            Key::Escape => return Go::Close,
            Key::Tab if m.shift => n - 1,
            Key::Tab | Key::Down => 1,
            Key::Up => n - 1,
            _ => return Go::Stay,
        };
        let to = (1..=n).map(|i| (self.tab + i * step) % n).find(|t| there(*t)).unwrap_or(HOME);
        self.go(to, now);
        Go::Act(Act::Tab(to))
    }

    fn paste(&mut self, t: &str, _: f32) {
        if self.asking.is_some() {
            self.secret.insert(t);
        }
    }

    fn press(&mut self, a: &At) -> Go {
        // Elsewhere: the menu closes.
        if self.menu.is_some_and(|m| a.id.is_none_or(|i| i.0 != m.0)) {
            self.menu = None;
            return Go::Draw;
        }
        self.drag = a.held.filter(|i| self.rails.iter().any(|r| r.0 == *i));
        self.slide(a.x)
    }

    fn moved(&mut self, a: &At) -> Go {
        if a.held.is_none() {
            self.drag = None;
        }
        if let Some(Id(SCROLL, n)) = a.held {
            let r = &mut self.rolls[n as usize];
            r.down = ((a.y - r.room.y) / r.room.h).clamp(0.0, 1.0) * r.reach;
            (r.from, r.run) = (r.down, Move::default());
            return Go::Draw;
        }
        self.slide(a.x)
    }

    fn wheel(&mut self, a: &At, up: f32) -> Go {
        if let Some((id, rail)) = a.id.and_then(|i| self.rails.iter().find(|r| r.0 == i)).copied()
            && let Some(v) = self.value(id)
        {
            return self.set(id, (v + 0.05 * up).clamp(0.0, 1.0), rail);
        }
        if self.tab == 9 && a.id.is_none_or(|i| i.0 >= PAGES) {
            return self.calendar_wheel(a, up);
        }
        let (r, k) = (&mut self.rolls[self.tab], self.k);
        let to = (r.down - up * 56.0 * k).clamp(0.0, r.reach);
        if to == r.down || !r.room.has(a.x, a.y) {
            return Go::Stay;
        }
        let (t, _) = r.run.at(a.now);
        r.from += (r.down - r.from) * t;
        (r.down, r.run) = (to, Move::new(a.now, NORMAL));
        Go::Draw
    }

    fn click(&mut self, a: &At, right: bool) -> Go {
        if self.drag.take().is_some() {
            return Go::Stay;
        }
        match a.id {
            Some(CLOSE) => Go::Close,
            Some(BARS) => {
                self.plain = !self.plain;
                Go::Act(Act::Tab(1))
            }
            Some(calendar::EVENTS) => self.click_events(),
            Some(notes::QUIET) => Go::Act(Act::Quiet(!self.info.quiet)),
            Some(notes::CLEAR) => self.clear_notes(),
            Some(LEAVE) => Go::Do(What::Panel("session")),
            Some(SETTINGS) => Go::Do(What::Settings),
            Some(Id(TAB, n)) => {
                let changed = self.go(n as usize, a.now);
                if changed { Go::Act(Act::Tab(n as usize)) } else { Go::Stay }
            }
            Some(id) if id.0 >= PAGES => self.click_page(id, a, right),
            _ => Go::Stay,
        }
    }

    fn tip(&self, id: Id) -> Option<&'static str> {
        match id {
            Id(TAB, n) => TABS.get(n as usize).map(|t| t.2),
            BARS => Some("Toggle visualizer"),
            calendar::EVENTS => Some("Toggle events card"),
            notes::CLEAR => Some("Clear all notifications"),
            notes::QUIET => Some(if self.info.quiet { "Turn Do Not Disturb Off" } else { "Turn Do Not Disturb On" }),
            _ => None,
        }
    }
}

impl Control {
    fn click_page(&mut self, id: Id, a: &At, right: bool) -> Go {
        match id.0 {
            home::FIRST..=home::LAST => self.click_home(id, a, right),
            media::FIRST..=media::LAST => self.click_media(id, a),
            audio::FIRST..=audio::LAST => self.click_audio(id, a),
            power::FIRST..=power::LAST => self.click_power(id),
            network::FIRST..=network::LAST => self.click_network(id, a),
            calendar::FIRST..=calendar::LAST => self.click_calendar(id, a),
            notes::FIRST..=notes::LAST => self.click_notes(id, a),
            system::FIRST..=system::LAST => self.click_system(id),
            _ => Go::Stay,
        }
    }

    /// A slider that follows the pointer.
    fn rail(&mut self, u: &mut Ui, b: R, id: Id, v: f32, rail: f32, knob: f32, enabled: bool) {
        u.slider(b, id, v, rail, knob, enabled);
        if enabled {
            self.rails.push((id, rail_of(&b, u.k)));
        }
    }

    fn slide(&mut self, x: f32) -> Go {
        let Some(&(id, r)) = self.drag.and_then(|d| self.rails.iter().find(|r| r.0 == d)) else { return Go::Stay };
        self.set(id, ((x - r.x) / r.w).clamp(0.0, 1.0), r)
    }

    /// Where a slider is.
    fn value(&self, id: Id) -> Option<f32> {
        match id.0 {
            audio::SLIDER => self.level(id.1).map(|l| l.at),
            power::LIGHT => self.info.screens.get(id.1 as usize).and_then(|s| s.light),
            _ => None,
        }
    }

    /// Moves a slider: what it shows at once, and the thing itself.
    fn set(&mut self, id: Id, v: f32, _: R) -> Go {
        match id.0 {
            audio::SLIDER => self.set_level(id.1, v),
            power::LIGHT => self.set_light(id.1, v),
            media::SEEK => match &mut self.info.media {
                Some(m) => {
                    m.at = (m.long as f64 * v as f64) as i64;
                    Go::Act(Act::Play(Play::Seek(m.at)))
                }
                None => Go::Stay,
            },
            _ => Go::Stay,
        }
    }

    /// The page being drawn is `all` high in `room`: what is left of the width, and how far down it is. Then `rolled`.
    fn roll(&mut self, u: &mut Ui, room: R, all: f32) -> (R, f32) {
        let r = &mut self.rolls[self.drawn];
        (r.reach, r.room) = ((all - room.h).max(0.0), room);
        r.down = r.down.min(r.reach);
        let (t, more) = r.run.at(u.now);
        u.busy |= more;
        (self.clip, self.since) = (u.c.clip, u.hits.len());
        u.c.clip = room.both(&self.clip);
        let bar = if r.reach > 0.0 { round(12.0 * u.k) } else { 0.0 };
        (crate::canvas::r(room.x, room.y, room.w - bar, room.h), round(r.from + (r.down - r.from) * t))
    }

    fn rolled(&mut self, u: &mut Ui) {
        u.c.clip = self.clip;
        let r = &self.rolls[self.drawn];
        // What is out of sight cannot be clicked.
        let (top, end) = (r.room.y, r.room.bottom());
        if r.reach > 0.0 {
            // Only what was drawn in the rolling part: the rest of the page stays clickable.
            let mut n = 0;
            let since = self.since;
            u.hits.retain(|h| {
                n += 1;
                n <= since || h.1.0 < PAGES || h.0.bottom() > top && h.0.y < end || h.0.y >= end + 100.0
            });
            u.scrollbar(r.room, Id(SCROLL, self.drawn as u32), r.reach + r.room.h, r.down);
        }
    }

    /// Where the knob of a switch is, on its way from one side to the other.
    fn lever(&mut self, u: &mut Ui, n: usize, on: bool) -> f32 {
        let l = &mut self.levers[n];
        if l.0 != on {
            *l = (on, Move::new(u.now, NORMAL));
        }
        let (t, more) = l.1.at(u.now);
        u.busy |= more;
        if on { t } else { 1.0 - t }
    }

    /// Opens a menu under the button, or closes it.
    fn open_menu(&mut self, kind: u16, a: &At) -> Go {
        self.menu = if self.menu.is_some_and(|m| m.0 == kind) { None } else { Some((kind, a.x, a.y)) };
        Go::Draw
    }
}
