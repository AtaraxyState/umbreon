//! The file explorer: tabs, the places at the side, the list of a folder, as Dolphin shows them with Noctalia's look. What it
//! shows comes from the program; what is to be done goes back to it as an `Ask`.
use crate::canvas::*;
use crate::edit::{Field, Key, Mods};
use crate::font::Face;
use crate::icons;
use crate::launcher::icon_of;
use crate::num::*;
use crate::style::*;
use crate::ui::*;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::cmp::Ordering;

pub const WIDE: f32 = 1100.0;
pub const TALL: f32 = 720.0;
/// Where the window is held to move it.
pub const TOP: Id = Id(400, 0);
const BACK: Id = Id(401, 0);
const AHEAD: Id = Id(402, 0);
const UP: Id = Id(403, 0);
const RELOAD: Id = Id(404, 0);
const ADDRESS: Id = Id(405, 0);
const CRUMB: u16 = 406;
const SEARCH: Id = Id(407, 0);
const CLEAR: Id = Id(408, 0);
const LOWER: Id = Id(409, 0);
const BIGGER: Id = Id(410, 0);
const CLOSE: Id = Id(411, 0);
const TAB: u16 = 412;
const SHUT: u16 = 413;
const NEW_TAB: Id = Id(414, 0);
const PLACE: u16 = 415;
const ROW: u16 = 416;
const HEAD: u16 = 417;
const SCROLL: Id = Id(418, 0);
const LIST: Id = Id(419, 0);
const HIDDEN: Id = Id(420, 0);
const RENAME: u16 = 421;

/// Heights, at 100 %.
const BAR: f32 = 56.0;
const TABS: f32 = 38.0;
const LINE: f32 = 30.0;
const SIDE: f32 = 220.0;
const FOOT: f32 = 30.0;
/// Two clicks closer than this open.
const DOUBLE: f32 = 450.0;

/// What the explorer wants from the program.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    /// What is in this folder, for the tab with this number.
    List(u32, String),
    /// Opened as a double click does.
    Open(String),
    Minimize,
    Maximize,
    /// To the clipboard, as the Explorer puts files there; `true`: cut, they move when pasted.
    Copy(Vec<String>, bool),
    /// What the clipboard holds, into this folder.
    Paste(String),
    /// To the Recycle Bin, or for good.
    Delete(Vec<String>, bool),
    /// This file or folder gets this name.
    Rename(String, String),
    /// A new folder in this one, named at once.
    NewFolder(String),
    /// These are dragged out, to wherever Windows takes them.
    Drag(Vec<String>),
    /// Windows' own menu for these, or for the folder itself when there are none, at this point of the window.
    Menu(Vec<String>, String, i32, i32),
}

/// A file or a folder.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    pub size: u64,
    /// For sorting, and as it is written.
    pub stamp: u64,
    pub when: String,
    pub hidden: bool,
}

/// A place at the side: a folder of the user, or a disk with how full it is.
#[derive(Clone, Debug)]
pub struct Place {
    pub name: String,
    pub path: String,
    pub icon: char,
    /// Free and total bytes, for a disk.
    pub room: Option<(u64, u64)>,
}

struct Tab {
    id: u32,
    path: String,
    back: Vec<String>,
    ahead: Vec<String>,
    items: Vec<Entry>,
    /// What shows, in order: places in `items`.
    shown: Vec<usize>,
    loading: bool,
    said: String,
    /// Chosen ones, by their place in `items`.
    chosen: Vec<usize>,
    /// The line the keyboard is on, and where Shift began: places in `shown`.
    cursor: usize,
    anchor: usize,
    roll: Roll,
    /// The name to be on once the folder is read, and whether the list is still to be rolled to it.
    after: Option<String>,
    reveal: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Focus {
    List,
    Address,
    Search,
}

pub struct Explorer {
    tabs: Vec<Tab>,
    on: usize,
    next: u32,
    pub places: Vec<Place>,
    pub drives: Vec<Place>,
    /// While the address is typed.
    address: Option<Field>,
    search: Field,
    focus: Focus,
    /// Column (0 name, 1 date, 2 size) and whether it goes down.
    sort: (u8, bool),
    hidden: bool,
    /// The last click, for a double one.
    last: (Option<Id>, f32),
    blink: f32,
    /// Letters typed one after the other jump to a name.
    jump: (String, f32),
    pub zoomed: bool,
    /// The scale it was last drawn at, for what the keyboard does between two drawings.
    k: f32,
    /// The name being changed in the list, and what is typed for it.
    renaming: Option<(String, Field)>,
    /// Where the button went down on a line: moved far enough from there while held, the files are dragged.
    pull: Option<(f32, f32)>,
}

/// "C:\Users\me" -> "C:\Users"; "C:\" has none.
pub fn parent(path: &str) -> Option<String> {
    let p = path.trim_end_matches('\\');
    let (head, _) = p.rsplit_once('\\')?;
    Some(if head.len() == 2 && head.ends_with(':') { format!("{head}\\") } else { head.into() })
}

pub fn join(path: &str, name: &str) -> String {
    if path.ends_with('\\') { format!("{path}{name}") } else { format!("{path}\\{name}") }
}

/// The last part of a path, as a tab says it.
fn last_part(path: &str) -> &str {
    let p = path.trim_end_matches('\\');
    match p.rsplit_once('\\') {
        Some((_, n)) if !n.is_empty() => n,
        _ => p,
    }
}

/// Names with numbers in them, as people count: "file2" before "file10".
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let take = |i: &mut core::iter::Peekable<core::str::Chars>| {
                    let mut n = String::new();
                    while let Some(c) = i.peek().copied().filter(char::is_ascii_digit) {
                        n.push(c);
                        i.next();
                    }
                    n
                };
                let (m, n) = (take(&mut x), take(&mut y));
                let (m, n) = (m.trim_start_matches('0'), n.trim_start_matches('0'));
                let o = m.len().cmp(&n.len()).then_with(|| m.cmp(n));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_lowercase().cmp(d.to_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// "1.2 MB".
pub fn bytes(v: u64) -> String {
    let (mut v, mut unit) = (v as f64, 0);
    while v >= 1024.0 && unit < 4 {
        (v, unit) = (v / 1024.0, unit + 1);
    }
    let name = ["B", "KB", "MB", "GB", "TB"][unit];
    if unit == 0 { format!("{v:.0} {name}") } else { format!("{v:.1} {name}") }
}

impl Tab {
    fn new(id: u32, path: String) -> Tab {
        Tab { id, path, back: Vec::new(), ahead: Vec::new(), items: Vec::new(), shown: Vec::new(), loading: true, said: String::new(), chosen: Vec::new(), cursor: 0, anchor: 0, roll: Roll::default(), after: None, reveal: false }
    }
}

impl Explorer {
    /// A window on `path`; the list is to be asked for.
    pub fn new(path: &str) -> (Explorer, Ask) {
        let e = Explorer {
            tabs: alloc::vec![Tab::new(1, path.into())],
            on: 0,
            next: 2,
            places: Vec::new(),
            drives: Vec::new(),
            address: None,
            search: Field::default(),
            focus: Focus::List,
            sort: (0, false),
            hidden: false,
            last: (None, -1e9),
            blink: 0.0,
            jump: (String::new(), -1e9),
            zoomed: false,
            k: 1.0,
            renaming: None,
            pull: None,
        };
        (e, Ask::List(1, path.into()))
    }

    /// The folder shown, for the title and to know when it changes.
    pub fn path(&self) -> &str {
        &self.tab().path
    }

    fn tab(&self) -> &Tab {
        &self.tabs[self.on]
    }

    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.on]
    }

