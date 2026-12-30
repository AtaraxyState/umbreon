//! The bar at the top of a screen, or at its bottom. What is on it, and where, is chosen: at first launcher, wallpaper, workspaces; the clock;
//! then media, tray icons, notifications, clipboard, network, Bluetooth, volume, battery, control centre and session.
use crate::canvas::*;
use crate::font::Face;
use crate::icons;
use crate::num::*;
use crate::osd::speaker;
use crate::prefs::{self, S};
use crate::style::*;
use crate::ui::*;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::take;

/// How it ends.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    /// Round below, and flared at the top as if it flowed out of the screen's edge.
    Flared,
    /// From one edge of the screen to the other, with a flare below each end.
    Full,
    Round,
}

pub fn height() -> f32 {
    prefs::num(S::Thickness)
}

/// Its form and radius at 100 %.
pub fn form() -> (Form, f32) {
    let f = prefs::num(S::BarRadius);
    let most = height() / 2.0;
    // Away from the edge of the screen there is nothing to flow out of.
    match (prefs::on(S::BarConcave) && prefs::num(S::BarOff) <= 0.0, prefs::num(S::BarEnds) > 0.0) {
        (true, true) => (Form::Flared, f.min(most)),
        (true, false) => (Form::Full, f.min(most)),
        _ => (Form::Round, f.min(most)),
    }
}

/// Left free at each end of the screen, the flares included.
pub fn ends() -> f32 {
    let (form, f) = form();
    (prefs::num(S::BarEnds) - if form == Form::Flared { f } else { 0.0 }).max(0.0)
}

/// The bar is at the bottom of the screen, and so is what hangs from it.
pub fn low() -> bool {
    prefs::pick(S::BarSide) == 1
}

/// What hangs below the bar at its ends.
pub fn bulge() -> f32 {
    let (form, f) = form();
    if form == Form::Full { f } else { 0.0 }
}

/// Room below for the shadow.
pub const BELOW: f32 = 16.0;
const GLYPH: f32 = 16.0;
/// Between a widget and the end of the light under it.
const PAD: f32 = 6.0;
/// A capsule this round is a pill, however high.
const PILL_ROUND: f32 = 60.0;
const PILL: f32 = 16.0;

pub const LAUNCHER: Id = Id(20, 0);
pub const WALLPAPER: Id = Id(21, 0);
pub const SPACE: u16 = 22;
pub const CLOCK: Id = Id(23, 0);
pub const MEDIA: Id = Id(24, 0);
pub const TRAY: u16 = 25;
pub const BELL: Id = Id(26, 0);
pub const CLIPBOARD: Id = Id(27, 0);
pub const NETWORK: Id = Id(28, 0);
pub const BLUETOOTH: Id = Id(29, 0);
pub const VOLUME: Id = Id(30, 0);
pub const BATTERY: Id = Id(31, 0);
pub const CONTROL: Id = Id(32, 0);
pub const SESSION: Id = Id(33, 0);
pub const LIGHT: Id = Id(34, 0);
pub const MONITOR: Id = Id(35, 0);
pub const CAFFEINE: Id = Id(36, 0);
pub const NIGHT: Id = Id(37, 0);
pub const POWER: Id = Id(38, 0);
pub const CAPTURE: Id = Id(39, 0);
pub const SETTINGS: Id = Id(40, 0);
pub const THEME: Id = Id(41, 0);
pub const WEATHER: Id = Id(42, 0);

/// What only some of those tell, read when one of them is on the bar.
#[derive(Clone, PartialEq, Debug)]
pub struct More {
    pub awake: bool,
    pub night: bool,
    /// Saver, balanced, performance.
    pub power: Option<u8>,
    pub light: bool,
    pub sky: Option<(char, String)>,
}

impl More {
    pub const NONE: More = More { awake: false, night: false, power: None, light: false, sky: None };
}

/// How busy the computer is, and the process the settings name, once a second.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Sysmon {
    /// 0 to 1.
    pub cpu: f32,
    pub ram: f32,
    pub gpu: Option<f32>,
    /// Bytes a second, down and up.
    pub net: Option<(f64, f64)>,
    /// Its name as typed, its processor and graphics use, its own memory in bytes. None while it does not run.
    pub watched: Option<(String, f32, Option<f32>, u64)>,
}

