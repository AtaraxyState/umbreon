//! Umbriel's own boxes in the middle of the screen: the list of shortcuts, and the question before it quits. Letters as wide
//! as each other, so that places are counted in letters.
use crate::canvas::*;
use crate::font::{Face, Fonts};
use crate::num::*;
use crate::over::bell;
use crate::style::blend;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Colours {
    pub ground: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub second: u32,
    pub error: u32,
}

impl Default for Colours {
    fn default() -> Colours {
        Colours { ground: 0x141419, text: 0xE8E8EA, muted: 0x8A8A92, accent: 0x7AA3FF, second: 0xF5C96B, error: 0xFF6B6B }
    }
}

const PAD: f32 = 28.0;
const COLUMN_GAP: f32 = 32.0;
const BODY_GAP: f32 = 12.0;
/// Above and below the whole list, together.
const AROUND: f32 = 120.0;
const QUIT_PAD: f32 = 22.0;
const BANNER_PAD: f32 = 20.0;
const BANNER_TITLE: f32 = 13.0;
const BANNER_LINES: usize = 6;
/// From the top of the screen.
pub const BANNER_TOP: f32 = 24.0;
/// How long warnings stay, in milliseconds.
pub const BANNER_STAY: u32 = 10_000;
const ROUND: f32 = 10.0;
/// The shadow's blur, how far it falls, how far it is seen, how dark it is.
const SOFT: f32 = 5.0;
const FALL: f32 = 2.0;
const FAR: f32 = 10.0;
const DARK: f32 = 0.498;
const TITLE: f32 = 14.0;
const BODY: f32 = 11.0;
/// Smaller letters only if no number of columns is enough.
const SIZES: [f32; 3] = [BODY, 10.0, 9.0];
const MOST_COLUMNS: usize = 4;
/// Longer actions are cut there.
const LONGEST: usize = 32;
const AGAIN: &str = "\u{2033}";

/// What one line says.
#[derive(Clone, PartialEq, Debug)]
pub enum Line {
    Nothing,
    Title(String),
    /// The keys, how wide the widest of the group are, what they do.
    Keys(String, usize, String),
}

impl Line {
    fn wide(&self) -> usize {
        match self {
            Line::Nothing => 0,
            Line::Title(t) => t.chars().count(),
            Line::Keys(_, most, what) => most + 4 + what.chars().count(),
        }
    }
}

const GROUPS: [&str; 9] = ["Apps", "Screencasting", "Focus", "Move & size", "Windows", "Scratchpad", "Workspaces", "Overview", "System"];

/// The group of an action.
fn group(a: &str) -> usize {
    let starts = |p: &[&str]| p.iter().any(|p| a.starts_with(p));
    if a.starts_with("spawn") {
        0
    } else if a.starts_with("screen-cast") {
        1
    } else if a.contains("scratchpad") {
        5
    } else if starts(&["window-focus", "column-focus", "output-focus"]) || a == "workspace-focus-last" {
        2
    } else if a.starts_with("workspace-") || a.contains("-to-workspace") {
        6
    } else if starts(&["window-close", "window-kill", "window-minimize", "window-restore", "window-toggle", "column-toggle", "column-set-display", "column-move-tab", "column-show", "column-hide"]) {
        4
    } else if starts(&["window-", "column-", "layout-"]) {
        3
    } else if a.starts_with("overview-") {
        7
    } else {
        8
    }
}