    /// What a folder holds, or why it cannot be read.
    pub fn listed(&mut self, id: u32, path: &str, r: Result<Vec<Entry>, String>) {
        let (sort, hidden, search) = (self.sort, self.hidden, self.search.text.to_lowercase());
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id && t.path == path) else { return };
        // The ones chosen stay chosen, by name.
        let names: Vec<String> = t.chosen.iter().filter_map(|&i| t.items.get(i).map(|e| e.name.clone())).collect();
        let back = t.after.is_some();
        let at = t.after.take().or_else(|| t.shown.get(t.cursor).and_then(|&i| t.items.get(i)).map(|e| e.name.clone()));
        t.loading = false;
        match r {
            Ok(items) => (t.items, t.said) = (items, String::new()),
            Err(e) => (t.items, t.said) = (Vec::new(), e),
        }
        t.chosen = t.items.iter().enumerate().filter(|(_, e)| names.contains(&e.name)).map(|(i, _)| i).collect();
        Self::order(t, sort, hidden, &search);
        t.cursor = at.and_then(|n| t.shown.iter().position(|&i| t.items[i].name == n)).unwrap_or(0);
        (t.anchor, t.reveal) = (t.cursor, back);
    }

    /// A folder changed on the disk: the tabs that show it are to be read again.
    pub fn changed(&mut self, path: &str) -> Vec<Ask> {
        self.tabs.iter().filter(|t| t.path.eq_ignore_ascii_case(path)).map(|t| Ask::List(t.id, t.path.clone())).collect()
    }

    fn order(t: &mut Tab, (column, down): (u8, bool), hidden: bool, search: &str) {
        let items = &t.items;
        t.shown = (0..items.len()).filter(|&i| (hidden || !items[i].hidden) && (search.is_empty() || items[i].name.to_lowercase().contains(search))).collect();
        t.shown.sort_by(|&a, &b| {
            let (a, b) = (&items[a], &items[b]);
            let o = match column {
                1 => a.stamp.cmp(&b.stamp),
                2 => a.size.cmp(&b.size),
                _ => Ordering::Equal,
            }
            .then_with(|| natural(&a.name, &b.name));
            // Folders first, whichever way.
            b.folder.cmp(&a.folder).then(if down { o.reverse() } else { o })
        });
        t.cursor = t.cursor.min(t.shown.len().saturating_sub(1));
    }

    fn reorder(&mut self) {
        let (sort, hidden, search) = (self.sort, self.hidden, self.search.text.to_lowercase());
        for t in &mut self.tabs {
            Self::order(t, sort, hidden, &search);
        }
    }

    /// Goes to a folder in this tab.
    fn go(&mut self, path: String) -> Go {
        let t = self.tab_mut();
        if t.path != path {
            let was = core::mem::replace(&mut t.path, path);
            t.back.push(was);
            t.ahead.clear();
        }
        self.reload()
    }

    /// F5.
    pub fn refresh(&mut self) -> Go {
        self.reload()
    }

    fn reload(&mut self) -> Go {
        self.search.set("");
        self.address = None;
        self.focus = Focus::List;
        let t = self.tab_mut();
        (t.loading, t.chosen, t.cursor, t.anchor, t.roll) = (true, Vec::new(), 0, 0, Roll::default());
        Go::Files(Ask::List(t.id, t.path.clone()))
    }

    fn back(&mut self, ahead: bool) -> Go {
        let t = self.tab_mut();
        let (from, to) = if ahead { (&mut t.ahead, &mut t.back) } else { (&mut t.back, &mut t.ahead) };
        let Some(p) = from.pop() else { return Go::Stay };
        to.push(core::mem::replace(&mut t.path, p));
        self.reload()
    }

    /// To the folder above, on the line of the one it came from.
    fn up(&mut self) -> Go {
        let Some(p) = parent(self.path()) else { return Go::Stay };
        let from = String::from(last_part(self.path()));
        let g = self.go(p);
        self.tab_mut().after = Some(from);
        g
    }

    /// What is under the cursor, opened: a folder here, a file by its program.
    fn open(&mut self, n: usize) -> Go {
        let t = self.tab();
        let Some(e) = t.shown.get(n).map(|&i| &t.items[i]) else { return Go::Stay };
        let path = join(&t.path, &e.name);
        if e.folder { self.go(path) } else { Go::Files(Ask::Open(path)) }
    }

    fn new_tab(&mut self) -> Go {
        let (id, path) = (self.next, self.path().to_string());
        self.next += 1;
        let mut t = Tab::new(id, path.clone());
        let now = self.tab();
        (t.items, t.shown, t.loading) = (now.items.clone(), now.shown.clone(), false);
        self.tabs.insert(self.on + 1, t);
        self.on += 1;
        Go::Draw
    }

    fn shut(&mut self, n: usize) -> Go {
        if self.tabs.len() == 1 {
            return Go::Close;
        }
        self.tabs.remove(n);
        if self.on >= n && self.on > 0 {
            self.on -= 1;
        }
        Go::Draw
    }

    /// The keyboard goes to the line `n`: chosen alone, or with Shift from where it began.
    fn cursor_to(&mut self, n: usize, m: Mods) {
        let t = self.tab_mut();
        if t.shown.is_empty() {
            return;
        }
        let n = n.min(t.shown.len() - 1);
        t.cursor = n;
        if m.shift {
            let (a, b) = (t.anchor.min(n), t.anchor.max(n));
            t.chosen = t.shown[a..=b].to_vec();
        } else if !m.ctrl {
            (t.anchor, t.chosen) = (n, alloc::vec![t.shown[n]]);
        }
    }

    pub fn blinks(&self) -> bool {
        self.focus != Focus::List || self.renaming.is_some()
    }

    pub fn paste(&mut self, s: &str) {
        match self.focus {
            Focus::Address => self.address.get_or_insert_with(Field::default).insert(s),
            Focus::Search => {
                self.search.insert(s);
                self.reorder();
            }
            Focus::List => {}
        }
    }

    pub fn key(&mut self, k: Key, m: Mods, now: f32) -> Go {
        self.blink = now;
        if let Some((_, f)) = &mut self.renaming {
            return match k {
                Key::Enter => self.renamed(),
                Key::Escape => {
                    self.renaming = None;
                    Go::Draw
                }
                _ => {
                    f.key(k, m);
                    Go::Draw
                }
            };
        }
        // What goes for the whole window.
        match k {
            Key::Char('t') if m.ctrl => return self.new_tab(),
            Key::Char('w') if m.ctrl => return self.shut(self.on),
            Key::Tab if m.ctrl => {
                let n = self.tabs.len();
                self.on = if m.shift { (self.on + n - 1) % n } else { (self.on + 1) % n };
                return Go::Draw;
            }
            Key::Char('l') if m.ctrl => {
                let mut f = Field::default();
                f.set(self.path());
                (f.anchor, f.caret) = (0, f.text.len());
                (self.address, self.focus) = (Some(f), Focus::Address);
                return Go::Draw;
            }
            Key::Char('f') if m.ctrl => {
                self.focus = Focus::Search;
                return Go::Draw;
            }
            Key::Char('h') if m.ctrl => {
                self.hidden = !self.hidden;
                self.reorder();
                return Go::Draw;
            }

            Key::Left if m.alt => return self.back(false),
            Key::Right if m.alt => return self.back(true),
            Key::Up if m.alt => return self.up(),
            _ => {}
        }
        match self.focus {
            Focus::Address => {
                let f = self.address.get_or_insert_with(Field::default);
                match k {
                    Key::Enter => {
                        let p = f.text.trim().trim_matches('"').to_string();
                        return if p.is_empty() { Go::Stay } else { self.go(p) };
                    }
                    Key::Escape => (self.address, self.focus) = (None, Focus::List),
                    _ => _ = f.key(k, m),
                }
                Go::Draw
            }
            Focus::Search => {
                match k {
                    Key::Escape => {
                        self.search.set("");
                        self.focus = Focus::List;
                    }
                    Key::Enter | Key::Down => self.focus = Focus::List,
                    _ => _ = self.search.key(k, m),
                }
                self.reorder();
                Go::Draw
            }
            Focus::List => self.list_key(k, m, now),
        }
    }

    fn list_key(&mut self, k: Key, m: Mods, now: f32) -> Go {
        let (n, page) = (self.tab().shown.len(), (self.tab().roll.room.h / round(LINE * self.k)).max(1.0) as usize);
        let at = self.tab().cursor;
        match k {
            Key::Down => self.cursor_to(at + 1, m),
            Key::Up => self.cursor_to(at.saturating_sub(1), m),
            Key::PageDown => self.cursor_to(at + page, m),
            Key::PageUp => self.cursor_to(at.saturating_sub(page), m),
            Key::Home => self.cursor_to(0, m),
            Key::End => self.cursor_to(n.saturating_sub(1), m),
            Key::Enter => return self.open(at),
            Key::Back => return self.up(),
            Key::Escape if !self.search.text.is_empty() => {
                self.search.set("");
                self.reorder();
            }
            Key::Char('a') if m.ctrl => {
                let t = self.tab_mut();
                t.chosen = t.shown.clone();
            }
            Key::Char('c' | 'x') if m.ctrl => {
                let all = self.chosen_paths();
                return if all.is_empty() { Go::Stay } else { Go::Files(Ask::Copy(all, k == Key::Char('x'))) };
            }
            Key::Char('v') if m.ctrl => return Go::Files(Ask::Paste(self.path().into())),
            Key::Char('n') if m.ctrl && m.shift => return Go::Files(Ask::NewFolder(self.path().into())),
            Key::Delete => {
                let all = self.chosen_paths();
                return if all.is_empty() { Go::Stay } else { Go::Files(Ask::Delete(all, m.shift)) };
            }
            // Letters jump to the first name that starts with them.
            Key::Char(c) if !m.ctrl && !m.alt && !c.is_control() => {
                if now - self.jump.1 > 900.0 {
                    self.jump.0.clear();
                }
                self.jump = (format!("{}{}", self.jump.0, c.to_lowercase()), now);
                let t = self.tab();
                if let Some(p) = t.shown.iter().position(|&i| t.items[i].name.to_lowercase().starts_with(&self.jump.0)) {
                    self.cursor_to(p, Mods::default());
                }
            }
            _ => return Go::Stay,
        }
        self.show_cursor(now);
        Go::Draw
    }

    fn show_cursor(&mut self, now: f32) {
        let line = round(LINE * self.k);
        let t = self.tab_mut();
        let y = t.cursor as f32 * line;
        t.roll.show(y, line, now);
    }

    pub fn press(&mut self, a: &At) -> Go {
        self.pull = a.id.filter(|i| i.0 == ROW).map(|_| (a.x, a.y));
        if a.id == Some(SCROLL) {
            self.tab_mut().roll.drag(a.y);
            return Go::Draw;
        }
        Go::Stay
    }

    pub fn moved(&mut self, a: &At) -> Go {
        if a.held == Some(SCROLL) {
            self.tab_mut().roll.drag(a.y);
            return Go::Draw;
        }
        if let (Some(Id(ROW, n)), Some((x, y))) = (a.held, self.pull) {
            // As far as Windows asks before a drag begins (SM_CXDRAG is 4 at 100 %).
            if (a.x - x).abs() > 4.0 * self.k || (a.y - y).abs() > 4.0 * self.k {
                self.pull = None;
                let t = self.tab_mut();
                if let Some(&i) = t.shown.get(n as usize) {
                    if !t.chosen.contains(&i) {
                        (t.chosen, t.cursor, t.anchor) = (alloc::vec![i], n as usize, n as usize);
                    }
                }
                let all = self.chosen_paths();
                return if all.is_empty() { Go::Stay } else { Go::Files(Ask::Drag(all)) };
            }
        }
        Go::Stay
    }

    /// The folder files dropped here go into: a folder of the list or of the side, or else the one shown.
    pub fn folder_at(&self, id: Option<Id>) -> String {
        let t = self.tab();
        match id {
            Some(Id(ROW, n)) => match t.shown.get(n as usize).map(|&i| &t.items[i]) {
                Some(e) if e.folder => join(&t.path, &e.name),
                _ => t.path.clone(),
            },
            Some(Id(PLACE, n)) => self.places.iter().chain(self.drives.iter()).nth(n as usize).map_or(t.path.clone(), |p| p.path.clone()),
            _ => t.path.clone(),
        }
    }

    pub fn wheel(&mut self, a: &At, up: f32) -> Go {
        if self.tab_mut().roll.wheel(up, a.now) { Go::Draw } else { Go::Stay }
    }

    pub fn click(&mut self, a: &At, right: bool) -> Go {
        let Some(id) = a.id else { return Go::Stay };
        let double = self.last.0 == Some(id) && a.now - self.last.1 < DOUBLE;
        self.last = (Some(id), if double { -1e9 } else { a.now });
        self.blink = a.now;
        // A click anywhere else keeps the name typed, as in Dolphin.
        if self.renaming.is_some() && id != Id(RENAME, 0) {
            let g = self.renamed();
            if g != Go::Draw {
                return g;
            }
        }
        if right {
            return self.menu(id, a.x as i32, a.y as i32);
        }
        if id != ADDRESS && !matches!(id.0, CRUMB) {
            if self.focus == Focus::Address {
                (self.address, self.focus) = (None, Focus::List);
            }
        }
        match id {
            BACK => self.back(false),
            AHEAD => self.back(true),
            UP => self.up(),
            RELOAD => self.reload(),
            LOWER => Go::Files(Ask::Minimize),
            BIGGER => Go::Files(Ask::Maximize),
            CLOSE => Go::Close,
            NEW_TAB => self.new_tab(),
            HIDDEN => {
                self.hidden = !self.hidden;
                self.reorder();
                Go::Draw
            }
            ADDRESS => {
                let mut f = Field::default();
                f.set(self.path());
                (f.anchor, f.caret) = (0, f.text.len());
                (self.address, self.focus) = (Some(f), Focus::Address);
                Go::Draw
            }
            SEARCH => {
                self.focus = Focus::Search;
                Go::Draw
            }
            CLEAR => {
                self.search.set("");
                self.focus = Focus::List;
                self.reorder();
                Go::Draw
            }
            LIST => {
                self.focus = Focus::List;
                let t = self.tab_mut();
                t.chosen.clear();
                Go::Draw
            }
            Id(CRUMB, n) => {
                let p = self.crumbs().get(n as usize).map(|c| c.1.clone());
                match p {
                    Some(p) => self.go(p),
                    None => Go::Stay,
                }
            }
            Id(TAB, n) => {
                self.on = (n as usize).min(self.tabs.len() - 1);
                Go::Draw
            }
            Id(SHUT, n) => self.shut(n as usize),
            Id(PLACE, n) => {
                let all: Vec<&Place> = self.places.iter().chain(self.drives.iter()).collect();
                match all.get(n as usize) {
                    Some(p) => {
                        let p = p.path.clone();
                        self.go(p)
                    }
                    None => Go::Stay,
                }
            }
            Id(HEAD, c) => {
                let c = c as u8;
                self.sort = if self.sort.0 == c { (c, !self.sort.1) } else { (c, c != 0) };
                self.reorder();
                Go::Draw
            }
            Id(ROW, n) => {
                self.focus = Focus::List;
                let n = n as usize;
                if double && !right {
                    return self.open(n);
                }
                let m = Mods { shift: shift_held(), ctrl: ctrl_held(), alt: false };
                let t = self.tab_mut();
                if m.ctrl {
                    let i = t.shown[n];
                    match t.chosen.iter().position(|&c| c == i) {
                        Some(p) => _ = t.chosen.remove(p),
                        None => t.chosen.push(i),
                    }
                    (t.cursor, t.anchor) = (n, n);
                } else {
                    self.cursor_to(n, m);
                }
                Go::Draw
            }
            _ => Go::Stay,
        }
    }

    /// The files chosen, as whole paths.
    fn chosen_paths(&self) -> Vec<String> {
        let t = self.tab();
        t.shown.iter().filter(|i| t.chosen.contains(i)).map(|&i| join(&t.path, &t.items[i].name)).collect()
    }

    /// The right button on a line, or on the room around them.
    fn menu(&mut self, id: Id, x: i32, y: i32) -> Go {
        let all = match id {
            Id(ROW, n) => {
                let t = self.tab_mut();
                let Some(&i) = t.shown.get(n as usize) else { return Go::Stay };
                // A line not chosen yet is chosen alone, as in the Explorer.
                if !t.chosen.contains(&i) {
                    (t.chosen, t.cursor, t.anchor) = (alloc::vec![i], n as usize, n as usize);
                }
                self.chosen_paths()
            }
            LIST => {
                self.tab_mut().chosen.clear();
                Vec::new()
            }
            _ => return Go::Stay,
        };
        self.focus = Focus::List;
        Go::Files(Ask::Menu(all, self.path().into(), x, y))
    }

    /// The menu key: Windows' menu for what is chosen, beside the line the keyboard is on.
    pub fn menu_here(&mut self) -> Go {
        let (t, line) = (self.tab(), round(LINE * self.k));
        let room = t.roll.room;
        let y = room.y + t.cursor as f32 * line - t.roll.down + line;
        let x = room.x + 60.0 * self.k;
        let id = if t.shown.is_empty() { LIST } else { Id(ROW, t.cursor as u32) };
        self.menu(id, x as i32, y.clamp(room.y, room.bottom()) as i32)
    }

    /// F2, or "Rename" in Windows' menu: the name of the line the keyboard is on can be typed.
    pub fn rename(&mut self) -> Go {
        let t = self.tab();
        let Some(&i) = t.shown.get(t.cursor) else { return Go::Stay };
        let name = t.items[i].name.clone();
        self.rename_name(&name)
    }

    fn rename_name(&mut self, name: &str) -> Go {
        let mut f = Field::default();
        f.set(name);
        // The name without its ending is what one usually changes.
        let folder = self.tab().items.iter().any(|e| e.name == name && e.folder);
        let end = if folder { name.len() } else { name.rfind('.').filter(|&d| d > 0).unwrap_or(name.len()) };
        (f.anchor, f.caret) = (0, end);
        self.renaming = Some((name.into(), f));
        self.focus = Focus::List;
        Go::Draw
    }

    /// A folder was just made: its name is typed at once, once the list holds it.
    pub fn made(&mut self, name: &str) {
        let t = self.tab_mut();
        t.after = Some(name.into());
        self.rename_name(name);
    }

    fn renamed(&mut self) -> Go {
        let Some((from, f)) = self.renaming.take() else { return Go::Stay };
        let to = f.text.trim();
        if to.is_empty() || to == from || to.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
            return Go::Draw;
        }
        self.tab_mut().after = Some(to.into());
        Go::Files(Ask::Rename(join(self.path(), &from), to.into()))
    }

    /// Whether the pointer coming or going here is shown slowly. The lines of the list and of the side change at once: a long
    /// list crossed by the pointer would otherwise be drawn again at every frame.
    pub fn fades(id: Option<Id>) -> bool {
        id.is_some_and(|i| !matches!(i.0, ROW | PLACE | HEAD | CRUMB | TAB) && i != LIST && i != TOP && i != ADDRESS)
    }

    pub fn tip(&self, id: Id) -> Option<&'static str> {
        Some(match id {
            BACK => "Back (Alt+Left)",
            AHEAD => "Forward (Alt+Right)",
            UP => "Up (Alt+Up)",
            RELOAD => "Reload (F5)",
            NEW_TAB => "New tab (Ctrl+T)",
            HIDDEN => "Hidden files (Ctrl+H)",
            _ => return None,
        })
    }

    /// The parts of the address, each with where it leads.
    fn crumbs(&self) -> Vec<(String, String)> {
        let mut v = Vec::new();
        let mut at = String::new();
        for part in self.path().split('\\').filter(|p| !p.is_empty()) {
            at = if at.is_empty() { format!("{part}\\") } else { join(&at, part) };
            v.push((part.to_string(), at.clone()));
        }
        v
    }

    pub fn draw(&mut self, u: &mut Ui, b: R) {
        self.k = u.k;
        u.c.fill(b, 0.0, u.p.surface, 1.0);
        u.hit(r(b.x, b.y, b.w, u.s(BAR)), TOP);
        self.toolbar(u, &b);
        let mut top = b.y + u.s(BAR);
        if self.tabs.len() > 1 {
            self.tab_row(u, &b, top);
            top += u.s(TABS);
        }
        let side = r(b.x + u.s(LG), top, u.s(SIDE), b.bottom() - top - u.s(LG));
        self.side(u, side);
        let main = r(side.right() + u.s(MD), top, b.right() - side.right() - u.s(MD + LG), b.bottom() - top - u.s(LG) - u.s(FOOT));
        self.list(u, main);
        self.foot(u, r(main.x, main.bottom(), main.w, u.s(FOOT)));
    }

    fn toolbar(&mut self, u: &mut Ui, b: &R) {
        let (small, edge) = (u.s(CONTROL_SM), u.s(LG));
        let cy = b.y + u.s(BAR / 2.0);
        let y = round(cy - small / 2.0);
        let mut x = b.x + edge;
        let t = self.tab();
        let (can_back, can_ahead, can_up) = (!t.back.is_empty(), !t.ahead.is_empty(), parent(&t.path).is_some());
        for (id, g, on) in [(BACK, icons::CHEVRON_LEFT, can_back), (AHEAD, icons::CHEVRON_RIGHT, can_ahead), (UP, icons::CHEVRON_UP, can_up), (RELOAD, icons::REFRESH, true)] {
            u.button(r(x, y, small, small), id, Look::Ghost, Some(g), BODY, "", false, on);
            x += small + u.s(XS);
        }
        // From the right: the window's buttons, the search.
        let mut end = b.right() - edge;
        for (id, g) in [(CLOSE, icons::X), (BIGGER, icons::SQUARE), (LOWER, icons::MINUS)] {
            u.button(r(end - small, y, small, small), id, if id == CLOSE { Look::Default } else { Look::Ghost }, Some(g), BODY, "", false, true);
            end -= small + u.s(XS);
        }
        end -= u.s(SM);
        let lit = ((u.now - self.blink) / 530.0) as i32 % 2 == 0;
        let tall = u.s(CONTROL);
        let s = r(end - u.s(240.0), round(cy - tall / 2.0), u.s(240.0), tall);
        let cross = if self.search.text.is_empty() { 0.0 } else { small };
        u.entry(s, SEARCH, &self.search, self.focus == Focus::Search, lit, "Search…", BODY, 11.0, cross);
        if cross > 0.0 {
            u.button(r(s.right() - small - u.s(3.0), s.y + u.s(3.0), small, s.h - u.s(6.0)), CLEAR, Look::Ghost, Some(icons::CLOSE), BODY * 0.85, "", false, true);
        }
        let a = r(x + u.s(SM), s.y, s.x - x - u.s(MD + SM), tall);
        if let Some(f) = self.address.as_ref().filter(|_| self.focus == Focus::Address) {
            u.entry(a, ADDRESS, f, true, lit, "Path", BODY, 11.0, 0.0);
            return;
        }
        // The address as steps, each a way back to it.
        u.c.fill(a, u.rad(RADIUS_MD), u.p.surface_container, 1.0);
        u.hit(a, ADDRESS);
        let crumbs = self.crumbs();
        let gap = u.s(XS);
        let widths: Vec<f32> = crumbs.iter().map(|c| u.wide(Face::Medium, BODY, &c.0) + 2.0 * u.s(SM)).collect();
        let chevron = u.s(14.0);
        // Those that do not fit leave from the left.
        let room = a.w - 2.0 * u.s(SM);
        let dots = u.wide(Face::Medium, BODY, "…") + 2.0 * u.s(SM);
        let mut first = 0;
        while first + 1 < crumbs.len() && widths[first..].iter().sum::<f32>() + chevron * (crumbs.len() - first) as f32 + if first > 0 { dots + chevron } else { 0.0 } > room {
            first += 1;
        }
        let mut cx = a.x + u.s(SM);
        // What is left out shows as "…", which leads to the step before the first one seen.
        if first > 0 {
            let q = r(cx, a.y + u.s(3.0), dots, a.h - u.s(6.0));
            let id = Id(CRUMB, first as u32 - 1);
            if u.hot == Some(id) {
                u.c.fill(q, u.rad(RADIUS_SM), u.p.hover, 1.0);
            }
            u.centred(Face::Medium, BODY, "…", q.cx(), q.cy(), q.w, if u.hot == Some(id) { u.p.on_hover } else { u.p.on_surface_variant }, 1.0);
            u.hit(q, id);
            cx += dots + gap;
        }
        for (n, (name, _)) in crumbs.iter().enumerate().skip(first) {
            if n > first || first > 0 {
                u.icon(icons::CHEVRON_RIGHT, CAPTION, cx + chevron / 2.0, a.cy(), u.p.on_surface_variant, 1.0);
                cx += chevron;
            }
            let q = r(cx, a.y + u.s(3.0), widths[n], a.h - u.s(6.0));
            let id = Id(CRUMB, n as u32);
            let lastone = n + 1 == crumbs.len();
            if u.hot == Some(id) {
                u.c.fill(q, u.rad(RADIUS_SM), u.p.hover, 1.0);
            }
            let ink = if lastone { u.p.on_surface } else { u.p.on_surface_variant };
            u.centred(if lastone { Face::Bold } else { Face::Medium }, BODY, name, q.cx(), q.cy(), q.w, if u.hot == Some(id) { u.p.on_hover } else { ink }, 1.0);
            u.hit(q, id);
            cx += widths[n] + gap;
        }
    }

    fn tab_row(&mut self, u: &mut Ui, b: &R, top: f32) {
        let (edge, h) = (u.s(LG), u.s(TABS - 8.0));
        let plus = u.s(CONTROL_SM);
        let n = self.tabs.len();
        let room = b.w - 2.0 * edge - plus - u.s(SM);
        let w = floor((room / n as f32).min(u.s(240.0)));
        for (i, t) in self.tabs.iter().enumerate() {
            let q = r(b.x + edge + i as f32 * (w + u.s(XS)), top, w - u.s(XS), h);
            let id = Id(TAB, i as u32);
            let on = i == self.on;
            let fill = if on { u.p.secondary_container } else if u.hot == Some(id) { u.p.hover } else { u.p.surface_container };
            u.c.fill(q, u.rad(RADIUS_MD), fill, 1.0);
            let ink = if on { u.p.on_secondary_container } else { u.p.on_surface_variant };
            u.icon(icons::FOLDER, BODY, q.x + u.s(MD + 2.0), q.cy(), ink, 1.0);
            u.hit(q, id);
            let x = u.s(22.0);
            u.label(if on { Face::Bold } else { Face::Medium }, CAPTION, last_part(&t.path), q.x + u.s(MD) + x, q.cy(), q.w - x - u.s(MD) - h, ink, 1.0);
            u.button(r(q.right() - h + u.s(4.0), q.y + u.s(4.0), h - u.s(8.0), h - u.s(8.0)), Id(SHUT, i as u32), Look::Ghost, Some(icons::X), CAPTION, "", false, true);
        }
        u.button(r(b.x + edge + n as f32 * (w + u.s(XS)), top + round((h - plus) / 2.0), plus, plus), NEW_TAB, Look::Ghost, Some(icons::PLUS), BODY, "", false, true);
    }

    fn side(&mut self, u: &mut Ui, q: R) {
        u.card(q);
        let path = self.path().trim_end_matches('\\').to_lowercase();
        let mut y = q.y + u.s(MD);
        let mut n = 0u32;
        for (title, list) in [("Places", &self.places), ("Drives", &self.drives)] {
            u.label(Face::Bold, CAPTION, title, q.x + u.s(MD), y + u.s(10.0), q.w, u.p.on_surface_variant, 1.0);
            y += u.s(24.0);
            for p in list.iter() {
                let tall = if p.room.is_some() { u.s(44.0) } else { u.s(LINE) };
                let row = r(q.x + u.s(SM), y, q.w - 2.0 * u.s(SM), tall);
                let id = Id(PLACE, n);
                let on = p.path.trim_end_matches('\\').to_lowercase() == path;
                let s = u.skin(Look::Ghost, id, on, true);
                u.wear(row, u.rad(RADIUS_MD), &s, 1.0);
                let cy = if p.room.is_some() { row.y + u.s(15.0) } else { row.cy() };
                u.icon(p.icon, BODY + 2.0, row.x + u.s(MD + 2.0), cy, if on { s.ink } else { u.p.primary }, 1.0);
                u.label(Face::Medium, BODY, &p.name, row.x + u.s(34.0), cy, row.w - u.s(40.0), s.ink, 1.0);
                if let Some((free, all)) = p.room {
                    // How full it is, as Dolphin shows it.
                    let bar = r(row.x + u.s(34.0), row.y + u.s(29.0), row.w - u.s(46.0), u.s(5.0));
                    let used = 1.0 - free as f32 / all.max(1) as f32;
                    u.c.fill(bar, bar.h / 2.0, u.p.outline_variant, 1.0);
                    let colour = if used > 0.9 { u.p.error } else { u.p.primary };
                    u.c.fill(r(bar.x, bar.y, round(bar.w * used), bar.h), bar.h / 2.0, colour, 1.0);
                }
                u.hit(row, id);
                y += tall + u.s(2.0);
                n += 1;
            }
            y += u.s(SM);
        }
    }

    fn list(&mut self, u: &mut Ui, q: R) {
        u.card(q);
        u.hit(q, LIST);
        let (line, pad) = (u.s(LINE), u.s(MD));
        // The heads of the columns.
        let (date_w, size_w) = (u.s(150.0), u.s(90.0));
        let head = r(q.x, q.y, q.w, u.s(34.0));
        let name_x = head.x + pad + u.s(28.0);
        let size_r = head.right() - pad - u.s(12.0);
        let date_x = size_r - size_w - date_w;
        for (c, title, x, w) in [(0u8, "Name", name_x, date_x - name_x), (1, "Modified", date_x, date_w), (2, "Size", size_r - size_w, size_w)] {
            let id = Id(HEAD, c as u32);
            let q = r(x - u.s(SM), head.y + u.s(4.0), w, head.h - u.s(8.0));
            if u.hot == Some(id) {
                u.c.fill(q, u.rad(RADIUS_SM), u.p.hover, 1.0);
            }
            let sorted = self.sort.0 == c;
            let ink = if u.hot == Some(id) { u.p.on_hover } else if sorted { u.p.on_surface } else { u.p.on_surface_variant };
            let tw = if c == 2 {
                u.label_end(Face::Bold, CAPTION, title, q.right() - u.s(SM), q.cy(), ink, 1.0);
                0.0
            } else {
                u.label(Face::Bold, CAPTION, title, q.x + u.s(SM), q.cy(), q.w, ink, 1.0)
            };
            if sorted {
                let g = if self.sort.1 { icons::CHEVRON_DOWN } else { icons::CHEVRON_UP };
                let gx = if c == 2 { q.right() - u.s(SM) - u.wide(Face::Bold, CAPTION, title) - u.s(10.0) } else { q.x + u.s(SM) + tw + u.s(10.0) };
                u.icon(g, CAPTION, gx, q.cy(), ink, 1.0);
            }
            u.hit(q, id);
        }
        u.c.rule(r(q.x + pad, head.bottom(), q.w - 2.0 * pad, u.s(BORDER).max(1.0)), u.p.outline_variant, 1.0);
        let room = r(q.x, head.bottom() + u.s(XS), q.w, q.bottom() - head.bottom() - u.s(XS) - u.s(SM));
        let focus = self.focus == Focus::List;
        let hot = u.hot;
        let lit = ((u.now - self.blink) / 530.0) as i32 % 2 == 0;
        let renaming = self.renaming.as_ref();
        let t = &mut self.tabs[self.on];
        if t.shown.is_empty() {
            let say = if t.loading {
                "Loading…"
            } else if !t.said.is_empty() {
                t.said.as_str()
            } else if t.items.is_empty() {
                "This folder is empty"
            } else {
                "Nothing matches"
            };
            u.centred(Face::Regular, BODY, say, room.cx(), room.y + u.s(60.0), room.w, u.p.on_surface_variant, 1.0);
            t.roll.room = room;
            return;
        }
        let (mut down, mut more) = t.roll.at(room, t.shown.len() as f32 * line, u.now);
        // Read again or come back up: the line it is on shows, at once.
        if core::mem::take(&mut t.reveal) && t.roll.show(t.cursor as f32 * line, line, u.now) {
            t.roll.from = t.roll.down;
            (down, more) = t.roll.at(room, t.shown.len() as f32 * line, u.now);
        }
        u.busy |= more;
        let clip = u.c.clip;
        u.c.clip = room.both(&clip);
        let first = (down / line) as usize;
        let last = ((down + room.h) / line) as usize + 1;
        let alpha = if t.loading { 0.5 } else { 1.0 };
        for n in first..last.min(t.shown.len()) {
            let e = &t.items[t.shown[n]];
            let row = r(q.x + u.s(SM), room.y + n as f32 * line - down, q.w - 2.0 * u.s(SM) - u.s(12.0), line - u.s(2.0));
            let id = Id(ROW, n as u32);
            let chosen = t.chosen.contains(&t.shown[n]);
            let (fill, ink, soft) = if chosen {
                (Some(u.p.secondary_container), u.p.on_secondary_container, u.p.on_secondary_container)
            } else if hot == Some(id) {
                (Some(u.p.hover), u.p.on_hover, u.p.on_hover)
            } else {
                (None, u.p.on_surface, u.p.on_surface_variant)
            };
            if let Some(f) = fill {
                u.c.fill(row, u.rad(RADIUS_MD), f, alpha);
            }
            if focus && n == t.cursor && !chosen {
                u.c.border(row, u.rad(RADIUS_MD), u.s(BORDER).max(1.0), u.p.outline_variant, 1.0);
            }
            let a = if e.hidden { 0.55 * alpha } else { alpha };
            let g = icon_of(&e.name, e.folder);
            u.icon(g, BODY + 3.0, row.x + u.s(MD + 4.0), row.cy(), if e.folder && !chosen { u.p.primary } else { soft }, a);
            match renaming.filter(|r| r.0 == e.name) {
                Some((_, f)) => {
                    let q = r(name_x - u.s(SM), row.y + u.s(1.0), date_x - name_x - u.s(SM), row.h - u.s(2.0));
                    u.entry(q, Id(RENAME, 0), f, true, lit, "", BODY, SM, 0.0);
                }
                None => _ = u.label(Face::Regular, BODY, &e.name, name_x, row.cy(), date_x - name_x - u.s(MD), ink, a),
            }
            u.label(Face::Regular, CAPTION, &e.when, date_x, row.cy(), date_w, soft, a);
            if !e.folder {
                u.label_end(Face::Regular, CAPTION, &bytes(e.size), size_r - u.s(SM), row.cy(), soft, a);
            }
            u.hit(row, id);
        }
        u.c.clip = clip;
        u.scrollbar(r(room.x, room.y, room.w - u.s(2.0), room.h), SCROLL, t.shown.len() as f32 * line, down);
    }

    fn foot(&mut self, u: &mut Ui, q: R) {
        let t = self.tab();
        let folders = t.shown.iter().filter(|&&i| t.items[i].folder).count();
        let files = t.shown.len() - folders;
        let mut said = match (folders, files) {
            (0, f) => format!("{f} file{}", if f == 1 { "" } else { "s" }),
            (d, 0) => format!("{d} folder{}", if d == 1 { "" } else { "s" }),
            (d, f) => format!("{d} folder{}, {f} file{}", if d == 1 { "" } else { "s" }, if f == 1 { "" } else { "s" }),
        };
        if !t.chosen.is_empty() {
            let files: Vec<&Entry> = t.chosen.iter().filter_map(|&i| t.items.get(i)).filter(|e| !e.folder).collect();
            said = if files.is_empty() {
                format!("{said} · {} selected", t.chosen.len())
            } else {
                format!("{said} · {} selected ({})", t.chosen.len(), bytes(files.iter().map(|e| e.size).sum()))
            };
        }
        u.label(Face::Regular, CAPTION, &said, q.x + u.s(SM), q.cy(), q.w / 2.0, u.p.on_surface_variant, 1.0);
        let root = t.path.get(..3).unwrap_or("").to_lowercase();
        if let Some((free, all)) = self.drives.iter().find(|d| d.path.to_lowercase() == root).and_then(|d| d.room) {
            u.label_end(Face::Regular, CAPTION, &format!("{} free of {}", bytes(free), bytes(all)), q.right() - u.s(SM + CONTROL_SM + SM), q.cy(), u.p.on_surface_variant, 1.0);
        }
        let s = u.s(CONTROL_SM);
        u.button(r(q.right() - s, q.cy() - s / 2.0, s, s), HIDDEN, Look::Ghost, Some(if self.hidden { icons::EYE } else { icons::EYE_OFF }), CAPTION, "", self.hidden, true);
    }
}


/// Whether Shift or Ctrl is down, asked by the program when the click came.
static mut MODS: (bool, bool) = (false, false);
pub fn held_keys(shift: bool, ctrl: bool) {
    unsafe { MODS = (shift, ctrl) };
}
fn shift_held() -> bool {
    unsafe { MODS.0 }
}
fn ctrl_held() -> bool {
    unsafe { MODS.1 }
}