/// "1.2M", "830K": a speed in a few letters.
pub fn short_speed(v: f64) -> String {
    match v {
        _ if v >= 1e9 => format!("{:.1}G", v / 1e9),
        _ if v >= 1e6 => format!("{:.1}M", v / 1e6),
        _ if v >= 1e3 => format!("{:.0}K", v / 1e3),
        _ => format!("{:.0}B", v),
    }
}

/// "3.1G", "640M".
pub fn short_bytes(v: u64) -> String {
    let g = v as f64 / (1u64 << 30) as f64;
    if g >= 1.0 { format!("{g:.1}G") } else { format!("{:.0}M", v as f64 / (1u64 << 20) as f64) }
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Spaces {
    pub shown: usize,
    pub count: usize,
    /// This screen has the focus.
    pub focused: bool,
    /// One bit per workspace with windows.
    pub used: u32,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Net {
    Off,
    Cable,
    /// Signal from 0 to 100.
    Wifi(u8),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Playing {
    pub text: String,
    pub playing: bool,
    pub art: Pic,
}

/// What every screen shows alike.
#[derive(Clone, PartialEq, Debug)]
pub struct Shown {
    pub clock: String,
    /// None: nothing plays.
    pub media: Option<Playing>,
    pub tray: Vec<Pic>,
    pub unread: bool,
    pub quiet: bool,
    pub net: Net,
    pub net_name: String,
    /// None without Bluetooth, else whether it is on and how many devices are connected.
    pub blue: Option<(bool, u32)>,
    pub sound: Option<(f32, bool)>,
    /// Percent, and whether it charges.
    pub battery: Option<(u8, bool)>,
    /// How bright the first screen that says it is.
    pub light: Option<f32>,
    pub monitor: Option<Sysmon>,
    pub more: More,
}

pub fn battery_icon(level: u8, charging: bool) -> char {
    match level {
        _ if charging => icons::BATTERY_CHARGING,
        85.. => icons::BATTERY_4,
        55.. => icons::BATTERY_3,
        30.. => icons::BATTERY_2,
        10.. => icons::BATTERY_1,
        _ => icons::BATTERY_0,
    }
}

pub fn wifi_icon(signal: u8) -> char {
    match signal {
        80.. => icons::WIFI,
        60.. => icons::WIFI_3,
        35.. => icons::WIFI_2,
        15.. => icons::WIFI_1,
        _ => icons::WIFI_0,
    }
}

/// What moves on a bar: the workspaces' pills on their way to their widths, the light under the pointer that comes and goes.
#[derive(Default, Debug)]
pub struct Motion {
    pills: Vec<Pill>,
    to: Spaces,
    /// Workspaces came or went since: the pills move again even if the numbers are the same.
    moved: bool,
    run: Move,
    lights: Vec<Light>,
}

/// A workspace on the bar. One that is gone shrinks where it was, a new one grows where it is, as in Noctalia.
#[derive(Clone, Copy, Debug)]
struct Pill {
    now: f32,
    from: f32,
    gone: bool,
}

#[derive(Debug)]
struct Light {
    id: Id,
    now: f32,
    from: f32,
    on: bool,
    run: Move,
}

/// Distance from the bar's outline, negative inside. `b` holds the flares at the top; `f` is their radius.
fn outline(x: f32, y: f32, b: &R, f: f32, form: Form) -> f32 {
    // At the bottom of the screen everything is upside down.
    let y = if low() { b.y + b.bottom() - y } else { y };
    // Between two edges that meet, the flare is a square less the disc whose centre is its far corner.
    let flare = |near: f32, y: f32| {
        let (dx, dy) = (near, y - f);
        f - sqrt(dx * dx + dy * dy)
    };
    match form {
        Form::Round => distance(x, y, b, &[f; 4]),
        Form::Full => {
            let d = y - b.bottom();
            let near = (x - b.x).min(b.right() - x);
            if near >= f || d >= f || d < 0.0 { d } else { d.min(f - sqrt((near - f) * (near - f) + (d - f) * (d - f))) }
        }
        Form::Flared => {
            let body = r(b.x + f, b.y - 100.0, b.w - 2.0 * f, b.h + 100.0);
            let d = distance(x, y, &body, &[0.0, 0.0, f, f]);
            let near = (x - b.x).min(b.right() - x);
            if near >= f || y - b.y >= f {
                d
            } else if near < 0.0 {
                d.min(-near + (y - b.y).max(0.0))
            } else {
                d.min(flare(near, y - b.y))
            }
        }
    }
}

/// The bar's shadow alone, for a window the mouse goes through.
pub fn shadow(c: &mut Canvas, b: R, f: f32, form: Form, k: f32) {
    let (soft, dark, (side, down)) = (SHADOW * k, shade(), fall());
    let (side, down) = (side * k, down * k);
    let more = soft + down.abs() + if form == Form::Full { f } else { 0.0 };
    // Away from the edge of the screen there is a shadow on that side too.
    let near = if form == Form::Round { soft + down.abs() } else { 0.0 };
    let (up, below) = if low() { (more, near) } else { (near, more) };
    let out = r(b.x - soft - side.abs(), b.y - up, b.w + 2.0 * (soft + side.abs()), b.h + up + below);
    c.each(&out, |x, y, p| {
        let hole = smoothstep(-0.85, 0.85, outline(x, y, &b, f, form));
        if hole > 0.0 {
            let a = 1.0 - smoothstep(-soft, soft, outline(x - side, y - down, &b, f, form));
            over(p, ink(0, a * hole * dark));
        }
    });
}

/// The bar's outline filled.
pub fn shape(c: &mut Canvas, b: R, f: f32, form: Form, rgb: u32, alpha: f32) {
    let ends = |c: &mut Canvas, y: f32| {
        for x in [b.x, b.right() - f] {
            c.each(&r(x, y, f, f), |x, y, p| over(p, ink(rgb, alpha * (0.5 - outline(x, y, &b, f, form)).clamp(0.0, 1.0))));
        }
    };
    match form {
        Form::Round => c.fill(b, f, rgb, alpha),
        Form::Full => {
            c.fill(b, 0.0, rgb, alpha);
            ends(c, if low() { b.y - f } else { b.bottom() });
        }
        Form::Flared => {
            c.corners(r(b.x + f, b.y, b.w - 2.0 * f, b.h), if low() { [f, f, 0.0, 0.0] } else { [0.0, 0.0, f, f] }, rgb, alpha);
            ends(c, if low() { b.bottom() - f } else { b.y });
        }
    }
}

/// A line `wide` inside the bar's outline.
fn rim(c: &mut Canvas, b: R, f: f32, form: Form, wide: f32, rgb: u32) {
    let hang = if form == Form::Full { f } else { 0.0 };
    let out = if low() { r(b.x, b.y - hang, b.w, b.h + hang) } else { r(b.x, b.y, b.w, b.h + hang) };
    let mut part = |q: R| {
        c.each(&q, |x, y, p| {
            let d = outline(x, y, &b, f, form);
            over(p, ink(rgb, (0.5 - d).clamp(0.0, 1.0) * (0.5 + d + wide).clamp(0.0, 1.0)));
        })
    };
    // Only near the edges: the middle of a bar is long.
    let near = f.max(wide) + 2.0;
    part(r(out.x, out.y, near + f, out.h));
    part(r(out.right() - near - f, out.y, near + f, out.h));
    let (x, w) = (out.x + near + f, out.w - 2.0 * (near + f));
    part(r(x, b.y, w, wide + 1.0));
    part(r(x, b.bottom() - wide - 1.0, w, wide + 1.0));
}

impl Motion {
    fn step(&mut self, s: &Spaces, u: &mut Ui) {
        let pill = u.s(PILL * prefs::num(S::PillSize));
        let full = |i: usize| pill * if i == s.shown { 2.2 } else { 1.0 };
        if self.to != *s || take(&mut self.moved) {
            if self.pills.is_empty() {
                self.pills = (0..s.count).map(|i| Pill { now: full(i), from: full(i), gone: false }).collect();
            }
            // Should the bar not have been told which ones, the last ones come and go.
            let mut live = self.pills.iter().filter(|p| !p.gone).count();
            while live < s.count {
                self.pills.push(Pill { now: 0.0, from: 0.0, gone: false });
                live += 1;
            }
            for p in self.pills.iter_mut().rev().filter(|p| !p.gone).take(live - s.count) {
                p.gone = true;
            }
            self.pills.iter_mut().for_each(|p| p.from = p.now);
            (self.to, self.run) = (*s, Move::new(u.now, NORMAL));
        }
        let (t, more) = self.run.at(u.now);
        let mut i = 0;
        for p in &mut self.pills {
            let to = if p.gone { 0.0 } else { full(i) };
            i += !p.gone as usize;
            p.now = p.from + (to - p.from) * t;
        }
        if !more {
            self.pills.retain(|p| !p.gone);
        }
        u.busy |= more;

        let hot = u.hot.filter(|h| h.0 != SPACE);
        if let Some(id) = hot.filter(|h| !self.lights.iter().any(|l| l.id == *h)) {
            self.lights.push(Light { id, now: 0.0, from: 0.0, on: false, run: Move::default() });
        }
        for l in &mut self.lights {
            let on = hot == Some(l.id);
            if l.on != on {
                (l.on, l.from, l.run) = (on, l.now, Move::new(u.now, FAST));
            }
            let (t, more) = l.run.at(u.now);
            l.now = l.from + (if on { 1.0 } else { 0.0 } - l.from) * t;
            u.busy |= more;
        }
        self.lights.retain(|l| l.on || l.now > 0.0);
    }

    /// Workspaces went (`gone`, by their place before) and came (`born`, by their place now).
    /// True when there is something to draw again.
    pub fn shift(&mut self, gone: u16, born: u16) -> bool {
        if self.pills.is_empty() || gone | born == 0 {
            return false;
        }
        for (n, p) in self.pills.iter_mut().filter(|p| !p.gone).enumerate() {
            p.gone = n < 16 && gone >> n & 1 != 0;
        }
        for n in (0..16).filter(|n| born >> n & 1 != 0) {
            let at = self.pills.iter().enumerate().filter(|p| !p.1.gone).nth(n).map_or(self.pills.len(), |p| p.0);
            self.pills.insert(at, Pill { now: 0.0, from: 0.0, gone: false });
        }
        self.moved = true;
        true
    }

    fn light(&self, id: Id) -> f32 {
        self.lights.iter().find(|l| l.id == id).map_or(0.0, |l| l.now)
    }

    /// Nothing moves any more: the time may start again from 0.
    pub fn rest(&mut self) {
        self.run = Move::default();
        self.lights.iter_mut().for_each(|l| l.run = Move::default());
    }
}

/// Something on the bar, by its name in the settings.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Widget {
    One(Id),
    Spaces,
    Tray,
    Media,
    Monitor,
}

fn named(name: &str) -> Option<Widget> {
    Some(match name {
        "launcher" => Widget::One(LAUNCHER),
        "wallpaper" => Widget::One(WALLPAPER),
        "workspaces" => Widget::Spaces,
        "clock" => Widget::One(CLOCK),
        "media" => Widget::Media,
        "tray" => Widget::Tray,
        "notifications" => Widget::One(BELL),
        "clipboard" => Widget::One(CLIPBOARD),
        "network" => Widget::One(NETWORK),
        "bluetooth" => Widget::One(BLUETOOTH),
        "volume" => Widget::One(VOLUME),
        "brightness" => Widget::One(LIGHT),
        "battery" => Widget::One(BATTERY),
        "control-center" => Widget::One(CONTROL),
        "session" => Widget::One(SESSION),
        "system-monitor" => Widget::Monitor,
        "caffeine" => Widget::One(CAFFEINE),
        "nightlight" => Widget::One(NIGHT),
        "power-profile" => Widget::One(POWER),
        "screenshot" => Widget::One(CAPTURE),
        "settings" => Widget::One(SETTINGS),
        "theme-mode" => Widget::One(THEME),
        "weather" => Widget::One(WEATHER),
        _ => return None,
    })
}

/// Texts are larger or smaller than the rest.
fn words() -> f32 {
    BODY * prefs::num(S::BarFont)
}

fn face() -> Face {
    [Face::Regular, Face::Medium, Face::Bold][prefs::pick(S::BarWeight)]
}

/// The colours of labels and of icons that say nothing by theirs.
fn inks(p: &Palette) -> (u32, u32) {
    let inside = p.chosen(S::CapInk).filter(|_| prefs::on(S::Capsules));
    let text = inside.or(p.chosen(S::BarInk)).unwrap_or(p.on_surface);
    (text, inside.or(p.chosen(S::BarIcons)).unwrap_or(text))
}

impl Shown {
    /// The icon and the text of a widget, and its colour. None: there is nothing to show.
    fn look(&self, id: Id, p: &Palette) -> Option<(Option<char>, String, u32)> {
        let on = p.on_surface;
        let plain = |g: char| Some((Some(g), String::new(), on));
        let said = |s: S, t: &str| if prefs::on(s) { String::from(t) } else { String::new() };
        match id {
            LAUNCHER => plain(icons::SEARCH),
            WALLPAPER => plain(icons::WALLPAPER_SELECTOR),
            CLOCK => Some((None, self.clock.clone(), on)),
            SESSION => plain(icons::SHUTDOWN),
            CONTROL => plain(icons::NOCTALIA),
            BATTERY => self.battery.filter(|b| !(b.1 && prefs::on(S::BatPlugged) || b.0 >= 100 && prefs::on(S::BatFull))).map(|(level, charging)| (Some(battery_icon(level, charging)), said(S::BatLabel, &format!("{level}%")), if level as f32 <= prefs::num(S::BatWarn) && !charging { p.error } else { on })),
            VOLUME => self.sound.map(|(level, muted)| (Some(speaker(level, muted)), if muted && prefs::on(S::VolMute) { String::new() } else { said(S::VolLabel, &format!("{}%", round(level * 100.0) as i32)) }, on)),
            LIGHT => self.light.map(|l| (Some(if l < 0.4 { icons::BRIGHTNESS_LOW } else { icons::BRIGHTNESS_HIGH }), said(S::LightLabel, &format!("{}%", round(l * 100.0) as i32)), on)),
            BLUETOOTH => self.blue.filter(|b| b.1 > 0 || !prefs::on(S::BlueNone)).and_then(|(is_on, n)| plain(if !is_on { icons::BLUETOOTH_OFF } else if n > 0 { icons::BLUETOOTH_CONNECTED } else { icons::BLUETOOTH })),
            NETWORK => {
                let net = match self.net {
                    Net::Off => icons::WIFI_OFF,
                    Net::Cable => icons::ETHERNET,
                    Net::Wifi(n) => wifi_icon(n),
                };
                Some((Some(net), said(S::NetLabel, &self.net_name), on))
            }
            CLIPBOARD => plain(icons::CLIPBOARD),
            BELL if !self.unread && prefs::on(S::BellNone) => None,
            BELL => plain(if self.quiet { icons::BELL_OFF } else { icons::BELL }),
            CAFFEINE => plain(if self.more.awake { icons::CAFFEINE_ON } else { icons::CAFFEINE_OFF }),
            NIGHT => plain(if self.more.night { icons::NIGHTLIGHT_ON } else { icons::NIGHTLIGHT_OFF }),
            POWER => self.more.power.and_then(|n| plain([icons::POWERSAVER, icons::BALANCED, icons::PERFORMANCE][(n as usize).min(2)])),
            CAPTURE => plain(icons::SCREENSHOT),
            SETTINGS => plain(icons::SETTINGS),
            THEME => plain(if self.more.light { icons::SUN } else { icons::MOON }),
            WEATHER => self.more.sky.as_ref().map(|(icon, t)| (Some(*icon), t.clone(), on)),
            _ => None,
        }
    }

    /// What the monitor shows: an icon, a value, and the widest that value gets, so that the bar does not shake.
    fn gauges(&self) -> Vec<(char, String, &'static str)> {
        let Some(m) = &self.monitor else { return Vec::new() };
        let pc = |v: f32| format!("{}%", round(v * 100.0) as i32);
        let mut v = Vec::new();
        if prefs::on(S::MonCpu) {
            v.push((icons::CPU_USAGE, pc(m.cpu), "100%"));
        }
        if prefs::on(S::MonRam) {
            v.push((icons::MEMORY, pc(m.ram), "100%"));
        }
        if let Some(g) = m.gpu.filter(|_| prefs::on(S::MonGpu)) {
            v.push((icons::GPU_USAGE, pc(g), "100%"));
        }
        if let Some((down, up)) = m.net.filter(|_| prefs::on(S::MonNet)) {
            v.push((icons::DOWNLOAD_SPEED, short_speed(down), "88.8M"));
            v.push((icons::UPLOAD_SPEED, short_speed(up), "88.8M"));
        }
        if let Some((name, cpu, gpu, ram)) = &m.watched {
            v.push((icons::APP_WINDOW, name.clone(), ""));
            v.push((icons::CPU_USAGE, pc(*cpu), "100%"));
            if let Some(g) = gpu.filter(|_| prefs::on(S::MonGpu)) {
                v.push((icons::GPU_USAGE, pc(g), "100%"));
            }
            v.push((icons::MEMORY, short_bytes(*ram), "88.8G"));
        }
        v
    }

    /// Each gauge: where its text starts and how wide it is.
    fn gauge_wide(u: &Ui, text: &str, most: &str) -> f32 {
        u.wide(face(), words(), text).max(u.wide(face(), words(), most))
    }

    /// As many whole gauges as fit in `room`: their width.
    fn fits(&self, u: &Ui, room: f32) -> f32 {
        let mut w = 0.0;
        for (_, t, most) in self.gauges() {
            let next = w + if w > 0.0 { u.s(SM) } else { 0.0 } + u.s(GLYPH) + u.s(XS) + Self::gauge_wide(u, &t, most);
            if next > room {
                break;
            }
            w = next;
        }
        w
    }

    fn playing(&self) -> &str {
        self.media.as_ref().map_or("Nothing Playing", |p| p.text.as_str())
    }

    /// How wide it wants to be, None when it does not show.
    fn wants(&self, u: &Ui, m: &Motion, w: Widget) -> Option<f32> {
        Some(match w {
            Widget::One(id) => {
                let (g, label, _) = self.look(id, u.p)?;
                self.wide(u, g, &label)
            }
            // Room for four workspaces at least, so that what follows does not move each time one comes.
            Widget::Spaces => (m.pills.iter().map(|p| round(p.now) + u.s(XS).min(round(p.now))).sum::<f32>() - u.s(XS)).max(round(u.s(PILL * prefs::num(S::PillSize)) * 5.2 + u.s(XS) * 3.0)),
            Widget::Tray if self.tray.is_empty() => return None,
            Widget::Tray => self.tray.len() as f32 * (u.s(GLYPH) + u.s(prefs::num(S::BarGap))) - u.s(prefs::num(S::BarGap)),
            Widget::Media if self.media.is_none() && prefs::on(S::TuneIdle) => return None,
            Widget::Media => (u.wide(face(), words(), self.playing()) + u.s(GLYPH) + u.s(XS)).min(u.s(prefs::num(S::TuneWide))),
            Widget::Monitor => {
                let g = self.gauges();
                if g.is_empty() {
                    return None;
                }
                g.iter().map(|(_, t, most)| u.s(GLYPH) + u.s(XS) + Self::gauge_wide(u, t, most)).sum::<f32>() + u.s(SM) * (g.len() - 1) as f32
            }
        })
    }

    /// `b` as wide as the bar with its flares.
    pub fn draw(&self, u: &mut Ui, b: R, spaces: &Spaces, m: &mut Motion, pics: &mut dyn Pictures) {
        let (form, f) = form();
        let f = u.s(f);
        shape(&mut u.c, b, f, form, u.p.surface, prefs::num(S::BarAlpha));
        let line = u.outline(S::BarEdge);
        if line > 0.0 {
            rim(&mut u.c, b, f, form, line, u.p.edge(S::BarEdgeInk));
        }
        let side = u.s(prefs::num(S::BarPad)) + if form == Form::Flared { f } else { 0.0 };
        // What is on the bar has its own scale.
        u.k *= prefs::num(S::BarScale);
        let caps = if prefs::on(S::Capsules) { u.s(prefs::num(S::CapPad)) } else { 0.0 };
        let gap = u.s(prefs::num(S::BarGap));
        m.step(spaces, u);

        let mut lanes = [S::Start, S::Middle, S::End].map(|l| prefs::list(l).iter().filter_map(|n| named(n)).filter_map(|w| Some((w, self.wants(u, m, w)? + 2.0 * caps))).collect::<Vec<_>>());
        let long = |l: &[(Widget, f32)]| l.iter().map(|w| w.1 + gap).sum::<f32>();
        // The middle never moves; the media text gives way to it.
        let middle = (long(&lanes[1]) - gap).max(0.0);
        let from = round(b.cx() - middle / 2.0);
        let (left, right) = (b.x + side + long(&lanes[0]), b.right() - side - long(&lanes[2]));
        let lack = [left + u.s(LG) - from, 0.0, (from + middle).max(left) + u.s(LG) - right];
        for (l, lack) in lanes.iter_mut().zip(lack) {
            // The media text gives way first, then the monitor drops its last gauges.
            let (mut lack, least) = (lack, 2.0 * (u.s(GLYPH) + u.s(XS)) + 2.0 * caps);
            if let Some(w) = l.iter_mut().find(|w| w.0 == Widget::Media).filter(|_| lack > 0.0) {
                let before = w.1;
                w.1 -= lack;
                // Too small, it goes, and leaves its room and its gap.
                lack = if w.1 > least { 0.0 } else { lack - before - gap };
            }
            if let Some(w) = l.iter_mut().find(|w| w.0 == Widget::Monitor).filter(|_| lack > 0.0) {
                w.1 = self.fits(u, w.1 - lack - 2.0 * caps) + 2.0 * caps;
            }
            l.retain(|w| w.0 != Widget::Media || w.1 > least);
        }
        // Each from its own end, so that a change on one side moves nothing on the other.
        let mut x = b.x + side;
        for (w, wide) in &lanes[0] {
            self.widget(u, m, &b, x, *wide, *w, spaces, caps, pics);
            x += wide + gap;
        }
        let mut x = from;
        for (w, wide) in &lanes[1] {
            self.widget(u, m, &b, x, *wide, *w, spaces, caps, pics);
            x += wide + gap;
        }
        let mut x = b.right() - side;
        for (w, wide) in lanes[2].iter().rev() {
            self.widget(u, m, &b, x - wide, *wide, *w, spaces, caps, pics);
            x -= wide + gap;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn widget(&self, u: &mut Ui, m: &Motion, b: &R, x: f32, wide: f32, w: Widget, spaces: &Spaces, caps: f32, pics: &mut dyn Pictures) {
        if prefs::on(S::Capsules) {
            let h = capsule(b.h);
            let (q, rad) = (r(x, round(b.cy() - h / 2.0), wide, h), rounded(u, h).min(wide / 2.0));
            u.c.fill(q, rad, u.p.chosen(S::CapFill).unwrap_or(u.p.surface_container), prefs::num(S::CapAlpha));
            let line = u.outline(S::CapLine);
            if let Some(c) = u.p.chosen(S::CapEdge).filter(|_| line > 0.0) {
                u.c.border(q, rad, line, c, 1.0);
            }
        }
        let (x, wide) = (x + caps, wide - 2.0 * caps);
        let (size, gap) = (u.s(GLYPH), u.s(prefs::num(S::BarGap)));
        match w {
            Widget::One(id) => {
                let Some((g, label, ink)) = self.look(id, u.p) else { return };
                self.item(u, m, b, x, id, g, &label, ink);
                if id == BELL && self.unread && !self.quiet {
                    let d = u.s(6.0);
                    u.c.fill(r(x + size - d, round(b.cy() - size / 2.0), d, d), d / 2.0, u.p.primary, 1.0);
                }
            }
            Widget::Spaces => {
                let (pill, mut x, mut i) = (u.s(PILL * prefs::num(S::PillSize)), x, 0);
                let role = |s: S| u.p.chosen(s).unwrap_or(u.p.secondary);
                let (on, used, free) = (role(S::PillOn), role(S::PillUsed), role(S::PillFree));
                for p in &m.pills {
                    // The place among those that stay; one that is gone has none.
                    let n = if p.gone { usize::MAX } else { i };
                    i += !p.gone as usize;
                    let (w, id) = (round(p.now), Id(SPACE, n as u32));
                    if w < 1.0 {
                        continue;
                    }
                    // Growing or shrinking from nothing: as round as it is high, and as faint as it is small.
                    let (h, seen) = (pill.min(w), (w / pill).min(1.0));
                    let q = r(x, round(b.cy() - h / 2.0), w, h);
                    let i = n;
                    let (fill, alpha) = match i {
                        _ if i >= spaces.count => (free, 0.55),
                        _ if i == spaces.shown && (spaces.focused || !prefs::on(S::PillHere)) => (on, 1.0),
                        _ if u.hot == Some(id) => (u.p.hover, 1.0),
                        _ if i == spaces.shown || spaces.used >> i & 1 != 0 => (used, 1.0),
                        _ => (free, 0.55),
                    };
                    u.c.fill(q, h / 2.0, fill, alpha * seen);
                    if seen > 0.6 && i < spaces.count && prefs::on(S::PillLabels) {
                        u.centred(Face::Bold, MINI, &format!("{}", i + 1), q.cx(), q.cy(), w, u.p.surface, (seen - 0.6) / 0.4);
                    }
                    if i < spaces.count {
                        u.hit(r(q.x - u.s(2.0), b.y, w + u.s(4.0), b.h), id);
                    }
                    x += w + u.s(XS).min(w);
                }
            }
            Widget::Tray => {
                let mut x = x + wide;
                for (n, pic) in self.tray.iter().enumerate() {
                    let id = Id(TRAY, n as u32);
                    let q = r(x - size, round(b.cy() - size / 2.0), size, size);
                    self.glow(u, m, b, q.x, q.right(), id);
                    if let Some(p) = pics.get(*pic, size as i32) {
                        u.c.picture(p, q, 0.0, 1.0);
                    }
                    x -= size + gap;
                }
            }
            Widget::Media => {
                let (icon, colour) = match &self.media {
                    Some(p) => (icons::DISC, if p.playing { inks(u.p).0 } else { u.p.on_surface_variant }),
                    None => (icons::MUSIC_OFF, u.p.on_surface_variant),
                };
                let lead = size + u.s(XS);
                self.glow(u, m, b, x, x + wide, MEDIA);
                let q = r(x, round(b.cy() - size / 2.0), size, size);
                match self.media.as_ref().filter(|_| !prefs::on(S::TuneArt)).and_then(|p| pics.get(p.art, size as i32)) {
                    Some(p) => u.c.picture(p, q, size / 2.0, 1.0),
                    None => u.icon(icon, GLYPH, q.cx(), b.cy(), u.p.on_surface_variant, 1.0),
                }
                u.label(face(), words(), self.playing(), x + lead, b.cy(), wide - lead, colour, 1.0);
            }
            Widget::Monitor => {
                self.glow(u, m, b, x, x + wide, MONITOR);
                let mut at = x;
                for (g, t, most) in self.gauges() {
                    if at + u.s(GLYPH) + u.s(XS) + Self::gauge_wide(u, &t, most) > x + wide + 0.5 {
                        break;
                    }
                    let (ink, lead) = if g == icons::APP_WINDOW { (u.p.primary, u.p.primary) } else { inks(u.p) };
                    u.icon(g, GLYPH, at + u.s(GLYPH) / 2.0, b.cy(), lead, 1.0);
                    at += u.s(GLYPH) + u.s(XS);
                    let w = Self::gauge_wide(u, &t, most);
                    u.label(face(), words(), &t, at, b.cy(), w + 1.0, ink, 1.0);
                    at += w + u.s(SM);
                }
            }
        }
    }

    fn wide(&self, u: &Ui, g: Option<char>, label: &str) -> f32 {
        let a = if g.is_some() { u.s(GLYPH) } else { 0.0 };
        let b = u.wide(face(), words(), label);
        a + b + if a > 0.0 && b > 0.0 { u.s(XS) } else { 0.0 }
    }

    /// The light under what the pointer is on, and the place to click: from the middle of one gap to the next.
    fn glow(&self, u: &mut Ui, m: &Motion, b: &R, x: f32, end: f32, id: Id) {
        let (pad, h, gap) = (u.s(PAD), capsule(b.h), u.s(prefs::num(S::BarGap)));
        if prefs::on(S::BarGlow) {
            u.c.fill(r(x - pad, round(b.cy() - h / 2.0), end - x + 2.0 * pad, h), rounded(u, h), inks(u.p).0, 0.1 * m.light(id));
        }
        u.hit(r(x - gap / 2.0, b.y, end - x + gap, b.h), id);
    }

    /// An icon and its label from `x`.
    #[allow(clippy::too_many_arguments)]
    fn item(&self, u: &mut Ui, m: &Motion, b: &R, x: f32, id: Id, g: Option<char>, label: &str, ink: u32) {
        let end = x + self.wide(u, g, label);
        self.glow(u, m, b, x, end, id);
        // A colour that means something stays.
        let (ink, lead) = if ink == u.p.on_surface { inks(u.p) } else { (ink, ink) };
        let mut at = x;
        if let Some(g) = g {
            u.icon(g, GLYPH, x + u.s(GLYPH) / 2.0, b.cy(), lead, 1.0);
            at += u.s(GLYPH) + u.s(XS);
        }
        if !label.is_empty() {
            u.label(face(), words(), label, at, b.cy(), end - at + 1.0, ink, 1.0);
        }
    }
}

/// How high the light under a widget is.
fn capsule(h: f32) -> f32 {
    round(h * prefs::num(S::CapTall)).max(1.0)
}

/// The corners of a capsule this high.
fn rounded(u: &Ui, h: f32) -> f32 {
    let v = prefs::num(S::CapRound);
    if v >= PILL_ROUND { h / 2.0 } else { u.s(v).min(h / 2.0) }
}
