//! The panel that locks, suspends, restarts or shuts down.
use crate::canvas::*;
use crate::edit::{Key, Mods};
use crate::font::Face;
use crate::launcher::SESSION;
use crate::num::*;
use crate::prefs::{self, S};
use crate::style::*;
use crate::ui::*;
use alloc::format;

const ITEM: u16 = 1;
const COUNT: usize = 5;
const WIDE: f32 = 152.0;
const TALL: f32 = 112.0;

/// How many side by side.
fn columns() -> usize {
    if prefs::on(S::SessionGrid) { (prefs::num(S::SessionColumns) as usize).clamp(1, COUNT) } else { COUNT }
}

#[derive(Default)]
pub struct SessionPanel {
    /// Chosen with the keyboard.
    on: Option<usize>,
}

impl Panel for SessionPanel {
    fn size(&self) -> (f32, f32) {
        let (n, rows) = (columns() as f32, COUNT.div_ceil(columns()) as f32);
        (WIDE * n + MD * (n - 1.0) + 2.0 * PADDING, TALL * rows + MD * (rows - 1.0) + 2.0 * PADDING)
    }

    fn hangs(&self) -> bool {
        prefs::pick(S::SessionAt) == 0
    }

    fn open(&mut self, _: &str, _: f32) {
        self.on = None;
    }

    fn draw(&mut self, u: &mut Ui, b: R, _: &mut dyn Pictures) {
        u.body(b, self.hangs());
        let (w, h, rad) = (u.s(WIDE), u.s(TALL), u.rad(RADIUS_LG));
        for (i, (_, icon, name, _)) in SESSION[..COUNT].iter().enumerate() {
            let (column, row) = ((i % columns()) as f32, (i / columns()) as f32);
            let q = r(b.x + u.s(PADDING) + column * (w + u.s(MD)), b.y + u.s(PADDING) + row * (h + u.s(MD)), w, h);
            let id = Id(ITEM, i as u32);
            let s = u.skin(if i == 4 { Look::Danger } else { Look::Default }, id, false, true);
            u.wear(q, rad, &s, 1.0);
            if self.on == Some(i) {
                u.c.border(q, rad, u.s(2.0), u.p.secondary, 1.0);
            }
            u.icon(*icon, 28.0, q.cx(), q.y + u.s(40.5), s.ink, 1.0);
            let wide = u.wide(Face::Regular, BODY + 1.0, name);
            u.label(Face::Regular, BODY + 1.0, name, round(q.cx() - wide / 2.0), q.y + u.s(73.0), w, s.ink, 1.0);
            // The key that does the same.
            if prefs::on(S::SessionKeys) {
                let n = u.s(21.0);
                let k = r(q.right() - n - u.s(XS), q.y + u.s(XS), n, n);
                u.c.fill(k, u.rad(RADIUS_SM), s.ink, 1.0);
                u.centred(Face::Regular, MINI, &format!("{}", i + 1), k.cx() - 0.5, k.cy(), n, if s.fa > 0.0 { s.fill } else { u.p.surface }, 1.0);
            }
            u.hit(q, id);
        }
    }

    fn key(&mut self, k: Key, _: Mods, _: f32) -> Go {
        let last = COUNT - 1;
        match k {
            Key::Escape => return Go::Close,
            Key::Up if columns() < COUNT => self.on = Some(self.on.map_or(last, |n| if n >= columns() { n - columns() } else { n })),
            Key::Down if columns() < COUNT => self.on = Some(self.on.map_or(0, |n| if n + columns() <= last { n + columns() } else { n })),
            Key::Left | Key::Up => self.on = Some(self.on.map_or(last, |n| n.saturating_sub(1))),
            Key::Right | Key::Down | Key::Tab => self.on = Some(self.on.map_or(0, |n| (n + 1).min(last))),
            Key::Enter => {
                if let Some(n) = self.on {
                    return Go::Do(What::Session(SESSION[n].0));
                }
            }
            Key::Char(c @ '1'..='5') => return Go::Do(What::Session(SESSION[c as usize - '1' as usize].0)),
            _ => return Go::Stay,
        }
        Go::Draw
    }

    fn click(&mut self, a: &At, _: bool) -> Go {
        match a.id {
            Some(Id(ITEM, n)) => Go::Do(What::Session(SESSION[n as usize].0)),
            _ => Go::Stay,
        }
    }
}
