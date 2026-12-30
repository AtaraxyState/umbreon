//! Umbriel's `config.toml`, read as it is, and `windows.toml` for what only makes sense on Windows.
//!
//! Nothing here is fatal except broken TOML: an unknown key, action or shortcut is listed in `Config::skipped`.
#![cfg_attr(not(test), no_std)]
extern crate alloc;

mod pattern;
pub use pattern::Pattern;

use alloc::borrow::Cow;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use strip_core::world::{Act, Dir, Rules};
use toml::de::{DeTable, DeValue};

pub const SHIFT: u8 = 1;
pub const CTRL: u8 = 2;
pub const ALT: u8 = 4;
pub const WIN: u8 = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    /// A Windows virtual-key code.
    Vk(u16),
    WheelUp,
    WheelDown,
    /// Of the screen. They have no virtual-key code.
    Brighter,
    Darker,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Do {
    Act(Act),
    Spawn(String),
    /// One of Noctalia's commands, or the magnifier, for the bar: "panel-toggle launcher".
    Shell(String),
    Close,
    /// Leaves Umbreon; Windows itself stays up. Asks first, unless true.
    Quit(bool),
    /// Opens or closes the list of shortcuts; None does whichever it is not.
    Keys(Option<bool>),
    /// The program believes it is full screen, and stays in its place.
    Windowed,
    /// Opens or closes the overview; None does whichever it is not.
    Over(Option<bool>),
    /// Stops grabbing keys until pressed again.
    PassKeys,
    Reload,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Bind {
    pub mods: u8,
    pub key: Key,
    pub what: Do,
    pub repeat: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    pub right: bool,
    pub bottom: bool,
    pub center: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Rule {
    app: Option<Pattern>,
    title: Option<Pattern>,
    pub float: Option<bool>,
    pub size: Option<(i32, i32)>,
    pub place: Option<Place>,
    pub focus: Option<bool>,
    pub pinned: Option<bool>,
    pub max: Option<bool>,
    pub full: Option<bool>,
    /// Going full screen by itself, it stays in its place.
    pub windowed: Option<bool>,
    pub extent: Option<f64>,
    pub output: Option<String>,
    pub workspace: Option<usize>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub rules: Rules,
    pub binds: Vec<Bind>,
    pub windows: Vec<Rule>,
    /// Linux app id -> Windows program, from `windows.toml`.
    pub apps: Vec<(String, String)>,
    /// Programs that are never touched.
    pub ignore: Vec<String>,
    /// Show Umbreon's bar and hide Windows' taskbar.
    pub bar: bool,
    /// Ask Windows for administrator rights at start. Without them, an administrator window in front stops the mouse and keys.
    pub admin: bool,
    /// Take away the title bars Windows draws, except from these programs.
    pub no_titles: bool,
    /// The mouse crosses from one monitor to the next in a straight line, by their real sizes.
    pub seamless_mouse: bool,
    /// Their diagonals from left to right, in tenths of an inch. Empty or 0: what the monitor says.
    pub monitor_sizes: Vec<u32>,
    pub titles: Vec<String>,
    /// Colours of the focused and other windows' borders, 0xRRGGBB.
    pub focused: u32,
    pub unfocused: u32,
    /// What happens when the mouse stays in a corner of a monitor: which one (top left, top right, bottom left, bottom right),
    /// after how many milliseconds.
    pub corners: Vec<(usize, u32, Do)>,
    /// Shortcuts as they are written: "Mod+Q", "window-close".
    pub written: Vec<(String, String)>,
    /// Shows them when it starts.
    pub sheet: bool,
    /// Turns NumLock on when it starts.
    pub num: bool,
    /// Started once with the session.
    pub start: Vec<String>,
    /// Umbriel's own boxes: background, text, faint text, first and second accents, error.
    pub colours: [Option<u32>; 6],
    pub skipped: Vec<String>,
}

type Table<'a> = DeTable<'a>;

fn get<'a, 'b>(t: &'b Table<'a>, path: &str) -> Option<&'b DeValue<'a>> {
    let mut parts = path.split('.');
    let mut v = t.get(parts.next()?)?.get_ref();
    for p in parts {
        v = v.as_table()?.get(p)?.get_ref();
    }
    Some(v)
}

fn number(v: &DeValue) -> Option<f64> {
    match v {
        DeValue::Integer(i) => i.as_str().parse().ok(),
        DeValue::Float(f) => f.as_str().parse().ok(),
        _ => None,
    }
}

fn text<'b>(v: &'b DeValue) -> Option<&'b str> {
    v.as_str()
}

fn color(s: &str) -> Option<u32> {
    let h = s.strip_prefix('#')?;
    u32::from_str_radix(h.get(..6)?, 16).ok()
}

/// The key of a shortcut made of Win alone, which counts when it goes up with nothing pressed in between.
pub const ALONE: Key = Key::Vk(0x5B);

