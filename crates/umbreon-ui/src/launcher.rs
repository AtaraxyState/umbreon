//! The launcher: what was used lately, all programs by name or by category, and the providers behind "/": windows, panels,
//! wallpapers, session, calculator, emoji, and files, which Noctalia has not. The search field is at the bottom.
//!
//! It knows neither where programs come from nor how to start them: `apps`, `windows` and `files` are filled from outside,
//! and `Go::Do` says what was chosen.
use crate::canvas::*;
use crate::edit::*;
use crate::files::Hit;
use crate::font::Face;
use crate::num::*;
use crate::prefs::{self, S};
use crate::search::{NO, lower, score};
use crate::style::*;
use crate::ui::*;
use crate::{calc, icons};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

pub const HEIGHT: f32 = 620.0;

fn on_top() -> bool {
    prefs::pick(S::SearchAt) == 0
}
const TILE: f32 = 100.0;
const COLUMNS: usize = 5;
const WHEEL: f32 = 56.0;

const TAB: u16 = 1;
const ITEM: u16 = 2;
const FIELD: u16 = 3;
const CLEAR: u16 = 4;
const SCROLL: u16 = 5;
const GRID: u16 = 6;
const SETTINGS: u16 = 7;
const POWER: u16 = 8;
const SORT: u16 = 9;
const KIND: u16 = 10;
const MENU: u16 = 11;

/// The size of icons in the list, and how high a line is.
fn row() -> (f32, f32) {
    match (prefs::on(S::AppIcons), prefs::on(S::Compact)) {
        (true, false) => (40.0, 49.0),
        (true, true) => (28.0, 32.0),
        (false, false) => (0.0, 49.0),
        (false, true) => (0.0, 26.0),
    }
}

/// Names and icons of the categories, in the order `App::kind` counts.
pub const KINDS: [(char, &str); 9] = [
    (icons::WORLD, "Internet"),
    (icons::PLAYER_PLAY, "Multimedia"),
    (icons::CODE, "Development"),
    (icons::DEVICE_GAMEPAD_2, "Games"),
    (icons::PHOTO, "Graphics"),
    (icons::BRIEFCASE, "Office"),
    (icons::SCHOOL, "Education"),
    (icons::SETTINGS, "System"),
    (icons::TOOL, "Utilities"),
];
const EMOJI: &str = include_str!("../assets/emoji.txt");
/// Flags are left out: Windows has no drawings for them.
const EMOJI_KINDS: [(char, &str); 9] = [
    (icons::MOOD_SMILE, "People"),
    (icons::PAW, "Animals"),
    (icons::APPLE, "Food"),
    (icons::MAP, "Travel"),
    (icons::BALL_FOOTBALL, "Activity"),
    (icons::DEVICE_FLOPPY, "Objects"),
    (icons::AT, "Symbols"),
    (icons::FLAG, "Flags"),
    (icons::LEAF, "Nature"),
];
const NONE: u8 = 255;

#[derive(Clone, Default, Debug)]
pub struct App {
    /// What starts it, and what its use is counted under.
    pub id: String,
    pub name: String,
    pub about: String,
    /// Its program's name in lower case, without ".exe".
    pub exe: String,
    pub kind: u8,
}

#[derive(Clone, Debug)]
pub struct Window {
    pub id: isize,
    pub title: String,
    pub exe: String,
}

pub const SESSION: [(Session, char, &str, &str); 6] = [
    (Session::Lock, icons::LOCK, "Lock", "lock screen session verrouiller"),
    (Session::LogOut, icons::LOGOUT, "Log Out", "logout log out sign out exit session déconnexion"),
    (Session::Suspend, icons::SUSPEND, "Lock & Suspend", "lock and suspend sleep pause veille"),
    (Session::Reboot, icons::REBOOT, "Reboot", "reboot restart redémarrer"),
    (Session::ShutDown, icons::SHUTDOWN, "Shut Down", "shutdown shut down power off poweroff éteindre arrêter"),
    (Session::Quit, icons::X, "Quit Umbreon", "quit umbreon exit quitter"),
];

const PANELS: [(&str, char, &str); 4] = [
    ("clipboard", icons::CLIPBOARD, "Clipboard"),
    ("control-center", icons::ADJUSTMENTS, "Control Center"),
    ("session", icons::SHUTDOWN, "Session"),
    ("wallpaper", icons::WALLPAPER_SELECTOR, "Wallpaper"),
];

const PROVIDERS: [(&str, char, &str); 10] = [
    ("/wall", icons::WALLPAPER_SELECTOR, "Wallpaper"),
    ("/win", icons::APP_WINDOW, "Windows"),
    ("/pan", icons::RECTANGLE, "Panels"),
    ("/session", icons::SHUTDOWN, "Session"),
    ("/calc", icons::CALCULATOR, "Calculator"),
    ("/emo", icons::MOOD_SMILE_BEAM, "Emoji"),
    ("/ai", icons::SPARKLES, "Agent"),
    ("/dns", icons::WORLD, "DNS"),
    ("/vpn", icons::SHIELD_LOCK, "VPN"),
    ("/file", icons::FOLDER, "Files"),
];
/// What begins the names of providers: "/", or what someone types instead.
fn sign() -> char {
    prefs::text(S::Sign).chars().next().filter(char::is_ascii_punctuation).unwrap_or('/')
}

/// The name of a provider as it is typed.
fn signed(prefix: &str) -> String {
    alloc::format!("{}{}", sign(), prefix.trim_start_matches('/'))
}

/// What finds the DNS switch, besides its name.
const DNS_WORDS: &str = "cloudflare dns 1.1.1.1 box resolveur sites bloques bloque debloquer telechargement on off activer desactiver";

#[derive(Clone, Debug)]
struct Item {
    title: String,
    about: String,
    pic: Pic,
    icon: char,
    pinned: bool,
    what: What,
    kind: u8,
    score: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Recent,
    Pinned,
    All,
    Kinds,
}

/// The lists of all files: not looked at yet, being made, there, or not to be had.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lists {
    Unknown,
    Coming,
    There,
    None,
}

/// What a file looks like, from its ending.
pub(crate) fn icon_of(name: &str, folder: bool) -> char {
    if folder {
        return icons::FOLDER;
    }
    let end = lower(name.rsplit_once('.').map_or("", |e| e.1));
    match end.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" | "heic" | "avif" | "tif" | "tiff" | "psd" => icons::PHOTO,
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" | "m4v" => icons::MOVIE,
        "mp3" | "flac" | "wav" | "ogg" | "opus" | "m4a" | "aac" | "wma" => icons::MUSIC,
        "exe" | "msi" | "lnk" | "appx" | "msix" => icons::APP_WINDOW,
        "bat" | "cmd" | "ps1" | "sh" => icons::TERMINAL,
        "rs" | "c" | "h" | "cpp" | "hpp" | "cs" | "java" | "js" | "ts" | "py" | "lua" | "go" | "html" | "css" | "json" | "xml" | "toml" | "yml" | "yaml" => icons::CODE,
        "txt" | "md" | "pdf" | "doc" | "docx" | "odt" | "rtf" | "log" | "csv" | "xls" | "xlsx" | "ods" | "ppt" | "pptx" | "odp" | "epub" => icons::FILE_TEXT,
        "iso" | "img" | "vhd" | "vhdx" | "qcow2" => icons::DISC,
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "zst" | "cab" => icons::PACKAGE,
        _ => icons::FILE,
    }
}