/// "Mod+Ctrl+", then "←".
fn keys(name: &str) -> (String, String) {
    let parts: Vec<&str> = name.split('+').map(|p| p.trim()).collect();
    let mut mods = String::new();
    for (names, shown) in [(&["mod"][..], "Mod+"), (&["super", "logo", "win"], "Super+"), (&["ctrl", "control"], "Ctrl+"), (&["alt"], "Alt+"), (&["shift"], "Shift+")] {
        if parts.iter().any(|p| names.iter().any(|n| p.eq_ignore_ascii_case(n))) {
            mods.push_str(shown);
        }
    }
    let known = ["mod", "super", "logo", "win", "ctrl", "control", "alt", "shift"];
    let Some(k) = parts.iter().find(|p| !known.iter().any(|n| p.eq_ignore_ascii_case(n))) else {
        mods.pop();
        return (mods, String::new());
    };
    let signs = [
        ("left", "←"), ("right", "→"), ("up", "↑"), ("down", "↓"), ("comma", ","), ("period", "."), ("slash", "/"), ("minus", "-"), ("equal", "="),
        ("semicolon", ";"), ("apostrophe", "'"), ("grave", "`"), ("bracketleft", "["), ("bracketright", "]"), ("backslash", "\\"), ("space", "Space"),
        ("prior", "PgUp"), ("next", "PgDn"), ("page_up", "PgUp"), ("page_down", "PgDn"),
    ];
    let key = signs.iter().find(|s| k.eq_ignore_ascii_case(s.0)).map_or_else(|| if k.len() == 1 { k.to_ascii_uppercase() } else { k.to_string() }, |s| s.1.into());
    (mods, key)
}

fn cut(s: &str) -> String {
    if s.len() <= LONGEST { s.into() } else { format!("{}…", &s[..(0..=LONGEST).rev().find(|n| s.is_char_boundary(*n)).unwrap_or(0)]) }
}

struct Row {
    mods: String,
    key: String,
    what: String,
    /// Same as the row above.
    again: bool,
    /// Of a program to start.
    exe: String,
    args: String,
}

impl Row {
    fn keys(&self) -> String {
        format!("{}{}", self.mods, self.key)
    }
    fn shown(&self) -> String {
        if self.again { AGAIN.into() } else { cut(&self.what) }
    }
}

/// The program and what it is told: "/usr/bin/kitty -e btop", "noctalia msg volume-up".
fn split(cmd: &str) -> (String, String) {
    let (exe, args) = cmd.split_once(' ').unwrap_or((cmd, ""));
    (exe.rsplit(['/', '\\']).next().unwrap_or(exe).into(), args.strip_prefix("msg ").filter(|a| !a.is_empty()).unwrap_or(args).into())
}

/// The shortcuts, as written in the file: "Mod+Left", "window-focus-left". Groups are never cut in two by columns.
pub fn list(written: &[(String, String)]) -> Vec<Vec<Line>> {
    let mut all: Vec<&(String, String)> = written.iter().collect();
    all.sort();
    // Keys that do the same with the same modifiers follow each other.
    let mut same: Vec<(String, String, Vec<String>)> = Vec::new();
    for (name, what) in all {
        let what = what.replace("--index ", "");
        let (mods, key) = keys(name);
        match same.iter_mut().find(|s| s.0 == what && s.1 == mods) {
            Some(s) => s.2.push(key),
            None => same.push((what, mods, alloc::vec![key])),
        }
    }
    // Nine digits for nine workspaces are one line.
    for name in ["workspace-switch", "column-move-to-workspace", "window-move-to-workspace", "window-move-to-workspace-silent"] {
        let mine = |s: &(String, String, Vec<String>)| s.0.strip_prefix(name).and_then(|n| n.strip_prefix(' ')).is_some_and(|n| s.2.iter().any(|k| k == n) && n.len() == 1 && n != "0");
        let mods: Vec<String> = same.iter().filter(|s| mine(s)).map(|s| s.1.clone()).collect();
        for m in mods {
            let is = |s: &(String, String, Vec<String>)| s.1 == m && mine(s);
            if same.iter().filter(|s| is(s)).count() == 9 {
                let first = same.iter().position(is).unwrap_or(0);
                let mut n = 0;
                same.retain(|s| !is(s) || core::mem::replace(&mut n, 1) == 0);
                (same[first].0, same[first].2) = (format!("{name} 1-9"), alloc::vec!["1…9".into()]);
            }
        }
    }

    let mut out: Vec<Vec<Line>> = Vec::new();
    let mut put = |title: &str, rows: Vec<Line>| {
        let mut b = if out.is_empty() { Vec::new() } else { alloc::vec![Line::Nothing] };
        b.push(Line::Title(title.into()));
        b.extend(rows);
        out.push(b);
    };
    for (g, title) in GROUPS.iter().enumerate() {
        let mut rows: Vec<Row> = Vec::new();
        for (what, mods, ks) in same.iter().filter(|s| group(&s.0) == g) {
            let (exe, args) = if g == 0 { split(what.split_once(' ').map_or("", |w| w.1.trim())) } else { Default::default() };
            let what = if g != 0 { what } else if args.is_empty() { &exe } else { &args };
            rows.extend(ks.iter().enumerate().map(|(n, k)| Row { mods: mods.clone(), key: k.clone(), what: what.clone(), again: n > 0, exe: exe.clone(), args: args.clone() }));
        }
        if rows.is_empty() {
            continue;
        }
        let most = rows.iter().map(|r| r.keys().chars().count()).max().unwrap_or(0);
        let line = |r: &Row| Line::Keys(r.keys(), most, r.shown());
        if g != 0 {
            put(title, rows.iter().map(line).collect());
            continue;
        }
        // A program told several things is a group of its own.
        let mut exes: Vec<&String> = Vec::new();
        rows.iter().for_each(|r| if !exes.contains(&&r.exe) { exes.push(&r.exe) });
        let own = |e: &String| rows.iter().filter(|r| r.exe == *e && !r.again).count() > 1 && rows.iter().any(|r| r.exe == *e && !r.args.is_empty());
        let of = |e: &String| rows.iter().filter(|r| r.exe == *e).map(line).collect::<Vec<Line>>();
        let whole = |r: &Row| if r.again { AGAIN.into() } else { cut(format!("{} {}", r.exe, r.args).trim()) };
        put(title, exes.iter().filter(|e| !own(e)).flat_map(|e| rows.iter().filter(|r| r.exe == **e).map(|r| Line::Keys(r.keys(), most, whole(r)))).collect());
        for e in exes.iter().filter(|e| own(e)) {
            let mut t = e.to_string();
            if let Some(c) = t.get_mut(..1) {
                c.make_ascii_uppercase();
            }
            put(&t, of(e));
        }
    }
    out
}