/// "Mod+Shift+Left" -> modifiers and key. None for keys Windows has no equivalent for.
pub fn chord(s: &str) -> Option<(u8, Key)> {
    let mut mods = 0;
    let mut key = None;
    for part in s.split('+') {
        let p = part.trim();
        match p.to_ascii_lowercase().as_str() {
            "mod" | "super" | "logo" | "win" => mods |= WIN,
            "shift" => mods |= SHIFT,
            "ctrl" | "control" => mods |= CTRL,
            "alt" => mods |= ALT,
            low => key = Some(vk(low)?),
        }
    }
    match key {
        None if mods == WIN => Some((WIN, ALONE)),
        k => Some((mods, k?)),
    }
}

/// Key names are XKB's; the codes are Windows' for the same key on a US keyboard.
fn vk(k: &str) -> Option<Key> {
    let b = k.as_bytes();
    if let [c] = b {
        if c.is_ascii_alphanumeric() {
            return Some(Key::Vk(c.to_ascii_uppercase() as u16));
        }
    }
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&n).then_some(Key::Vk(0x6F + n));
    }
    Some(Key::Vk(match k {
        "wheelup" => return Some(Key::WheelUp),
        "wheeldown" => return Some(Key::WheelDown),
        "xf86monbrightnessup" => return Some(Key::Brighter),
        "xf86monbrightnessdown" => return Some(Key::Darker),
        "backspace" => 0x08,
        "tab" => 0x09,
        "return" | "enter" => 0x0D,
        "escape" | "esc" => 0x1B,
        "space" => 0x20,
        "page_up" | "prior" | "pageup" => 0x21,
        "page_down" | "next" | "pagedown" => 0x22,
        "end" => 0x23,
        "home" => 0x24,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "print" => 0x2C,
        "insert" => 0x2D,
        "delete" => 0x2E,
        "xf86audiomute" => 0xAD,
        "xf86audiolowervolume" => 0xAE,
        "xf86audioraisevolume" => 0xAF,
        "xf86audionext" => 0xB0,
        "xf86audioprev" => 0xB1,
        "xf86audiostop" => 0xB2,
        "xf86audioplay" => 0xB3,
        "semicolon" => 0xBA,
        "equal" | "plus" => 0xBB,
        "comma" => 0xBC,
        "minus" => 0xBD,
        "period" => 0xBE,
        "slash" => 0xBF,
        "grave" => 0xC0,
        "bracketleft" => 0xDB,
        "backslash" => 0xDC,
        "bracketright" => 0xDD,
        "apostrophe" => 0xDE,
        _ => return None,
    }))
}

/// An Umbriel action. None when Umbreon has no such thing (yet).
pub fn action(s: &str) -> Option<Do> {
    let s = s.trim();
    let (name, arg) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    let arg = arg.trim();
    let dir = |d: &str| match d {
        "left" => Some(Dir::Left),
        "right" => Some(Dir::Right),
        "up" => Some(Dir::Up),
        "down" => Some(Dir::Down),
        _ => None,
    };
    let frac = || arg.parse::<f64>().ok();
    // Every workspace is numbered per monitor here, so `--index 3` and a bare 3 are the same.
    let index = || arg.split_whitespace().filter(|a| !a.starts_with("--")).find_map(|a| a.parse::<usize>().ok()).filter(|n| *n > 0);
    let act = match name {
        "spawn" => return (!arg.is_empty()).then(|| Do::Spawn(arg.to_string())),
        // As it is typed on Linux.
        "noctalia" => return shell(s).map(|s| Do::Shell(s.into())),
        "window-close" => return Some(Do::Close),
        "session-quit" => return Some(Do::Quit(arg == "skip-confirmation")),
        "window-toggle-windowed-fullscreen" => return Some(Do::Windowed),
        "cheatsheet-toggle" => return Some(Do::Keys(None)),
        "cheatsheet-open" => return Some(Do::Keys(Some(true))),
        "cheatsheet-close" => return Some(Do::Keys(Some(false))),
        "shortcuts-inhibit-toggle" => return Some(Do::PassKeys),
        "overview-toggle" => return Some(Do::Over(None)),
        "zoom-in" | "zoom-out" | "zoom-reset" => return Some(Do::Shell(name.into())),
        "overview-open" => return Some(Do::Over(Some(true))),
        "overview-close" => return Some(Do::Over(Some(false))),
        "config-reload" => return Some(Do::Reload),
        "window-focus-next" => Act::FocusNext(1),
        "window-focus-previous" => Act::FocusNext(-1),
        "window-focus-last" => Act::FocusLast,
        "window-focus-switch-floating" => Act::SwitchFloating,
        "column-focus-first" => Act::FocusFirstColumn,
        "column-focus-last" => Act::FocusLastColumn,
        "column-focus-tab-next" => Act::FocusTab(1),
        "column-focus-tab-previous" => Act::FocusTab(-1),
        "column-toggle-tabbed" => Act::ToggleTabbed,
        "column-center" | "window-center" => Act::Center,
        "window-cycle-primary-extent" => Act::Cycle(1),
        "window-cycle-primary-extent-back" => Act::Cycle(-1),
        "window-modify-primary-extent" => Act::Width(frac()?),
        "window-set-primary-extent" => Act::SetWidth(frac()?),
        "window-modify-secondary-extent" => Act::Height(frac()?),
        "window-toggle-floating" => Act::ToggleFloating,
        "window-toggle-pinned" => Act::TogglePinned,
        "window-toggle-maximize" => Act::ToggleMax,
        "window-toggle-maximize-to-edges" => Act::ToggleEdges,
        "window-toggle-fullscreen" => Act::ToggleFull,
        "workspace-switch" => Act::Workspace(index()?),
        "workspace-switch-next" => Act::WorkspaceStep(1),
        "workspace-switch-previous" => Act::WorkspaceStep(-1),
        "window-move-to-workspace" => Act::ToWorkspace(index()?),
        "window-move-to-workspace-next" => Act::ToWorkspaceStep(1),
        "window-move-to-workspace-previous" => Act::ToWorkspaceStep(-1),
        "window-move-to-scratchpad" => Act::ToScratch,
        "window-restore-from-scratchpad" => Act::FromScratch,
        "scratchpad-toggle" => Act::ToggleScratch,
        "scratchpad-focus-next" => Act::NextScratch,
        _ => {
            // The longer names first: `window-consume-from-left` also ends like `window-consume-left`.
            let families: [(&str, fn(Dir) -> Act); 8] = [
                ("window-focus-", Act::Focus),
                ("column-move-", Act::MoveColumn),
                ("window-move-to-output-", Act::ToOutput),
                ("window-move-", Act::MoveWindow),
                ("output-focus-", Act::FocusOutput),
                ("window-consume-from-", Act::ConsumeFrom),
                ("window-consume-or-expel-", Act::Expel),
                ("window-consume-", Act::Consume),
            ];
            families.iter().find_map(|(p, f)| Some(f(dir(name.strip_prefix(p)?)?)))?
        }
    };
    Some(Do::Act(act))
}