/// How often each program was started, the last one first.
#[derive(Default, Debug)]
pub struct Usage(pub Vec<(String, u32)>);

impl Usage {
    pub fn record(&mut self, id: &str) {
        let n = self.0.iter().position(|u| u.0 == id).map_or(0, |i| self.0.remove(i).1);
        self.0.insert(0, (id.into(), n + 1));
    }
    fn count(&self, id: &str) -> f32 {
        self.0.iter().find(|u| u.0 == id).map_or(0.0, |u| u.1 as f32)
    }
}

pub struct Launcher {
    /// By name.
    pub apps: Vec<App>,
    pub windows: Vec<Window>,
    /// Pictures that can be put on the desktop. Looked for once `wants_files`.
    pub files: Vec<String>,
    /// Whether names are asked to Cloudflare, once known. Looked for once `wants_dns`.
    pub dns: Option<bool>,
    /// Private networks and whether each is on. Looked for once `wants_vpns`.
    pub vpns: Option<Vec<(String, bool)>>,
    /// The lists of all files, what was found in them, and for which words. See `seeks`.
    pub lists: Lists,
    hits: Vec<Hit>,
    sought: Option<String>,
    answered: bool,
    pub usage: Usage,
    pub pinned: Vec<String>,
    pub grid: bool,
    pub by_use: bool,
    /// `usage`, `pinned`, `grid` or `by_use` changed: to be saved.
    pub changed: bool,
    pub field: Field,
    focus: bool,
    tab: Tab,
    kind: u8,
    session: bool,
    /// The provider whose results are shown, and the category chosen among them.
    prefix: Option<&'static str>,
    items: Vec<Item>,
    selected: usize,
    scroll: f32,
    /// Where the list was when it began to scroll by itself.
    from: f32,
    rolling: Move,
    /// Results sliding in: from the right (1) or the left (-1).
    slide: (f32, Move),
    /// Right-click menu: which item, where.
    menu: Option<(usize, f32, f32)>,
    drag: Option<f32>,
    area: R,
    k: f32,
    blink: f32,
}

impl Default for Launcher {
    fn default() -> Self {
        Self::new()
    }
}

impl Launcher {
    pub fn new() -> Launcher {
        Launcher {
            apps: Vec::new(),
            windows: Vec::new(),
            files: Vec::new(),
            dns: None,
            vpns: None,
            lists: Lists::Unknown,
            hits: Vec::new(),
            sought: None,
            answered: false,
            usage: Usage::default(),
            pinned: Vec::new(),
            grid: false,
            by_use: true,
            changed: false,
            field: Field::default(),
            focus: true,
            tab: Tab::All,
            kind: 0,
            session: false,
            prefix: None,
            items: Vec::new(),
            selected: 0,
            scroll: 0.0,
            from: 0.0,
            rolling: Move::default(),
            slide: (0.0, Move::default()),
            menu: None,
            drag: None,
            area: R::default(),
            k: 1.0,
            blink: 0.0,
        }
    }

    // ---- what is listed ----

    pub fn wants_files(&self) -> bool {
        self.prefix == Some("/wall") && self.files.is_empty()
    }

    pub fn wants_dns(&self) -> bool {
        self.dns.is_none() && self.items.iter().any(|i| i.what == What::Dns)
    }

    pub fn wants_vpns(&self) -> bool {
        self.prefix == Some("/vpn") && self.vpns.is_none()
    }

    pub fn in_files(&self) -> bool {
        self.prefix == Some("/file")
    }

    fn words(&self) -> &str {
        self.field.text.trim_start().get(5..).unwrap_or("").trim()
    }

    /// Words to look for among the files, once. `answered` takes what was found.
    pub fn seeks(&mut self) -> Option<String> {
        let q = String::from(self.words());
        if !self.in_files() || self.lists != Lists::There || self.sought.as_ref() == Some(&q) {
            return None;
        }
        self.sought = Some(q.clone());
        self.answered = q.is_empty();
        (!q.is_empty()).then_some(q)
    }

    pub fn answered(&mut self, q: String, v: Vec<Hit>) {
        if self.sought == Some(q) {
            // Up to date again while it was read: the line chosen stays.
            let same = v == self.hits;
            (self.hits, self.answered) = (v, true);
            if !same {
                self.list();
            }
        }
    }

    /// The lists changed.
    pub fn seek_again(&mut self) {
        self.sought = None;
    }

    pub fn forget_files(&mut self) {
        (self.lists, self.hits, self.sought, self.answered) = (Lists::Unknown, Vec::new(), None, false);
    }

    fn recent(&self) -> impl Iterator<Item = &App> {
        let most = if prefs::on(S::TrackUsage) { 20 } else { 0 };
        self.usage.0.iter().take(most).filter_map(|(id, _)| self.apps.iter().find(|a| &a.id == id))
    }

    fn tabs(&self) -> Vec<Tab> {
        let mut t = Vec::new();
        if self.recent().next().is_some() {
            t.push(Tab::Recent);
        }
        if self.apps.iter().any(|a| self.pinned.contains(&a.id)) {
            t.push(Tab::Pinned);
        }
        t.push(Tab::All);
        if !self.kinds().is_empty() {
            t.push(Tab::Kinds);
        }
        t
    }

    /// Categories with at least one program.
    fn kinds(&self) -> Vec<u8> {
        (0..KINDS.len() as u8).filter(|k| self.apps.iter().any(|a| a.kind == *k)).collect()
    }

    /// Opened, with something already typed: "/emo".
    pub fn begin(&mut self, context: &str, now: f32) {
        self.field.set(&if context.starts_with('/') { signed(context) } else { context.into() });
        if !context.is_empty() {
            self.field.insert(" ");
        }
        (self.focus, self.session, self.menu, self.drag, self.blink) = (true, false, None, None, now);
        // Else what was chosen among the results of the last time would still hold.
        self.prefix = None;
        // The one chosen, or the next one with something in it.
        let first = [Tab::Recent, Tab::Pinned, Tab::All, Tab::Kinds][prefs::pick(S::View).min(3)];
        self.tab = if self.tabs().contains(&first) { first } else { self.tabs()[0] };
        self.kind = self.kinds().first().copied().unwrap_or(0);
        self.rolling = Move::default();
        self.slide.1 = Move::default();
        self.list();
    }

    fn app_item(&self, n: usize, score: f32) -> Item {
        let a = &self.apps[n];
        Item {
            title: a.name.clone(),
            about: a.about.clone(),
            pic: Pic::App(n as u32),
            icon: icons::APP_WINDOW,
            pinned: self.pinned.contains(&a.id),
            what: What::App(a.id.clone()),
            kind: a.kind,
            score,
        }
    }

    fn plain(title: &str, about: &str, icon: char, what: What, score: f32) -> Item {
        Item { title: title.into(), about: about.into(), pic: Pic::None, icon, pinned: false, what, kind: NONE, score }
    }