/// Cuts the groups into this many columns, the tallest as short as can be.
fn columns(groups: &[Vec<Line>], n: usize) -> Vec<Vec<&Line>> {
    let needed = |most: usize| {
        groups.iter().fold((1, 0), |(c, used), g| if used > 0 && used + g.len() > most { (c + 1, g.len()) } else { (c, used + g.len()) }).0
    };
    let most = (groups.iter().map(|g| g.len()).max().unwrap_or(0)..).find(|m| needed(*m) <= n.max(1)).unwrap_or(0);
    let mut out: Vec<Vec<&Line>> = Vec::new();
    let mut used = 0;
    for g in groups {
        if out.is_empty() || used > 0 && used + g.len() > most {
            out.push(Vec::new());
            used = 0;
        }
        let c = out.last_mut().unwrap();
        // Nothing to be apart from at the top.
        c.extend(g.iter().filter(|l| used > 0 || **l != Line::Nothing));
        used += g.len();
    }
    out
}

/// Letters of this many points: their size, how far apart, above the line, and a line's height.
fn letters(points: f32, k: f32) -> (f32, f32, f32, f32) {
    let size = points * 4.0 / 3.0 * k;
    let up = ceil(size * 1.069);
    (size, round(size * 0.6), up, up + ceil(size * 0.293))
}

/// Lines of at most this many letters, cut at spaces when there are any.
fn wrap(s: &str, most: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some((end, c)) = rest.char_indices().nth(most) {
        let cut = rest[..end + c.len_utf8()].rfind(' ').filter(|c| *c > 0 && !rest[..*c].trim().is_empty()).unwrap_or(end);
        out.push(rest[..cut].into());
        rest = rest[cut..].trim_start();
    }
    out.push(rest.into());
    out
}

struct Run {
    x: f32,
    /// The line the letters stand on.
    y: f32,
    size: f32,
    face: Face,
    ink: u32,
    text: String,
}

/// One such box, ready to be drawn.
pub struct Board {
    /// Without its edge, in pixels.
    pub w: f32,
    pub h: f32,
    k: f32,
    edge: f32,
    ink: u32,
    ground: u32,
    caps: Vec<(R, u32)>,
    runs: Vec<Run>,
}