impl Default for Config {
    fn default() -> Self {
        Config {
            rules: Rules::default(),
            binds: Vec::new(),
            windows: Vec::new(),
            apps: Vec::new(),
            ignore: Vec::new(),
            admin: true,
            no_titles: true,
            seamless_mouse: true,
            monitor_sizes: Vec::new(),
            titles: Vec::new(),
            bar: true,
            // Umbriel's own.
            focused: 0x7aa3ff,
            unfocused: 0x292933,
            corners: Vec::new(),
            written: Vec::new(),
            sheet: true,
            num: true,
            start: Vec::new(),
            colours: [None; 6],
            skipped: Vec::new(),
        }
    }
}

/// A value of `flat`.
#[derive(Clone, PartialEq, Debug)]
pub enum Flat {
    On(bool),
    Num(f64),
    Text(String),
    List(Vec<String>),
}

/// Every value of a file and its place, the tables' names with dots between: "bar.default.thickness". What is neither a value
/// nor a list of words is left out. None: not a TOML file.
pub fn flat(file: &str) -> Option<Vec<(String, Flat)>> {
    fn walk(t: &Table, at: &str, out: &mut Vec<(String, Flat)>) {
        for (k, v) in t.iter() {
            let path = if at.is_empty() { k.get_ref().to_string() } else { format!("{at}.{}", k.get_ref()) };
            let v = match v.get_ref() {
                DeValue::Table(t) => {
                    walk(t, &path, out);
                    continue;
                }
                DeValue::Boolean(b) => Flat::On(*b),
                DeValue::String(s) => Flat::Text(s.to_string()),
                DeValue::Array(a) if a.iter().all(|v| v.get_ref().is_str()) => Flat::List(a.iter().filter_map(|v| text(v.get_ref()).map(|s| s.to_string())).collect()),
                v => match number(v) {
                    Some(n) => Flat::Num(n),
                    None => continue,
                },
            };
            out.push((path, v));
        }
    }
    let t = DeTable::parse(file).ok()?;
    let mut v = Vec::new();
    walk(t.get_ref(), "", &mut v);
    Some(v)
}

/// The same file with one value changed, everything else as it was: comments, order, spaces. `key` is outside of any table; it
/// is added at the top if it was not there.
pub fn with_key(file: &str, key: &str, value: &str) -> String {
    let end = if file.contains("\r\n") { "\r\n" } else { "\n" };
    let mut at = 0;
    for l in file.split_inclusive('\n') {
        let t = l.trim_start();
        if t.starts_with('[') {
            break;
        }
        let rest = t.strip_prefix(key).map(|r| r.trim_start());
        if let Some(old) = rest.and_then(|r| r.strip_prefix('=')) {
            let line = l.trim_end_matches(['\r', '\n']);
            // What is said after the value stays.
            let note = old.find('#').map_or(String::new(), |i| format!(" {}", old[i..].trim_end()));
            return format!("{}{key} = {value}{note}{}{}", &file[..at], &l[line.len()..], &file[at + l.len()..]);
        }
        at += l.len();
    }
    format!("{key} = {value}{end}{file}")
}

/// Diagonals in inches, in tenths: "27, 31.5" is 270 and 315. What is no size of a monitor is 0.
fn sizes(s: &str) -> Vec<u32> {
    if s.trim().is_empty() {
        return Vec::new();
    }
    let one = |p: &str| p.trim().trim_end_matches(['"', '\'', ' ']).parse::<f64>().ok().filter(|v| (5.0..=120.0).contains(v));
    s.split([',', ';']).map(|p| one(p).map_or(0, |v| (v * 10.0 + 0.5) as u32)).collect()
}