    /// The same list again, because the programs or windows changed.
    pub fn refresh(&mut self) {
        let (at, scroll) = (self.selected, self.scroll);
        self.list();
        self.selected = at.min(self.items.len().saturating_sub(1));
        self.scroll = scroll.min(self.reach());
    }

    fn list(&mut self) {
        let mut typed = lower(self.field.text.trim_start());
        if let Some(rest) = typed.strip_prefix(sign()) {
            typed = alloc::format!("/{rest}");
        } else if typed.starts_with('/') {
            // Only a character, then.
            typed.insert(0, ' ');
        }
        let was = self.prefix;
        let begins = |p: &str| typed.strip_prefix(p).map(|r| String::from(r.trim()));
        let hit = PROVIDERS.iter().find_map(|p| begins(p.0).map(|r| (p.0, r)));
        self.prefix = if self.session { Some("/session") } else { hit.as_ref().map(|h| h.0) };
        if !typed.is_empty() {
            self.tab = Tab::All;
        }
        if self.prefix != was {
            self.kind = if self.prefix.is_some() { NONE } else { self.kinds().first().copied().unwrap_or(0) };
        }
        let q = hit.map_or_else(|| typed.trim().into(), |h| h.1);
        let mut v = Vec::new();
        match self.prefix {
            Some(p) => {
                self.provider(p, if self.session { "" } else { &q }, &mut v);
                if self.kind != NONE {
                    v.retain(|i| i.kind == self.kind);
                }
            }
            None if typed.starts_with('/') => {
                let q = q.trim_start_matches('/').trim();
                for (prefix, icon, name) in PROVIDERS {
                    let s = score(q, &lower(&alloc::format!("{name} {prefix}")));
                    if s > NO {
                        v.push(Self::plain(name, &signed(prefix), icon, What::Prefix(prefix), s));
                    }
                }
            }
            None if !typed.is_empty() => {
                self.found(&q, &mut v);
                if q.chars().count() >= 2 {
                    self.provider("/session", &q, &mut v);
                    self.provider("/dns", &q, &mut v);
                }
                if let Some(a) = calc::answer(&q) {
                    v.push(Self::plain(&alloc::format!("= {a}"), self.field.text.trim(), icons::CALCULATOR, What::Copy(a), 1e6));
                }
                v.truncate(50);
            }
            None => {
                let use_of = |n: usize| if self.by_use { self.usage.count(&self.apps[n].id) } else { 0.0 };
                match self.tab {
                    Tab::Recent => {
                        let ids: Vec<usize> = self.recent().filter_map(|a| self.apps.iter().position(|b| b.id == a.id)).collect();
                        v.extend(ids.iter().enumerate().map(|(i, n)| self.app_item(*n, -(i as f32))));
                    }
                    Tab::Pinned => {
                        let all = self.pinned.iter().enumerate();
                        v.extend(all.filter_map(|(i, p)| Some(self.app_item(self.apps.iter().position(|a| &a.id == p)?, -(i as f32)))));
                    }
                    Tab::All => {
                        // Pinned ones first, in their order.
                        let first = |n: usize| self.pinned.iter().position(|p| p == &self.apps[n].id).map_or(0.0, |i| 1e6 - i as f32);
                        v.extend((0..self.apps.len()).map(|n| self.app_item(n, use_of(n) + first(n))));
                    }
                    Tab::Kinds => v.extend((0..self.apps.len()).filter(|n| self.apps[*n].kind == self.kind).map(|n| self.app_item(n, use_of(n)))),
                }
            }
        }
        v.sort_by(|a, b| b.score.total_cmp(&a.score));
        self.items = v;
        (self.selected, self.scroll, self.rolling) = (0, 0.0, Move::default());
    }

    /// Programs whose name fits, then those whose description or file does.
    fn found(&self, q: &str, v: &mut Vec<Item>) {
        for (n, a) in self.apps.iter().enumerate() {
            let name = score(q, &a.name);
            let mut s = if name > NO {
                3000.0 + name * 5.0 + if lower(&a.name).starts_with(q) { 500.0 } else { 0.0 }
            } else {
                (score(q, &a.about) * 2.0).max(score(q, &a.exe)).max(KINDS.get(a.kind as usize).map_or(NO, |k| score(q, k.1) * 0.3))
            };
            if s > NO {
                s += (self.usage.count(&a.id) * 0.1).min(0.5);
                v.push(self.app_item(n, s));
            }
        }
    }

    fn provider(&self, p: &str, q: &str, v: &mut Vec<Item>) {
        let fit = |s: &str| Some(score(q, &lower(s))).filter(|s| *s > NO);
        match p {
            "/wall" => {
                for (n, f) in self.files.iter().enumerate() {
                    let name = f.rsplit(['\\', '/']).next().unwrap_or(f);
                    // Its folder counts too.
                    let near = f[..f.len() - name.len()].trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or("");
                    if let Some(s) = fit(&alloc::format!("{name} {near}")) {
                        let i = Self::plain(name, f, icons::WALLPAPER_SELECTOR, What::Wallpaper(f.clone()), s);
                        v.push(Item { pic: Pic::File(n as u32), ..i });
                    }
                }
            }
            "/win" => {
                for w in &self.windows {
                    if let Some(s) = fit(&alloc::format!("{} {}", w.title, w.exe)) {
                        let app = self.apps.iter().position(|a| !a.exe.is_empty() && a.exe == w.exe);
                        let i = Self::plain(&w.title, &w.exe, icons::APP_WINDOW, What::Window(w.id), s);
                        v.push(Item { pic: app.map_or(Pic::Window(w.id), |n| Pic::App(n as u32)), ..i });
                    }
                }
            }
            "/ai" => {
                // As it was typed, not in lower case.
                let asked = self.field.text.trim_start().get(3..).unwrap_or("").trim();
                if asked.is_empty() {
                    v.push(Self::plain("Write what you ask of the agent…", "or Enter to open an empty conversation", icons::SPARKLES, What::Agent(Agent::New), 3.0));
                    v.push(Self::plain("Go on with the last conversation", "", icons::HISTORY, What::Agent(Agent::Resume), 2.0));
                    v.push(Self::plain("Show the agent a part of the screen", "", icons::SCREENSHOT, What::Agent(Agent::Screen), 1.0));
                } else {
                    v.push(Self::plain(asked, "Enter to send it to the agent", icons::SPARKLES, What::Ask(asked.into()), 0.0));
                }
            }
            "/dns" => {
                let plain = |c: char| match c {
                    'à' | 'â' => 'a',
                    'ç' => 'c',
                    'é' | 'è' | 'ê' | 'ë' => 'e',
                    'î' | 'ï' => 'i',
                    'ô' => 'o',
                    'ù' | 'û' => 'u',
                    c => c,
                };
                let q: String = q.chars().map(plain).collect();
                if q.len() <= 64 && q.split_whitespace().all(|w| DNS_WORDS.split(' ').any(|t| t.starts_with(w))) {
                    let (title, about, icon) = match self.dns {
                        None => ("Cloudflare DNS (on/off)", "Opens the sites your provider's DNS blocks", icons::WORLD),
                        Some(true) => ("Turn Cloudflare DNS off", "On: blocked sites open • Enter to go back to the router's DNS", icons::CLOUD),
                        Some(false) => ("Turn Cloudflare DNS on", "The router's DNS • Enter to use Cloudflare until the next restart", icons::ROUTER),
                    };
                    v.push(Self::plain(title, about, icon, What::Dns, 150.0));
                }
            }
            "/vpn" => {
                for (n, (name, on)) in self.vpns.iter().flatten().enumerate() {
                    if fit(name).is_some() {
                        let title = alloc::format!("{} {name}", if *on { '●' } else { '○' });
                        v.push(Self::plain(&title, if *on { "Connected" } else { "" }, icons::SHIELD_LOCK, What::Vpn(name.clone(), !on), -(n as f32)));
                    }
                }
            }
            "/file" if !q.is_empty() => {
                for (n, h) in self.hits.iter().enumerate() {
                    let (above, name) = h.path.split_at(h.name);
                    let above = if h.name > 3 { &above[..h.name - 1] } else { above };
                    v.push(Self::plain(name, above, icon_of(name, h.folder), What::File(h.path.clone()), -(n as f32)));
                }
            }
            "/file" => {}
            "/pan" => v.extend(PANELS.iter().filter_map(|(id, icon, name)| Some(Self::plain(name, "", *icon, What::Panel(id), fit(name)?)))),
            "/session" => {
                v.extend(SESSION.iter().filter_map(|(w, icon, name, words)| Some(Self::plain(name, "Run session action", *icon, What::Session(*w), fit(words)?))))
            }
            "/calc" => {
                if let Some(a) = calc::answer(q) {
                    v.push(Self::plain(&alloc::format!("= {a}"), q, icons::CALCULATOR, What::Copy(a), 0.0));
                }
            }
            _ => {
                for l in EMOJI.lines() {
                    let mut p = l.split('\t');
                    let (Some(e), Some(name), Some(kind), words) = (p.next(), p.next(), p.next().and_then(|k| k.parse::<u8>().ok()), p.next().unwrap_or("")) else { continue };
                    let s = score(q, name).max(if q.is_empty() { 0.0 } else { score(q, words) * 0.6 });
                    if s > NO {
                        let i = Self::plain(name, EMOJI_KINDS[kind as usize].1, icons::MOOD_SMILE, What::Copy(e.into()), s);
                        v.push(Item { kind, pic: Pic::Emoji(e.chars().next().unwrap_or(' ')), ..i });
                    }
                }
                if !q.is_empty() {
                    v.sort_by(|a, b| b.score.total_cmp(&a.score));
                    v.truncate(100);
                }
            }
        }
    }