impl Board {
    fn new(k: f32, edge: f32, ink: u32, c: &Colours) -> Board {
        Board { w: 0.0, h: 0.0, k, edge: round(edge * k).max(1.0), ink, ground: c.ground, caps: Vec::new(), runs: Vec::new() }
    }

    fn say(&mut self, x: f32, top: f32, points: f32, bold: bool, ink: u32, text: &str) {
        let (size, _, up, _) = letters(points, self.k);
        self.runs.push(Run { x, y: top + up, size, face: if bold { Face::MonoBold } else { Face::Mono }, ink, text: text.into() });
    }

    /// The question before leaving.
    pub fn quit(name: &str, c: &Colours, k: f32) -> Board {
        let mut b = Board::new(k, 2.0, c.error, c);
        let (title, pad) = (format!("Quit {name}?"), round(QUIT_PAD * k));
        let what = "Enter confirms; any other key or click cancels";
        let ((_, wide, _, tall), (_, w, _, h)) = (letters(TITLE, k), letters(BODY, k));
        b.say(pad, pad, TITLE, true, c.error, &title);
        b.say(pad, pad + tall, BODY, false, c.text, what);
        b.w = (wide * title.chars().count() as f32).max(w * what.len() as f32) + 2.0 * pad;
        b.h = tall + h + 2.0 * pad;
        b
    }

    /// What is wrong with the settings: where, what. `room`: how wide the screen is. Errors keep the settings in use.
    pub fn banner(error: bool, all: &[(String, String)], c: &Colours, room: f32, k: f32) -> Board {
        let ink = if error { c.error } else { c.second };
        let mut b = Board::new(k, 2.0, ink, c);
        let pad = round(BANNER_PAD * k);
        let ((_, big, _, tall), (_, w, _, h)) = (letters(BANNER_TITLE, k), letters(BODY, k));
        let most = ((room / k - 80.0).clamp(200.0, 960.0) * k / w) as usize;
        let head = match all.len() {
            1 => format!("Configuration {}", if error { "error" } else { "warning" }),
            n => format!("{n} configuration {}", if error { "problems" } else { "warnings" }),
        };
        b.say(pad, pad, BANNER_TITLE, true, ink, &head);
        let mut wide = big * head.chars().count() as f32;
        let mut y = pad + tall + h;
        for (at, what) in all.iter().take(BANNER_LINES) {
            b.say(pad, y, BODY, false, ink, "•");
            // How much of it says where.
            let mut faint = if at.is_empty() { 0 } else { at.chars().count() + 2 };
            let whole = if at.is_empty() { what.clone() } else { format!("{at}  {what}") };
            for line in wrap(&whole, most.saturating_sub(2).max(10)) {
                let n = line.chars().count();
                let cut = line.char_indices().nth(faint.min(n)).map_or(line.len(), |c| c.0);
                for (x, ink, s) in [(0, c.muted, &line[..cut]), (faint.min(n), c.text, &line[cut..])] {
                    if !s.trim().is_empty() {
                        b.say(pad + (x + 2) as f32 * w, y, BODY, false, ink, s);
                    }
                }
                faint = faint.saturating_sub(n);
                wide = wide.max((n + 2) as f32 * w);
                y += h;
            }
        }
        let more = all.len().saturating_sub(BANNER_LINES);
        let foot = format!("{}{}see umbreon.log", if more > 0 { format!("+{more} more · ") } else { String::new() }, if error { "configuration not applied · " } else { "" });
        b.say(pad, y + h, BODY, false, c.muted, &foot);
        b.w = wide.max(foot.chars().count() as f32 * w) + 2.0 * pad;
        b.h = y + 2.0 * h + pad;
        b
    }