/// The files this one includes, in the order they are read.
pub fn includes(main: &str) -> Vec<String> {
    let Ok(t) = DeTable::parse(main) else { return Vec::new() };
    let list = |p: &str| get(t.get_ref(), p).and_then(|v| v.as_array()).into_iter().flat_map(|a| a.iter());
    let all = list("include.files").chain(list("include.optional.files"));
    all.filter_map(|v| text(v.get_ref()).map(|s| s.to_string())).collect()
}

impl Config {
    /// `files` are Umbriel's, as (name, text): the included ones first, since the file that includes them wins over them.
    /// `extra` is `windows.toml`. The error is one line: "config.toml:2:5: what".
    pub fn parse(files: &[(&str, &str)], extra: &str) -> Result<Config, String> {
        let read = |name: &str, s: &str| -> Result<(), String> {
            DeTable::parse(s).map(|_| ()).map_err(|e| {
                let before = &s[..e.span().map_or(0, |r| r.start.min(s.len()))];
                let (line, column) = (before.matches('\n').count() + 1, before.len() - before.rfind('\n').map_or(0, |n| n + 1) + 1);
                format!("{name}:{line}:{column}: {}", e.message().replace('\n', " "))
            })
        };
        for (name, text) in files {
            read(name, text)?;
        }
        read("windows.toml", extra)?;
        let Ok(extra) = DeTable::parse(extra) else { return Err("unreadable".into()) };
        let mut c = Config::default();
        c.windows_only(extra.get_ref());
        for t in files.iter().filter_map(|(_, t)| DeTable::parse(t).ok()) {
            c.main(t.get_ref(), extra.get_ref());
        }
        c.main(extra.get_ref(), extra.get_ref());
        Ok(c)
    }

    fn windows_only(&mut self, t: &Table) {
        // Noctalia's settings window is ours here, whatever the file says or not.
        self.apps.push(("dev.noctalia.Noctalia".into(), "umbreon.exe".into()));
        if let Some(DeValue::Table(a)) = get(t, "apps") {
            let pairs = a.iter().filter_map(|(k, v)| Some((k.get_ref().to_string(), text(v.get_ref())?.to_ascii_lowercase())));
            self.apps.extend(pairs);
        }
        if let Some(DeValue::Boolean(b)) = get(t, "no_titles") {
            self.no_titles = *b;
        }
        if let Some(DeValue::Boolean(b)) = get(t, "seamless_mouse") {
            self.seamless_mouse = *b;
        }
        if let Some(s) = get(t, "monitor_sizes").and_then(text) {
            self.monitor_sizes = sizes(s);
        }
        if let Some(DeValue::Boolean(b)) = get(t, "admin") {
            self.admin = *b;
        }
        if let Some(DeValue::Boolean(b)) = get(t, "bar") {
            self.bar = *b;
        }
        for (key, to) in [("ignore", &mut self.ignore), ("keep_titles", &mut self.titles)] {
            if let Some(DeValue::Array(a)) = get(t, key) {
                to.extend(a.iter().filter_map(|v| Some(text(v.get_ref())?.to_ascii_lowercase())));
            }
        }
    }

    fn main(&mut self, t: &Table, extra: &Table) {
        let int = |p: &str| get(t, p).and_then(number).map(|v| v as i32);
        if let Some(g) = int("layout.gap") {
            self.rules.gap = g.clamp(0, 200);
        }
        if let Some(b) = int("appearance.border_width") {
            self.rules.border = b.clamp(0, 50);
        }
        if let Some(DeValue::Boolean(b)) = get(t, "input.keyboard.numlock_toggle") {
            self.num = *b;
        }
        if let Some(DeValue::Boolean(b)) = get(t, "general.show_cheatsheet") {
            self.sheet = *b;
        }
        if let Some(DeValue::Array(a)) = get(t, "general.autostart") {
            self.start = a.iter().filter_map(|v| command(text(v.get_ref())?, extra)).collect();
        }
        for (key, slot) in ["background", "text_primary", "text_muted", "accent_primary", "accent_secondary", "error"].iter().zip(&mut self.colours) {
            *slot = get(t, &format!("colors.{key}")).and_then(text).and_then(color).or(*slot);
        }
        if let Some(DeValue::Array(a)) = get(t, "layout.extent_presets") {
            let p: Vec<f64> = a.iter().filter_map(|v| number(v.get_ref())).filter(|v| (0.1..=4.0).contains(v)).collect();
            if !p.is_empty() {
                self.rules.presets = p;
            }
        }
        if let Some(e) = get(t, "layout.scrolling.default_extent_fraction").and_then(number) {
            self.rules.extent = e.clamp(0.1, 4.0);
        }
        for (key, slot) in [("colors.border_focused", &mut self.focused), ("colors.border_unfocused", &mut self.unfocused)] {
            if let Some(v) = get(t, key).and_then(text).and_then(color) {
                *slot = v;
            }
        }
        for (n, name) in ["top_left", "top_right", "bottom_left", "bottom_right"].iter().enumerate() {
            let Some(DeValue::Table(c)) = get(t, &format!("hot_corners.{name}")) else { continue };
            self.corners.retain(|c| c.0 != n);
            if matches!(get(c, "enabled"), Some(DeValue::Boolean(false))) {
                continue;
            }
            let wait = get(c, "delay_ms").and_then(number).map_or(0, |v| v.clamp(0.0, 10_000.0) as u32);
            match get(c, "action").and_then(text).and_then(action) {
                Some(d) => self.corners.push((n, wait, d)),
                None => self.skipped.push(format!("hot_corners.{name}")),
            }
        }
        if let Some(DeValue::Table(k)) = get(t, "keybinds") {
            for (name, v) in k.iter() {
                self.bind(name.get_ref(), v.get_ref(), extra);
            }
        }
        if let Some(DeValue::Array(a)) = get(t, "window_rule") {
            for r in a.iter().filter_map(|v| v.get_ref().as_table()) {
                self.window_rule(r, extra);
            }
        }
    }