    // ---- where things are ----

    fn s(&self, v: f32) -> f32 {
        round(v * self.k)
    }

    /// The categories shown under the tabs, "all" first for a provider's.
    fn strip(&self) -> Vec<(char, &'static str, u8)> {
        match self.prefix {
            Some("/emo") => [(icons::LAYOUT_GRID, "", NONE)].into_iter().chain(EMOJI_KINDS.iter().enumerate().filter(|k| k.1.1 != "Flags").map(|(n, k)| (k.0, "", n as u8))).collect(),
            None if self.tab == Tab::Kinds && self.field.text.is_empty() => self.kinds().iter().map(|k| (KINDS[*k as usize].0, if prefs::on(S::KindIcons) { "" } else { KINDS[*k as usize].1 }, *k)).collect(),
            _ => Vec::new(),
        }
    }

    fn view(&self) -> R {
        let (b, edge) = (&self.area, self.s(PADDING) + self.s(SM));
        let strip = if self.strip().is_empty() { 0.0 } else { self.s(CONTROL_SM) + self.s(SM) };
        let top = self.head_at() + self.s(CONTROL_SM) + self.s(SM) + strip;
        let end = if on_top() { b.bottom() - edge } else { self.card_at().y - self.s(SM) };
        r(b.x + edge, top, b.w - 2.0 * edge, end - top)
    }

    /// Where one types, with what is beside it.
    fn card_at(&self) -> R {
        let (b, edge) = (&self.area, self.s(PADDING) + self.s(SM));
        let high = self.s(CONTROL_LG) + 2.0 * self.s(PADDING);
        r(b.x + edge, if on_top() { b.y + edge } else { b.bottom() - edge - high }, b.w - 2.0 * edge, high)
    }

    /// The top of the tabs.
    fn head_at(&self) -> f32 {
        if on_top() { self.card_at().bottom() + self.s(SM) } else { self.area.y + self.s(PADDING) + self.s(SM) }
    }

    /// Everything but an answer of the calculator can be shown as tiles.
    fn can_tile(&self) -> bool {
        self.items.first().is_none_or(|i| i.icon != icons::CALCULATOR || matches!(i.what, What::Prefix(_)))
    }

    fn tiles(&self) -> bool {
        self.grid && self.can_tile()
    }

    /// Height from one line to the next, how many on each, and the height of all.
    fn lines(&self) -> (f32, usize, f32) {
        let (step, n, gap) = if self.tiles() { (self.s(TILE) + self.s(SM), COLUMNS, self.s(SM)) } else { (self.s(row().1) + self.s(XS), 1, self.s(XS)) };
        (step, n, (self.items.len().div_ceil(n) as f32 * step - gap).max(0.0))
    }

    fn reach(&self) -> f32 {
        (self.lines().2 - self.view().h).max(0.0)
    }

    /// Scrolls just enough to show what is selected.
    fn reveal(&mut self) {
        let (step, n, _) = self.lines();
        let (y, h) = ((self.selected / n) as f32 * step, if n > 1 { self.s(TILE) } else { self.s(row().1) });
        self.scroll = self.scroll.min(y).max(y + h - self.view().h).clamp(0.0, self.reach());
        self.rolling = Move::default();
    }

    /// Where the list is seen to be right now.
    fn seen(&self, now: f32) -> (f32, bool) {
        let (t, more) = self.rolling.at(now);
        (round(self.from + (self.scroll - self.from) * t), more)
    }

    // ---- drawing ----

    fn draw_all(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures) {
        (self.area, self.k) = (b, u.k);
        u.body(b, self.hangs());
        self.head(u);
        let v = self.view();
        let strip = self.strip();
        if !strip.is_empty() {
            let all: Vec<(char, &str)> = strip.iter().map(|s| (s.0, s.1)).collect();
            let on = strip.iter().position(|s| s.2 == self.kind).unwrap_or(0);
            u.tabs(v.x, v.y - u.s(SM) - u.s(CONTROL_SM), KIND, &all, on, Some(v.w));
        }
        self.results(u, v, pics);

        let card = self.card_at();
        u.card(card);
        let (side, pad) = (u.s(CONTROL_LG), u.s(PADDING));
        match pics.get(Pic::Avatar, side as i32) {
            Some(p) => u.c.picture(p, r(card.x + pad, card.y + pad, side, side), if prefs::on(S::RoundAvatar) { side / 2.0 } else { u.rad(RADIUS_LG) }, 1.0),
            None => u.icon(icons::USER_CIRCLE, 38.0, card.x + pad + side / 2.0, card.cy(), u.p.primary, 1.0),
        }
        let f = self.field_at();
        let lit = ((u.now - self.blink) / 530.0) as i32 % 2 == 0;
        u.field(f, Id(FIELD, 0), &self.field, self.focus, lit, "Search applications…", Id(CLEAR, 0));
        if prefs::on(S::SessionButton) {
            u.button(r(card.right() - pad - side, card.y + pad, side, side), Id(POWER, 0), Look::Ghost, Some(icons::SHUTDOWN), TITLE, "", self.session, true);
        }

        if let Some((n, x, y)) = self.menu {
            let i = self.items.get(n);
            let pin = if i.is_some_and(|i| i.pinned) { "Unpin from Launcher" } else { "Pin to Launcher" };
            let (file, app) = (i.is_some_and(|i| matches!(i.what, What::File(_))), ["Open", pin]);
            u.menu(x, y, 240.0, &b.inset(u.s(SM)), MENU, if file { &["Open", "Show in folder", "Copy path"] } else { &app });
        }
    }