    /// The shortcuts, in as few columns as this screen allows.
    pub fn shortcuts(name: &str, key: &str, written: &[(String, String)], c: &Colours, room: (f32, f32), k: f32) -> Board {
        let mut groups = list(written);
        if groups.is_empty() {
            groups.push(alloc::vec![Line::Title("no keybinds configured".into())]);
        }
        let (title, foot) = (format!("{name} keybinds"), format!("Mod = {key} · press any key to close"));
        let (pad, gap, apart) = (round(PAD * k), round(BODY_GAP * k), round(COLUMN_GAP * k));
        let ((_, wide, _, tall), (_, w, _, h)) = (letters(TITLE, k), letters(BODY, k));
        let rest = tall + h + 2.0 * (gap + pad);
        let mut best: Option<(f32, Vec<Vec<&Line>>, f32, f32)> = None;
        'fit: for points in SIZES {
            let (_, w, _, h) = letters(points, k);
            for n in 1..=MOST_COLUMNS {
                let cols = columns(&groups, n);
                let width = cols.iter().map(|c| wide_of(c) * w).sum::<f32>() + apart * (cols.len() - 1) as f32;
                let height = cols.iter().map(|c| c.len()).max().unwrap_or(0) as f32 * h;
                if best.is_some() && width > room.0 - 2.0 * pad {
                    break;
                }
                best = Some((points, cols, width, height));
                if height + rest <= room.1 - AROUND * k {
                    break 'fit;
                }
            }
        }
        let (points, cols, width, height) = best.unwrap();
        let mut b = Board::new(k, 1.0, c.accent, c);
        b.w = width.max(wide * title.chars().count() as f32).max(w * foot.chars().count() as f32) + 2.0 * pad;
        b.h = height + rest;
        b.say(pad, pad, TITLE, true, c.accent, &title);
        b.say(pad, b.h - pad - h, BODY, false, c.muted, &foot);
        let (_, w, _, h) = letters(points, k);
        let mut x = pad;
        let cap = blend(c.ground, c.text, 0.09);
        for col in &cols {
            for (n, l) in col.iter().enumerate() {
                let y = pad + tall + gap + n as f32 * h;
                match l {
                    Line::Nothing => {}
                    Line::Title(t) => b.say(x, y, points, true, c.second, t),
                    Line::Keys(keys, most, what) => {
                        b.caps.push((r(x, y, (keys.chars().count() + 2) as f32 * w, h), cap));
                        b.say(x + w, y, points, false, c.accent, keys);
                        b.say(x + (most + 4) as f32 * w, y, points, false, if what == AGAIN { c.muted } else { c.text }, what);
                    }
                }
            }
            x += wide_of(col) * w + apart;
        }
        b
    }

    /// What it takes around it for the edge and the shadow.
    pub fn margin(&self) -> f32 {
        self.edge + ceil((FAR + FALL) * self.k)
    }

    /// With its corner, edge not counted, at (`x`, `y`).
    pub fn draw(&self, c: &mut Canvas, f: &mut Fonts, x: f32, y: f32) {
        let k = self.k;
        let whole = r(x, y, self.w, self.h).inset(-self.edge);
        let (rad, fall) = (ROUND * k, FALL * k);
        let inner = ROUND * ROUND / (ROUND + self.edge / k) * k;
        let far = whole.inset(-FAR * k);
        c.each(&r(far.x + fall, far.y + fall, far.w, far.h), |px, py, p| {
            let along = |v: f32, len: f32| bell((v - fall) / (SOFT * k)) - bell((v - fall - len) / (SOFT * k));
            if distance(px, py, &whole, &[rad; 4]) > -1.0 {
                over(p, ink(0, DARK * along(px - whole.x, whole.w) * along(py - whole.y, whole.h)));
            }
        });
        c.fill(whole, rad, self.ink, 1.0);
        c.fill(r(x, y, self.w, self.h), inner, self.ground, 1.0);
        for (b, ink) in &self.caps {
            c.fill(r(x + b.x, y + b.y, b.w, b.h), 0.0, *ink, 1.0);
        }
        for t in &self.runs {
            c.text(f, t.face, t.size, &t.text, x + t.x, y + t.y, t.ink, 1.0);
        }
    }
}