    fn bind(&mut self, name: &str, v: &DeValue, extra: &Table) {
        let (what, repeat) = match v {
            DeValue::Table(t) => {
                let repeat = get(t, "repeat").is_none_or(|r| !matches!(r, DeValue::Boolean(false)));
                (get(t, "action").and_then(text).unwrap_or(""), repeat)
            }
            v => (text(v).unwrap_or(""), true),
        };
        let Some((mods, key)) = chord(name) else {
            return self.skipped.push(format!("key {name}"));
        };
        // The last file to speak of a shortcut wins, and what was said of it before no longer matters.
        self.binds.retain(|b| (b.mods, b.key) != (mods, key));
        self.written.retain(|w| chord(&w.0) != Some((mods, key)));
        self.skipped.retain(|s| !s.strip_prefix(name).is_some_and(|r| r.starts_with(": ")));
        if what == "unbind" {
            return;
        }
        let says = (name.to_string(), what.to_string());
        let what = match action(what) {
            Some(Do::Spawn(cmd)) => match (command(&cmd, extra), shell(&cmd)) {
                (Some(cmd), _) => Do::Spawn(cmd),
                (None, Some(s)) if self.bar => Do::Shell(s.into()),
                _ => return self.skipped.push(format!("{name}: {cmd}")),
            },
            Some(d) => d,
            None => return self.skipped.push(format!("{name}: {what}")),
        };
        // Pressing these again and again by holding the key is never wanted.
        let once = |s: &str| !["volume-up", "volume-down", "brightness-up", "brightness-down"].iter().any(|n| s.starts_with(n));
        let repeat = repeat && !matches!(&what, Do::Shell(s) if once(s)) && !matches!(what, Do::Spawn(_) | Do::Close | Do::Windowed | Do::Over(_) | Do::Quit(_) | Do::Keys(_) | Do::PassKeys | Do::Reload);
        self.written.push(says);
        // Windows gives these keys to whatever plays, and knows more players than we do.
        if matches!(&what, Do::Shell(s) if s.starts_with("media ")) && mods == 0 && matches!(key, Key::Vk(0xB0..=0xB3)) {
            return;
        }
        self.binds.push(Bind { mods, key, what, repeat });
    }

    fn window_rule(&mut self, t: &Table, extra: &Table) {
        let mut r = Rule::default();
        if let Some(DeValue::Table(m)) = get(t, "match") {
            for (k, v) in m.iter() {
                let (k, v) = (k.get_ref().as_ref(), text(v.get_ref()));
                let slot = match k {
                    "app_id" => &mut r.app,
                    "title" => &mut r.title,
                    // A condition we cannot check must not match everything.
                    _ => return self.skipped.push(format!("window_rule match.{k}")),
                };
                match v.and_then(Pattern::new) {
                    Some(p) => *slot = Some(p),
                    None => return self.skipped.push(format!("window_rule match.{k} = {}", v.unwrap_or("?"))),
                }
            }
        }
        for (k, v) in t.iter() {
            let (k, v): (&Cow<str>, _) = (k.get_ref(), v.get_ref());
            let yes = v.as_bool();
            match k.as_ref() {
                "match" => {}
                "default_floating" => r.float = yes,
                "default_focused" => r.focus = yes,
                "default_pinned" => r.pinned = yes,
                "default_maximize" => r.max = yes,
                "default_fullscreen" => r.full = yes,
                "windowed_fullscreen" => r.windowed = yes,
                "default_scrolling_extent" => r.extent = number(v).map(|v| v.clamp(0.1, 4.0)),
                "default_workspace" => r.workspace = number(v).map(|v| v as usize),
                "default_output" => {
                    let name = text(v).unwrap_or("");
                    let here = get(extra, "outputs").and_then(|o| o.as_table()?.get(name)).and_then(|v| text(v.get_ref()));
                    r.output = Some(here.unwrap_or(name).to_string());
                }
                "default_floating_size_px" => {
                    let side = |s: &str| v.as_table().and_then(|t| get(t, s)).and_then(number).map(|v| v as i32);
                    r.size = side("width").zip(side("height"));
                }
                "default_position" => {
                    let t = v.as_table();
                    let side = |s: &str| t.and_then(|t| get(t, s)).and_then(number).map_or(0, |v| v as i32);
                    let a = t.and_then(|t| get(t, "anchor")).and_then(text).unwrap_or("top_left");
                    r.place = Some(Place {
                        x: side("x"),
                        y: side("y"),
                        right: a.contains("right"),
                        bottom: a.contains("bottom"),
                        center: a == "center",
                    });
                }
                // Looks, not placement: nothing to do on Windows.
                "blur" | "blur_optimized" | "opacity" | "shadow" | "corner_radius" | "border_width" => {}
                _ => self.skipped.push(format!("window_rule {k}")),
            }
        }
        self.windows.push(r);
    }