    fn field_at(&self) -> R {
        let v = self.card_at();
        let (side, pad, h) = (self.s(CONTROL_LG), self.s(PADDING), self.s(CONTROL));
        let top = v.y;
        let x = v.x + pad + side + self.s(SM);
        let after = if prefs::on(S::SessionButton) { pad + side + self.s(SM) } else { pad };
        r(x, round(top + pad + (side - h) / 2.0), v.right() - after - x, h)
    }

    fn head(&self, u: &mut Ui) {
        let edge = u.s(PADDING) + u.s(SM);
        let (x, y, right) = (self.area.x + edge, self.head_at(), self.area.right() - edge);
        let tabs = self.tabs();
        let mut names: Vec<(char, &str)> = tabs
            .iter()
            .map(|t| match t {
                Tab::Recent => (icons::HISTORY, "Recent"),
                Tab::Pinned => (icons::PIN_FILLED, "Pinned"),
                Tab::All => (icons::APPS, "All"),
                Tab::Kinds => (icons::TAG, "Categories"),
            })
            .collect();
        names.push((icons::SPARKLES, "Providers"));
        if !prefs::on(S::NavLabels) || prefs::num(S::LauncherWidth) < 712.0 {
            names.iter_mut().for_each(|n| n.1 = "");
        }
        let overview = self.prefix.is_none() && self.field.text.starts_with(sign());
        let on = if overview { tabs.len() } else { tabs.iter().position(|t| *t == self.tab).unwrap_or(0) };
        u.tabs(x, y, TAB, &names, on, None);
        let q = u.s(CONTROL_SM);
        let mut at = right;
        let mut button = |u: &mut Ui, kind: u16, icon: char| {
            at -= q;
            u.button(r(at, y, q, q), Id(kind, 0), Look::Ghost, Some(icon), BODY, "", false, true);
            at -= u.s(XS);
        };
        if prefs::on(S::SettingsButton) {
            button(u, SETTINGS, icons::SETTINGS);
        }
        if self.can_tile() {
            button(u, GRID, if self.grid { icons::LIST } else { icons::LAYOUT_GRID });
        }
        if !overview && !self.session && matches!(self.tab, Tab::All | Tab::Kinds) {
            button(u, SORT, if self.by_use { icons::SORT_ASCENDING_LETTERS } else { icons::SORT_DESCENDING_SMALL_BIG });
        }
    }

    fn results(&self, u: &mut Ui, v: R, pics: &mut dyn Pictures) {
        if self.items.is_empty() {
            let t = match self.lists {
                Lists::Unknown | Lists::Coming if self.in_files() => "Listing the files, a few seconds…",
                Lists::None if self.in_files() => "No list of files: Umbreon has no administrator rights, or no disk is NTFS",
                _ if self.field.text.is_empty() || self.in_files() && (!self.answered || self.words().is_empty()) => "Type to search…",
                _ => "No results found",
            };
            u.label(Face::Regular, CAPTION, t, v.x, v.y + u.s(10.0), v.w, u.p.on_surface_variant, 1.0);
            return;
        }
        let ((step, n, all), (scroll, rolling)) = (self.lines(), self.seen(u.now));
        let more = all > v.h + 0.5;
        let w = v.w - if more { u.s(SM) + u.s(3.0) } else { 0.0 };
        let (t, sliding) = self.slide.1.at(u.now);
        u.busy |= rolling || sliding;
        let old = (u.c.clip, u.c.alpha);
        u.c.clip = old.0.both(&v);
        u.c.alpha = old.1 * (0.78 + 0.22 * t);
        let x = v.x + round(self.slide.0 * (v.w * 0.12).min(72.0 * u.k) * (1.0 - t));
        let first = (scroll / step) as usize * n;
        for i in first..(first + ((v.h / step) as usize + 2) * n).min(self.items.len()) {
            let y = v.y + (i / n) as f32 * step - scroll;
            if n > 1 {
                let gap = u.s(SM);
                let wide = (w - gap * (n - 1) as f32) / n as f32;
                self.tile(u, r(x + (i % n) as f32 * (wide + gap), y, wide, u.s(TILE)), i, pics);
            } else {
                self.row(u, r(x, y, w, u.s(row().1)), i, pics);
            }
        }
        (u.c.clip, u.c.alpha) = old;
        u.scrollbar(v, Id(SCROLL, 0), all, scroll);
    }

    /// Fill, outline and colours of a line: chosen, under the pointer, or neither. Text, second text, its opacity.
    fn state(&self, u: &mut Ui, b: R, n: usize) -> (u32, u32, f32) {
        let rad = u.rad(RADIUS_MD);
        u.hit(b, Id(ITEM, n as u32));
        if n == self.selected {
            u.c.fill(b, rad, u.p.secondary_container, 1.0);
            u.c.border(b, rad, u.s(RING), u.p.secondary, 1.0);
            (u.p.on_secondary_container, u.p.on_secondary_container, 0.7)
        } else if u.hot == Some(Id(ITEM, n as u32)) && self.menu.is_none() {
            u.c.fill(b, rad, u.p.hover, 1.0);
            (u.p.on_hover, u.p.on_hover, 0.7)
        } else {
            if prefs::on(S::ListFill) {
                u.c.fill(b, rad, u.p.surface_container, 1.0);
            }
            (u.p.on_surface, u.p.on_surface_variant, 1.0)
        }
    }

    fn image(&self, u: &mut Ui, p: R, i: &Item, ink: u32, pics: &mut dyn Pictures) {
        match pics.get(i.pic, p.w as i32) {
            Some(q) => {
                // Photographs keep their shape.
                let k = (p.w / q.w as f32).min(p.h / q.h as f32);
                let (w, h) = (round(q.w as f32 * k), round(q.h as f32 * k));
                u.c.picture(q, r(round(p.cx() - w / 2.0), round(p.cy() - h / 2.0), w, h), 0.0, 1.0);
            }
            None => u.icon(i.icon, p.w / u.k, p.cx(), p.cy(), ink, if i.pic == Pic::None { 1.0 } else { 0.35 }),
        }
    }