fn wide_of(c: &[&Line]) -> f32 {
    c.iter().map(|l| l.wide()).max().unwrap_or(0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    fn text(g: &[Vec<Line>]) -> Vec<String> {
        g.iter()
            .flatten()
            .map(|l| match l {
                Line::Nothing => String::new(),
                Line::Title(t) => format!("# {t}"),
                Line::Keys(k, _, what) => format!("{k}: {what}"),
            })
            .collect()
    }

    #[test]
    fn groups_as_umbriel() {
        let g = list(&w(&[
            ("Mod+Return", "spawn kitty"),
            ("Mod", "spawn noctalia msg panel-toggle launcher"),
            ("Ctrl+Shift+Escape", "spawn kitty -e btop"),
            ("Mod+S", "spawn noctalia msg panel-toggle rain/mediaserver:panel"),
            ("Mod+G", "spawn /home/me/bin/game-mode-toggle"),
            ("Mod+Left", "window-focus-left"),
            ("Mod+H", "window-focus-left"),
            ("Mod+Shift+Space", "window-move-to-scratchpad"),
            ("Mod+Ctrl+Alt+Left", "window-move-to-output-left"),
            ("mod+comma", "window-consume-left"),
            ("Mod+W", "column-toggle-tabbed"),
        ]));
        let want = "# Apps|Mod+G: game-mode-toggle||# Kitty|Ctrl+Shift+Escape: -e btop|Mod+Return: kitty||# Noctalia|Mod: panel-toggle launcher|Mod+S: panel-toggle rain/mediaserver:pa…||\
                    # Focus|Mod+H: window-focus-left|Mod+←: ″||# Move & size|Mod+Ctrl+Alt+←: window-move-to-output-left|Mod+,: window-consume-left||\
                    # Windows|Mod+W: column-toggle-tabbed||# Scratchpad|Mod+Shift+Space: window-move-to-scratchpad";
        assert_eq!(text(&g).join("|"), want);
    }

    #[test]
    fn long_mistakes_are_cut_at_spaces() {
        assert_eq!(wrap("un deux trois", 7), ["un deux", "trois"].map(String::from));
        assert_eq!(wrap("un deux trois", 6), ["un", "deux", "trois"].map(String::from));
        assert_eq!(wrap("anticonstitutionnel", 10), ["anticonsti", "tutionnel"].map(String::from));
        let one = [("config.toml:2".to_string(), "mot ".repeat(60))];
        let (b, wide) = (Board::banner(true, &one, &Colours::default(), 700.0, 1.0), Board::banner(true, &one, &Colours::default(), 2560.0, 1.0));
        assert!(b.w <= 660.0 && b.h > wide.h && wide.w <= 1000.0, "{} {}", b.w, wide.w);
    }

    #[test]
    fn nine_digits_are_one_line() {
        let mut v: Vec<(String, String)> = (1..=9).map(|n| (format!("Mod+{n}"), format!("workspace-switch --index {n}"))).collect();
        v.extend((1..=8).map(|n| (format!("Mod+Shift+{n}"), format!("window-move-to-workspace --index {n}"))));
        let t = text(&list(&v));
        assert_eq!(t[..3], ["# Workspaces", "Mod+1…9: workspace-switch 1-9", "Mod+Shift+1: window-move-to-workspace 1"]);
        assert_eq!(t.len(), 10);
    }

    #[test]
    fn columns_are_even_and_keep_groups_whole() {
        let g: Vec<Vec<Line>> = [5usize, 3, 9, 4, 6].iter().map(|n| (0..*n).map(|i| if i == 0 { Line::Nothing } else { Line::Title("x".into()) }).collect()).collect();
        let tall = |n| columns(&g, n).iter().map(|c| c.len()).collect::<Vec<_>>();
        assert_eq!(tall(1), [26]);
        assert_eq!(tall(2).len(), 2);
        assert_eq!(tall(4).len(), 4);
        // A small screen gets smaller letters and more columns rather than a list that runs off it.
        let v: Vec<(String, String)> = (0..60).map(|n| (format!("Mod+F{n}"), format!("{} x{n}", ["window-close", "layout-x", "overview-x", "zoom-in"][n % 4]))).collect();
        let c = Colours::default();
        let (big, small) = (Board::shortcuts("X", "Win", &v, &c, (2560.0, 1440.0), 1.0), Board::shortcuts("X", "Win", &v, &c, (1280.0, 720.0), 1.0));
        assert!(small.h <= 600.0 && small.w <= 1280.0 && small.w > big.w, "{} {}", small.w, small.h);
    }
}