    /// All matching rules in order, later ones winning. `exe` is the program without its path, in lower case.
    pub fn rule_for(&self, exe: &str, class: &str, title: &str) -> Rule {
        let mut out = Rule::default();
        let stem = exe.strip_suffix(".exe").unwrap_or(exe);
        for r in &self.windows {
            let app = r.app.as_ref().is_none_or(|p| {
                let linux = self.apps.iter().filter(|(_, e)| e == exe).map(|(id, _)| id.as_str());
                [exe, stem, class].into_iter().chain(linux).any(|s| p.is_match(s))
            });
            if !app || r.title.as_ref().is_some_and(|p| !p.is_match(title)) {
                continue;
            }
            macro_rules! take { ($($f:ident)*) => { $( if r.$f.is_some() { out.$f = r.$f.clone(); } )* }; }
            take!(float size place focus pinned max full windowed extent output workspace);
        }
        out
    }
}

/// Noctalia's commands that Umbreon's bar knows. The keys of the others are left to Windows, which often does the same: Win+A,
/// the keys of a player.
fn shell(cmd: &str) -> Option<&str> {
    // The user's own scripts that we do ourselves, wherever they are.
    if cmd.starts_with(['/', '~']) {
        return cmd.rsplit('/').next().filter(|n| matches!(*n, "agent-screen" | "vpn-switch"));
    }
    let s = cmd.strip_prefix("noctalia msg ")?.trim();
    let mut p = s.split_whitespace();
    let (what, which) = (p.next()?, p.next().unwrap_or(""));
    match what {
        "panel-toggle" | "panel-open" if which == "launcher" => Some(s),
        "panel-toggle" | "panel-open" if matches!(which, "control-center" | "session" | "wallpaper" | "clipboard") => Some(s),
        "volume-up" | "volume-down" | "volume-mute" | "brightness-up" | "brightness-down" => Some(s),
        "screenshot-region" | "screenshot-fullscreen" | "color-pick" => Some(s),
        "theme-mode-set" | "theme-mode-toggle" | "color-scheme-set" => Some(s),
        "wallpaper-set" | "wallpaper-random" | "wallpaper-next" | "wallpaper-previous" => Some(s),
        "media" => matches!(which, "toggle" | "next" | "previous").then_some(s),
        "settings-open" | "settings-close" | "settings-toggle" => Some(s),
        _ => None,
    }
}

/// The Windows command for a Linux one: the whole line if `[commands]` has it, else its first word replaced.
fn command(cmd: &str, extra: &Table) -> Option<String> {
    let c = translated(cmd, extra)?;
    // Our file explorer is a choice: without it, what opens it opens Windows' own, in the same folder.
    let ours = !matches!(get(extra, "explorer"), Some(DeValue::Boolean(false)));
    match c.strip_prefix("umbreon.exe --explorer") {
        Some(rest) if !ours && (rest.is_empty() || rest.starts_with(' ')) => Some(format!("explorer.exe{rest}")),
        _ => Some(c),
    }
}