    fn row(&self, u: &mut Ui, b: R, n: usize, pics: &mut dyn Pictures) {
        let i = &self.items[n];
        let (ink, dim, a) = self.state(u, b, n);
        let (compact, side) = (prefs::on(S::Compact), row().0);
        let size = u.s(side);
        let p = r(b.x + u.s(SM), if compact { round(b.cy() - size / 2.0) } else { b.y + u.s(XS) }, size, size);
        if side > 0.0 {
            self.image(u, p, i, ink, pics);
        }
        let x = p.right() + if side == 0.0 { 0.0 } else if compact { u.s(SM) } else { u.s(MD) };
        let max = b.right() - u.s(SM) - x - if i.pinned { u.s(BODY) + u.s(MD) } else { 0.0 };
        if compact {
            u.label(Face::Bold, BODY, &i.title, x, b.cy(), max, ink, 1.0);
        } else if i.about.is_empty() {
            u.label(Face::Bold, BODY, &i.title, x, b.y + u.s(24.0), max, ink, 1.0);
        } else {
            u.label(Face::Bold, BODY, &i.title, x, b.y + u.s(15.0), max, ink, 1.0);
            u.label(Face::Regular, CAPTION, &i.about, x, b.y + u.s(34.5), max, dim, a);
        }
        if i.pinned {
            u.icon(icons::PIN_FILLED, BODY, b.right() - u.s(SM) - u.s(BODY) / 2.0, b.cy(), dim, a);
        }
    }

    fn tile(&self, u: &mut Ui, b: R, n: usize, pics: &mut dyn Pictures) {
        let i = &self.items[n];
        let (ink, ..) = self.state(u, b, n);
        let size = u.s(40.0);
        let pictures = prefs::on(S::AppIcons);
        if pictures {
            self.image(u, r(round(b.cx() - size / 2.0), b.y + u.s(SM), size, size), i, ink, pics);
        }
        u.centred(Face::Regular, CAPTION, &i.title, b.cx(), if pictures { b.y + u.s(62.0) } else { b.cy() }, b.w - 2.0 * u.s(SM), ink, 1.0);
    }

    // ---- keys and clicks ----

    fn choose(&mut self, n: usize) -> Go {
        let Some(i) = self.items.get(n) else { return Go::Stay };
        match i.what.clone() {
            What::Prefix(p) => {
                self.field.set(p);
                self.field.insert(" ");
                self.focus = true;
                self.list();
                Go::Draw
            }
            w => {
                if let What::App(id) = &w
                    && prefs::on(S::TrackUsage)
                {
                    self.usage.record(id);
                    self.changed = true;
                }
                Go::Do(w)
            }
        }
    }

    fn typed(&mut self, now: f32) -> Go {
        (self.focus, self.session, self.blink) = (true, false, now);
        self.list();
        Go::Draw
    }

    fn to_tab(&mut self, n: usize, now: f32) {
        let tabs = self.tabs();
        let was = tabs.iter().position(|t| *t == self.tab).unwrap_or(0);
        let left = !self.field.text.is_empty() || self.session;
        self.session = false;
        self.focus = false;
        self.field.set("");
        if n < tabs.len() {
            self.tab = tabs[n];
            if n != was || left {
                self.slide = (if left || n < was { -1.0 } else { 1.0 }, Move::new(now, NORMAL));
            }
        } else {
            self.field.set(&signed(""));
            self.focus = true;
        }
        self.list();
    }

    fn to_kind(&mut self, n: usize, now: f32) {
        let strip = self.strip();
        let was = strip.iter().position(|s| s.2 == self.kind).unwrap_or(0);
        if let Some(s) = strip.get(n).filter(|_| n != was) {
            self.kind = s.2;
            self.slide = (if n < was { -1.0 } else { 1.0 }, Move::new(now, NORMAL));
            self.list();
        }
    }

    /// `usage`, `pinned`, `grid` and `by_use`, as text to keep.
    pub fn save(&self) -> String {
        let mut s = alloc::format!("grid\t{}\r\nuse\t{}\r\n", self.grid as u8, self.by_use as u8);
        for p in &self.pinned {
            let _ = write!(s, "pin\t{p}\r\n");
        }
        for (id, n) in &self.usage.0 {
            let _ = write!(s, "{n}\t{id}\r\n");
        }
        s
    }

    pub fn restore(&mut self, text: &str) {
        (self.pinned, self.usage.0) = (Vec::new(), Vec::new());
        for (k, v) in text.lines().filter_map(|l| l.split_once('\t')) {
            match k {
                "grid" => self.grid = v == "1",
                "use" => self.by_use = v == "1",
                "pin" => self.pinned.push(v.into()),
                n => self.usage.0.extend(n.parse().ok().map(|n| (v.into(), n))),
            }
        }
    }
}

impl Panel for Launcher {
    fn open(&mut self, context: &str, now: f32) {
        self.begin(context, now);
    }
    fn size(&self) -> (f32, f32) {
        (prefs::num(S::LauncherWidth), HEIGHT)
    }

    fn hangs(&self) -> bool {
        prefs::pick(S::LauncherAt) == 0
    }

    fn draw(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures) {
        self.draw_all(u, b, pics);
    }

    fn blinks(&self) -> bool {
        self.focus
    }

    fn tip(&self, id: Id) -> Option<&'static str> {
        Some(match id.0 {
            GRID => if self.grid { "Show List View" } else { "Show Grid View" },
            SORT => if self.by_use { "Use Default Ordering" } else { "Prioritize Frequent Results" },
            SETTINGS => "Settings",
            POWER => "Power",
            TAB => match self.tabs().get(id.1 as usize) {
                Some(Tab::Recent) => "Recent",
                Some(Tab::Pinned) => "Pinned",
                Some(Tab::All) => "All",
                Some(Tab::Kinds) => "Categories",
                None => "Providers",
            },
            KIND => {
                let k = self.strip().get(id.1 as usize)?.2 as usize;
                if self.prefix.is_some() { EMOJI_KINDS.get(k).map_or("All", |k| k.1) } else { KINDS.get(k)?.1 }
            }
            _ => return None,
        })
    }

    fn key(&mut self, k: Key, m: Mods, now: f32) -> Go {
        self.blink = now;
        if self.menu.take().is_some() && k == Key::Escape {
            return Go::Draw;
        }
        let (_, columns, _) = self.lines();
        let page = ((self.view().h / self.lines().0) as usize).max(1) * columns;
        let last = self.items.len().saturating_sub(1);
        let to = match k {
            Key::Escape => return Go::Close,
            Key::Enter if m.shift && self.items.get(self.selected).is_some_and(|i| matches!(i.what, What::App(_) | What::File(_))) => {
                let v = self.view();
                self.menu = Some((self.selected, v.cx(), v.cy()));
                return Go::Draw;
            }
            Key::Enter if m.ctrl && let Some(What::File(p)) = self.items.get(self.selected).map(|i| &i.what) => return Go::Do(What::Folder(p.clone())),
            Key::Enter => return self.choose(self.selected),
            Key::Up => self.selected.checked_sub(columns).unwrap_or(self.selected),
            Key::Down => if self.selected + columns <= last { self.selected + columns } else { self.selected },
            Key::PageUp => self.selected.saturating_sub(page),
            Key::PageDown => (self.selected + page).min(last),
            Key::Left if columns > 1 && self.field.text.is_empty() => self.selected.saturating_sub(1),
            Key::Right if columns > 1 && self.field.text.is_empty() => (self.selected + 1).min(last),
            Key::Tab => {
                let n = self.strip().len();
                if n > 1 {
                    let at = self.strip().iter().position(|s| s.2 == self.kind).unwrap_or(0);
                    self.to_kind((at + if m.shift { n - 1 } else { 1 }) % n, now);
                } else {
                    let tabs = self.tabs();
                    let at = if self.field.text.starts_with(sign()) { tabs.len() } else { tabs.iter().position(|t| *t == self.tab).unwrap_or(0) };
                    self.to_tab((at + if m.shift { tabs.len() } else { 1 }) % (tabs.len() + 1), now);
                }
                self.focus = true;
                return Go::Draw;
            }
            Key::Char(c @ ('c' | 'x')) if m.ctrl && !m.alt && !self.field.selected().is_empty() => {
                let s = self.field.selected().into();
                if c == 'x' {
                    self.field.insert("");
                    self.typed(now);
                }
                return Go::Copy(s);
            }
            Key::Char('v') if m.ctrl && !m.alt => return Go::Paste,
            _ => {
                return match self.field.key(k, m) {
                    Some(true) => self.typed(now),
                    Some(false) => {
                        self.focus = true;
                        Go::Draw
                    }
                    None => Go::Stay,
                };
            }
        };
        self.selected = to;
        self.reveal();
        Go::Draw
    }

    fn paste(&mut self, s: &str, now: f32) {
        self.field.insert(s);
        self.typed(now);
    }

    fn press(&mut self, a: &At) -> Go {
        match a.id {
            Some(Id(FIELD, _)) => {
                self.field.caret = caret_at(a.f, self.k, &self.field_at(), &self.field, a.x);
                self.field.anchor = self.field.caret;
                (self.focus, self.blink) = (true, a.now);
                Go::Draw
            }
            Some(Id(SCROLL, _)) => {
                self.drag = Some(0.0);
                self.moved(a)
            }
            _ => Go::Stay,
        }
    }

    fn moved(&mut self, a: &At) -> Go {
        if self.drag.is_some() {
            let v = self.view();
            self.scroll = (((a.y - v.y) / v.h).clamp(0.0, 1.0) * self.reach()).clamp(0.0, self.reach());
            self.rolling = Move::default();
            return Go::Draw;
        }
        if a.held == Some(Id(FIELD, 0)) {
            self.field.caret = caret_at(a.f, self.k, &self.field_at(), &self.field, a.x);
            return Go::Draw;
        }
        Go::Stay
    }

    fn click(&mut self, a: &At, right: bool) -> Go {
        let now = a.now;
        self.drag = None;
        let menu = self.menu.take();
        let Some(id) = a.id else { return if menu.is_some() { Go::Draw } else { Go::Stay } };
        match (id.0, right) {
            (MENU, false) => {
                let Some((n, ..)) = menu else { return Go::Stay };
                if id.1 == u32::MAX {
                    self.menu = menu;
                    return Go::Stay;
                }
                if id.1 == 0 {
                    return self.choose(n);
                }
                if let Some(What::File(p)) = self.items.get(n).map(|i| i.what.clone()) {
                    return if id.1 == 1 { Go::Do(What::Folder(p)) } else { Go::Copy(p) };
                }
                if let Some(What::App(id)) = self.items.get(n).map(|i| i.what.clone()) {
                    match self.pinned.iter().position(|p| *p == id) {
                        Some(i) => drop(self.pinned.remove(i)),
                        None => self.pinned.push(id),
                    }
                    self.changed = true;
                    self.refresh();
                }
            }
            _ if menu.is_some() => {}
            (ITEM, true) if self.items.get(id.1 as usize).is_some_and(|i| matches!(i.what, What::App(_) | What::File(_))) => {
                self.selected = id.1 as usize;
                self.menu = Some((self.selected, a.x, a.y));
            }
            (_, true) => return Go::Stay,
            (ITEM, _) => {
                self.selected = id.1 as usize;
                return self.choose(self.selected);
            }
            (TAB, _) => self.to_tab(id.1 as usize, now),
            (KIND, _) => self.to_kind(id.1 as usize, now),
            (CLEAR, _) => {
                self.field.set("");
                self.typed(now);
            }
            (GRID, _) => {
                (self.grid, self.changed) = (!self.grid, true);
                self.reveal();
            }
            (SORT, _) => {
                (self.by_use, self.changed) = (!self.by_use, true);
                self.list();
            }
            (SETTINGS, _) => return Go::Do(What::Settings),
            (POWER, _) => {
                self.session = !self.session;
                self.focus = false;
                self.field.set("");
                self.slide = (if self.session { 1.0 } else { -1.0 }, Move::new(now, NORMAL));
                self.list();
            }
            _ => return Go::Stay,
        }
        Go::Draw
    }

    fn wheel(&mut self, a: &At, up: f32) -> Go {
        let to = (self.scroll - up * self.s(WHEEL)).clamp(0.0, self.reach());
        if to == self.scroll {
            return Go::Stay;
        }
        self.from = self.seen(a.now).0;
        (self.scroll, self.rolling) = (to, Move::new(a.now, NORMAL));
        Go::Draw
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::Fonts;

    fn sample() -> Launcher {
        let app = |id: &str, name: &str, about: &str, kind| App { id: id.into(), name: name.into(), about: about.into(), exe: lower(name), kind };
        let mut l = Launcher::new();
        l.apps = [app("b", "Bitwarden", "Password Manager", 8), app("d", "Discord", "", 0), app("f", "Firefox", "Web Browser", 0), app("s", "Steam", "", 3), app("v", "Visual Studio Code", "Editor", 2)].into();
        l.windows = [Window { id: 7, title: "Notes - Firefox".into(), exe: "firefox".into() }].into();
        (l.area, l.k) = (r(0.0, 0.0, 760.0, HEIGHT), 1.0);
        l
    }
    fn at(f: &Fonts, id: Option<Id>) -> At<'_> {
        At { f, now: 0.0, x: 5.0, y: 5.0, id, held: None }
    }
    fn point(l: &mut Launcher, id: Id, right: bool) -> Go {
        l.click(&at(&Fonts::new(), Some(id)), right)
    }
    fn titles(l: &Launcher) -> Vec<&str> {
        l.items.iter().map(|i| i.title.as_str()).collect()
    }
    fn write(l: &mut Launcher, s: &str) {
        s.chars().for_each(|c| assert_eq!(l.key(Key::Char(c), Mods::default(), 0.0), Go::Draw));
    }

    #[test]
    fn finds_and_starts() {
        let mut l = sample();
        l.begin("", 0.0);
        assert_eq!((l.tab, titles(&l).len()), (Tab::All, 5));
        write(&mut l, "fire");
        assert_eq!(titles(&l)[0], "Firefox");
        assert_eq!(l.key(Key::Enter, Mods::default(), 0.0), Go::Do(What::App("f".into())));
        assert!(l.changed);
        // Next time it is what was used last.
        l.begin("", 0.0);
        assert_eq!((l.tab, titles(&l)), (Tab::Recent, ["Firefox"].into()));
        l.key(Key::Tab, Mods::default(), 0.0);
        assert_eq!((l.tab, titles(&l)[0]), (Tab::All, "Firefox"));
        point(&mut l, Id(SORT, 0), false);
        assert_eq!(titles(&l)[0], "Bitwarden");
        let mut m = Launcher::new();
        l.pinned = ["s".into()].into();
        m.restore(&l.save());
        assert_eq!((m.usage.0, m.pinned, m.by_use, m.grid), (l.usage.0, l.pinned, false, false));
    }

    #[test]
    fn providers() {
        let mut l = sample();
        l.begin("", 0.0);
        write(&mut l, "/");
        assert_eq!(titles(&l), ["Wallpaper", "Windows", "Panels", "Session", "Calculator", "Emoji", "Agent", "DNS", "VPN", "Files"]);
        write(&mut l, "win");
        assert_eq!((l.prefix, titles(&l)), (Some("/win"), ["Notes - Firefox"].into()));
        assert_eq!(l.items[0].pic, Pic::App(2));
        assert_eq!(l.key(Key::Enter, Mods::default(), 0.0), Go::Do(What::Window(7)));
        // The DNS switch is found from everywhere by its words, the agent only behind its own.
        l.begin("", 0.0);
        write(&mut l, "debloq");
        assert!(l.items.iter().any(|i| i.what == What::Dns) && l.wants_dns());
        l.dns = Some(true);
        l.refresh();
        assert!(!l.wants_dns() && titles(&l).contains(&"Turn Cloudflare DNS off"));
        l.begin("", 0.0);
        write(&mut l, "/ai");
        assert_eq!(l.items.iter().map(|i| i.what.clone()).collect::<Vec<_>>(), [Agent::New, Agent::Resume, Agent::Screen].map(What::Agent));
        write(&mut l, " Open the Pictures Folder");
        assert_eq!((l.items.len(), &l.items[0].what), (1, &What::Ask("Open the Pictures Folder".into())));
        l.begin("/ai", 0.0);
        l.paste("dis \"a & b\" 100% ; --open C:\\x\\", 0.0);
        assert_eq!(titles(&l), ["dis \"a & b\" 100% ; --open C:\\x\\"]);
        l.begin("", 0.0);
        write(&mut l, "/vpn");
        assert!(l.wants_vpns() && l.items.is_empty());
        l.vpns = Some([("Maison".into(), true), ("Bureau".into(), false)].into());
        l.refresh();
        assert_eq!(titles(&l), ["● Maison", "○ Bureau"]);
        assert_eq!(l.items[1].what, What::Vpn("Bureau".into(), true));
        l.begin("/emo", 0.0);
        write(&mut l, "grinning");
        assert!(l.items[..3].iter().any(|i| i.what == What::Copy("😀".into())));
        l.begin("", 0.0);
        write(&mut l, "2*(3+4)");
        assert_eq!((l.items.len(), &l.items[0].what), (1, &What::Copy("14".into())));
        l.begin("", 0.0);
        write(&mut l, "zzzz");
        assert!(l.items.is_empty());
        l.begin("", 0.0);
        write(&mut l, "éteindre");
        assert_eq!(l.items[0].what, What::Session(Session::ShutDown));
        // The power button shows the session, and a second click brings the list back.
        l.begin("", 0.0);
        point(&mut l, Id(POWER, 0), false);
        assert_eq!(titles(&l)[0], "Lock");
        point(&mut l, Id(POWER, 0), false);
        assert_eq!(titles(&l)[0], "Bitwarden");
    }

    #[test]
    fn files() {
        let mut l = sample();
        write(&mut l, "/file");
        assert!(l.in_files() && l.seeks().is_none(), "nothing to look into yet");
        l.lists = Lists::There;
        assert_eq!(l.seeks(), None, "nor anything to look for");
        write(&mut l, " Été 2026");
        assert_eq!((l.seeks().as_deref(), l.seeks()), (Some("Été 2026"), None), "asked once");
        let hit = |p: &str, folder| Hit { path: p.into(), name: p.rfind('\\').unwrap() + 1, folder };
        l.answered("old".into(), alloc::vec![hit("C:\\x", false)]);
        assert!(titles(&l).is_empty());
        l.answered("Été 2026".into(), alloc::vec![hit("C:\\Users\\Ana\\Été 2026.pdf", false), hit("C:\\été 2026", true)]);
        assert_eq!(titles(&l), ["Été 2026.pdf", "été 2026"]);
        assert_eq!((l.items[0].about.as_str(), l.items[1].about.as_str(), l.items[1].icon), ("C:\\Users\\Ana", "C:\\", icons::FOLDER));
        let m = Mods::default();
        assert_eq!(l.key(Key::Enter, m, 0.0), Go::Do(What::File("C:\\Users\\Ana\\Été 2026.pdf".into())));
        assert_eq!(l.key(Key::Enter, Mods { ctrl: true, ..m }, 0.0), Go::Do(What::Folder("C:\\Users\\Ana\\Été 2026.pdf".into())));
        // The menu: open, its folder, its path.
        point(&mut l, Id(ITEM, 1), true);
        assert_eq!(point(&mut l, Id(MENU, 1), false), Go::Do(What::Folder("C:\\été 2026".into())));
        point(&mut l, Id(ITEM, 1), true);
        assert_eq!(point(&mut l, Id(MENU, 2), false), Go::Copy("C:\\été 2026".into()));
        l.seek_again();
        assert_eq!(l.seeks().as_deref(), Some("Été 2026"));
    }

    #[test]
    fn categories_and_pins() {
        let mut l = sample();
        l.begin("", 0.0);
        l.to_tab(1, 0.0);
        assert_eq!((l.tab, titles(&l)), (Tab::Kinds, ["Discord", "Firefox"].into()));
        l.key(Key::Tab, Mods::default(), 0.0);
        assert_eq!(titles(&l), ["Visual Studio Code"]);
        point(&mut l, Id(ITEM, 0), true);
        point(&mut l, Id(MENU, 1), false);
        assert_eq!(l.pinned, ["v"]);
        l.begin("", 0.0);
        assert_eq!((l.tab, titles(&l)), (Tab::Pinned, ["Visual Studio Code"].into()));
    }

    #[test]
    fn moves_and_scrolls() {
        let mut l = sample();
        l.apps = (0..100).map(|n| App { id: alloc::format!("{n}"), name: alloc::format!("App {n:03}"), kind: NONE, ..Default::default() }).collect();
        l.begin("", 0.0);
        let no = Mods::default();
        l.key(Key::PageDown, no, 0.0);
        assert_eq!(l.selected, 8);
        assert_eq!(l.scroll, 8.0 * 53.0 + 49.0 - l.view().h);
        (0..200).for_each(|_| drop(l.key(Key::Down, no, 0.0)));
        assert_eq!((l.selected, l.scroll), (99, l.reach()));
        l.wheel(&at(&Fonts::new(), None), 1.0);
        assert_eq!(l.scroll, l.reach() - 56.0);
        point(&mut l, Id(GRID, 0), false);
        l.key(Key::Up, no, 0.0);
        assert_eq!(l.selected, 94);
        l.key(Key::Left, no, 0.0);
        assert_eq!(l.selected, 93);
    }
}