fn translated(cmd: &str, extra: &Table) -> Option<String> {
    let map = |s: &str| get(extra, "commands").and_then(|c| c.as_table()?.get(s)).and_then(|v| text(v.get_ref()));
    if let Some(c) = map(cmd) {
        return (!c.is_empty()).then(|| c.to_string());
    }
    let (first, rest) = cmd.split_once(' ').unwrap_or((cmd, ""));
    match map(first) {
        Some("") => None,
        Some(c) => Some(format!("{c} {rest}").trim().to_string()),
        // Neither Noctalia's commands nor Linux paths have a program to run on Windows.
        None => (first != "noctalia" && first != "umbriel" && !first.starts_with(['/', '~'])).then(|| cmd.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_and_back() {
        let t = "a = 1\n[bar.default]\nthickness = 34.5\nstart = [\"launcher\", \"clock\"]\n[shell]\ntime_format = \"{:%H:%M}\"\non = true\n";
        let mut v = flat(t).unwrap();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        let want = [("a", Flat::Num(1.0)), ("bar.default.start", Flat::List(vec!["launcher".into(), "clock".into()])), ("bar.default.thickness", Flat::Num(34.5)), ("shell.on", Flat::On(true)), ("shell.time_format", Flat::Text("{:%H:%M}".into()))];
        assert_eq!(v, want.map(|(p, f)| (String::from(p), f)));
        assert!(flat("a = [").is_none());
        assert_eq!(flat(""), Some(Vec::new()));
    }

    #[test]
    fn one_key_changes() {
        let t = "# mine\nadmin = true # keep\nbar=false\n\n[apps]\nbar = \"x\"\n";
        let on = with_key(t, "bar", "true");
        assert!(on.contains("# mine") && on.contains("[apps]\nbar = \"x\""), "{on}");
        assert_eq!(flat(&on).unwrap().iter().find(|f| f.0 == "bar").unwrap().1, Flat::On(true));
        let new = with_key(t, "no_titles", "false");
        assert_eq!(flat(&new).unwrap().iter().find(|f| f.0 == "no_titles").unwrap().1, Flat::On(false));
        assert_eq!(flat(&new).unwrap().len(), 4);
        assert_eq!(flat(&with_key("", "bar", "true")).unwrap(), [("bar".into(), Flat::On(true))]);
        // The file that comes with the program takes all of them.
        let own = include_str!("windows.toml");
        for k in ["bar", "admin", "no_titles", "seamless_mouse", "explorer"] {
            let f = with_key(own, k, "false");
            assert_eq!(flat(&f).unwrap().iter().find(|f| f.0 == k).unwrap().1, Flat::On(false), "{k}");
            assert_eq!(f.lines().filter(|l| l.trim_start().starts_with(&format!("{k} "))).count(), 1, "{k}");
        }
    }

    #[test]
    fn sizes_of_monitors() {
        assert_eq!(sizes("27, 31.5"), [270, 315]);
        assert_eq!(sizes(" 27\" ; x;0"), [270, 0, 0]);
        assert_eq!(sizes(" "), [0; 0]);
    }

    #[test]
    fn settings_window_commands() {
        assert_eq!(shell("noctalia msg settings-open bar"), Some("settings-open bar"));
        assert_eq!(shell("noctalia msg settings-toggle"), Some("settings-toggle"));
    }

    const MINE: &[(&str, &str)] =
        &[("linuxaudit.toml", include_str!("../tests/linuxaudit.toml")), ("config.toml", include_str!("../tests/umbriel.toml"))];
    const EXTRA: &str = include_str!("../tests/windows.toml");

    fn find<'a>(c: &'a Config, s: &str) -> Option<&'a Bind> {
        let (m, k) = chord(s).unwrap();
        c.binds.iter().find(|b| (b.mods, b.key) == (m, k))
    }

    #[test]
    fn the_real_file_loads_and_only_known_things_are_skipped() {
        let c = Config::parse(MINE, EXTRA).unwrap();
        assert_eq!((c.rules.gap, c.rules.border, c.rules.extent), (8, 2, 0.5));
        assert_eq!(c.rules.presets, [0.333, 0.5, 0.667]);
        let mut left: Vec<&str> = c.skipped.iter().map(|s| s.as_str()).collect();
        left.sort();
        assert_eq!(
            left,
            [
                "Ctrl+Shift+Escape: kitty -e btop",
                "Mod+G: /home/rain/.local/bin/game-mode-toggle",
                "Mod+S: noctalia msg panel-toggle rain/mediaserver:panel",
                "Mod+Shift+A: /home/rain/.local/bin/agent-voice",
                "Mod+Shift+D: kitty -e lazydocker",
            ]
        );
        // Everything else is bound. Mod+A is in both files.
        let written = MINE.iter().flat_map(|f| f.1.lines()).filter(|l| l.starts_with('"') && l.contains("\" = ")).count();
        assert_eq!(c.written.len(), written - 1 - left.len());
        // The three media keys are listed and left to Windows.
        assert_eq!(c.binds.len(), c.written.len() - 3);
        assert_eq!(includes(MINE[1].1), ["linuxaudit.toml", "outputs.toml"]);
    }

    /// What a new user starts from: all of it understood, and nobody's own monitors or programs in it.
    #[test]
    fn the_files_that_come_with_it_are_clean() {
        let (main, extra) = (include_str!("config.toml"), include_str!("windows.toml"));
        let c = Config::parse(&[("config.toml", main)], extra).unwrap();
        assert!(c.skipped.is_empty(), "{:?}", c.skipped);
        assert!(includes(main).is_empty() && c.start.is_empty() && c.sheet && c.bar);
        assert_eq!((c.rules.gap, c.rules.extent, c.windows.len()), (8, 0.5, 1));
        assert_eq!(find(&c, "Mod+E").map(|b| b.what.clone()), Some(Do::Spawn("umbreon.exe --explorer".into())));
        assert_eq!(find(&c, "Mod+Return").map(|b| b.what.clone()), Some(Do::Spawn("wt.exe".into())));
        for s in ["Mod+1", "Mod+Shift+9", "Mod+Left", "Mod+Ctrl+Alt+Right", "Mod+F", "Mod+Tab"] {
            assert!(find(&c, s).is_some(), "{s}");
        }
        for s in ["/home/", "rain", "DP-3", "wakfu"] {
            assert!(!main.contains(s) && !extra.contains(s), "{s}");
        }
    }

    #[test]
    fn binds_mean_what_umbriel_means() {
        let c = Config::parse(MINE, EXTRA).unwrap();
        let what = |s: &str| find(&c, s).map(|b| b.what.clone());
        assert_eq!(what("Mod+Left"), Some(Do::Act(Act::Focus(Dir::Left))));
        assert_eq!(what("XF86MonBrightnessUp"), Some(Do::Shell("brightness-up".into())));
        assert!(find(&c, "XF86MonBrightnessDown").unwrap().repeat);
        assert_eq!(what("Mod+Shift+Up"), Some(Do::Act(Act::MoveWindow(Dir::Up))));
        assert_eq!(what("Mod+Ctrl+Alt+Right"), Some(Do::Act(Act::ToOutput(Dir::Right))));
        assert_eq!(what("Mod+Ctrl+Comma"), Some(Do::Act(Act::ConsumeFrom(Dir::Left))));
        assert_eq!(what("Mod+Comma"), Some(Do::Act(Act::Consume(Dir::Left))));
        assert_eq!(what("Mod+Equal"), Some(Do::Act(Act::Width(0.02))));
        assert_eq!(what("Mod+Shift+9"), Some(Do::Act(Act::ToWorkspace(9))));
        assert_eq!(what("Mod+WheelUp"), Some(Do::Act(Act::Focus(Dir::Left))));
        assert_eq!(what("Mod+Return"), Some(Do::Spawn("wt.exe".into())));
        assert_eq!(what("Mod"), Some(Do::Shell("panel-toggle launcher".into())));
        assert_eq!(what("Mod+A"), Some(Do::Shell("panel-toggle launcher /ai".into())));
        assert_eq!(what("Mod+Alt+A"), Some(Do::Shell("agent-screen".into())));
        assert_eq!(what("Mod+N"), Some(Do::Shell("vpn-switch".into())));
        assert_eq!(what("Mod+Escape"), Some(Do::Quit(false)));
        // Noctalia is part of us; the rest is started under its Windows name.
        assert!(c.start.is_empty());
        let more = Config::parse(&[("config.toml", "[general]\nautostart = [\"noctalia\", \"kitty\", \"discord --start-minimized\"]")], EXTRA).unwrap();
        assert_eq!(more.start, ["wt.exe", "discord --start-minimized"]);
        assert_eq!(what("Mod+E"), Some(Do::Spawn("umbreon.exe --explorer".into())));
        assert_eq!(what("Mod+O"), Some(Do::Over(None)));
        assert_eq!(c.corners, [(0, 500, Do::Over(Some(true)))]);
        assert!(find(&c, "Mod+Left").unwrap().repeat && !find(&c, "Mod+M").unwrap().repeat && !find(&c, "Mod+Return").unwrap().repeat);
    }

    #[test]
    fn our_explorer_is_a_choice() {
        let open = |extra: &str| find(&Config::parse(MINE, extra).unwrap(), "Mod+E").map(|b| b.what.clone());
        assert_eq!(open(&with_key(EXTRA, "explorer", "true")), Some(Do::Spawn("umbreon.exe --explorer".into())));
        assert_eq!(open(&with_key(EXTRA, "explorer", "false")), Some(Do::Spawn("explorer.exe".into())));
        // A file from before this setting keeps ours; another program chosen by hand stays.
        assert_eq!(open("[commands]\n\"dolphin\" = \"umbreon.exe --explorer\"\n"), Some(Do::Spawn("umbreon.exe --explorer".into())));
        assert_eq!(open("explorer = false\n[commands]\n\"dolphin\" = \"files.exe\"\n"), Some(Do::Spawn("files.exe".into())));
        assert_eq!(open("explorer = false\n[commands]\n\"dolphin\" = \"umbreon.exe --explorer C:\\\\Jeux\"\n"), Some(Do::Spawn("explorer.exe C:\\Jeux".into())));
    }

    #[test]
    fn noctalias_commands_from_outside() {
        assert_eq!(action("noctalia msg panel-toggle control-center"), Some(Do::Shell("panel-toggle control-center".into())));
        assert_eq!((action("noctalia msg nope"), action("noctalia")), (None, None));
    }

    #[test]
    fn window_rules_combine() {
        let c = Config::parse(MINE, EXTRA).unwrap();
        let r = c.rule_for("firefox.exe", "MozillaWindowClass", "Picture-in-Picture");
        assert_eq!((r.float, r.max), (Some(true), Some(false)));
        assert_eq!(r.place, Some(Place { x: 20, y: 20, right: true, bottom: true, center: false }));
        assert_eq!(c.rule_for("firefox.exe", "MozillaWindowClass", "Mozilla Firefox"), Rule::default());
        assert_eq!(c.rule_for("wakfu.exe", "SunAwtFrame", "WAKFU").output.as_deref(), Some("primary"));
        let c = Config::parse(&[("config.toml", "[[window_rule]]\nmatch.is_dialog = true\ndefault_floating = true")], "").unwrap();
        assert!(c.windows.is_empty() && c.skipped == ["window_rule match.is_dialog"]);
    }

    #[test]
    fn mistakes_are_reported_not_fatal() {
        let c = Config::parse(&[("a", "[keybinds]\n\"Mod+Foo\" = \"window-close\"\n\"Mod+X\" = \"nope\"\n\"Mod+Q\" = \"window-close\"")], "").unwrap();
        assert_eq!((c.binds.len(), c.skipped.len()), (1, 2));
        let e = Config::parse(&[("config.toml", "a = 1\nb = = 2\n")], "").unwrap_err();
        assert!(e.starts_with("config.toml:2:5: "), "{e}");
        let c = Config::parse(&[("a", "[keybinds]\n\"Mod+Q\" = \"window-close\"")], "[keybinds]\n\"Mod+Q\" = \"unbind\"").unwrap();
        assert!(c.binds.is_empty());
    }
}
