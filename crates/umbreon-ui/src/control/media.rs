//! What plays: cover, title, how far it is, buttons; and bars that follow the sound.
use super::*;

pub const FIRST: u16 = 25;
pub const LAST: u16 = 29;
const BUTTON: u16 = 25;
pub const SEEK: u16 = 26;
const PLAYERS: u16 = 27;
const CHOICE: u16 = 28;

impl Control {
    pub(super) fn media(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures) {
        let wide = if self.plain { 497.0 } else { 323.3 };
        let card = at(u, &b, 0.0, 0.0, wide, 448.0);
        u.card(card);
        u.label(Face::Bold, TITLE, "Now Playing", b.x + u.s(MD), b.y + u.s(28.0), u.s(200.0), u.p.on_surface, 1.0);
        let some = !self.info.players.is_empty();
        let q = at(u, &b, wide - 43.7, 12.0, 32.0, 32.0);
        u.button(q, Id(PLAYERS, 0), if some { Look::Ghost } else { Look::Default }, Some(icons::HEADPHONES), BODY, "", false, some);

        let i = &self.info;
        let (x, room) = (b.x + u.s(MD), u.s(wide - 24.0));
        let album = i.media.as_ref().map_or("", |m| m.album.as_str());
        // The album's line pushes the others up.
        let up: f32 = if album.is_empty() { 0.0 } else { 29.0 };
        let side = 208.0 - up;
        if i.media.is_some() {
            let q = at(u, &b, floor((wide - side) / 2.0), 52.0, side, side);
            if let Some(p) = pics.get(Pic::Cover, q.w as i32) {
                u.c.picture(p, q, u.rad(RADIUS_XL), 1.0);
            }
        }
        let (title, artist) = i.media.as_ref().map_or(("Nothing Playing", "Start playback in any app"), |m| (m.title.as_str(), m.artist.as_str()));
        u.label(Face::Bold, TITLE, title, x, b.y + u.s(284.0 - up), room, u.p.primary, 1.0);
        u.label(Face::Regular, BODY, artist, x, b.y + u.s(315.0 - up), room, u.p.on_surface_variant, 1.0);
        u.label(Face::Regular, CAPTION, album, x, b.y + u.s(315.0), room, u.p.secondary, 1.0);

        let (at_, long) = i.media.as_ref().map_or((0, 0), |m| (m.at, m.long));
        let v = if long > 0 { at_ as f32 / long as f32 } else { 0.0 };
        let q = at(u, &b, 12.0, 337.0, wide - 24.0, 42.0);
        self.rail(u, q, Id(SEEK, 0), v, 7.0, 16.0, long > 0);

        let m = self.info.media.as_ref();
        let (repeat, shuffle, playing) = m.map_or((0, false, false), |m| (m.repeat, m.shuffle, m.playing));
        let all = [
            (if repeat == 2 { icons::REPEAT_ONCE } else { icons::REPEAT }, repeat > 0, true),
            (icons::MEDIA_PREV, false, m.is_some_and(|m| m.previous)),
            (if playing { icons::MEDIA_PAUSE } else { icons::MEDIA_PLAY }, true, true),
            (icons::MEDIA_NEXT, false, m.is_some_and(|m| m.next)),
            (icons::SHUFFLE, shuffle, true),
        ];
        let mut left = floor((wide - 252.0) / 2.0);
        for (n, (g, on, enabled)) in all.into_iter().enumerate() {
            let (w, size) = if n == 2 { (44.0, TITLE + XS) } else { (40.0, TITLE) };
            let (q, id) = (at(u, &b, left, 391.0 + (44.0 - w) / 2.0, w, w), Id(BUTTON, n as u32));
            let s = u.skin(if on { Look::Primary } else { Look::Ghost }, id, false, enabled);
            let a = if enabled { 1.0 } else { DISABLED };
            u.wear(q, u.rad(RADIUS_LG), &s, a);
            u.icon(g, size, q.cx(), q.cy(), s.ink, a);
            if enabled {
                u.hit(q, id);
            }
            left += w + 12.0;
        }

        if !self.plain {
            let q = at(u, &b, wide + 12.0, 0.0, 497.0 - wide - 12.0, 448.0);
            u.card(q);
            self.bars(u, at(u, &b, wide + 24.0, 11.0, 497.0 - wide - 36.0, 424.0));
        }
        if let Some((CHOICE, x, y)) = self.menu {
            let mut lines: Vec<String> = Vec::new();
            lines.push("Active player".into());
            for (n, p) in self.info.players.iter().enumerate() {
                let dot = if self.info.player == n as u32 + 1 { "• " } else { "" };
                lines.push(alloc::format!("{dot}{p}"));
            }
            let lines: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
            u.menu(x, y, 216.0, &b, CHOICE, &lines);
        }
    }

    /// 32 bands, the low ones in the middle, again upside down above.
    fn bars(&self, u: &mut Ui, b: R) {
        let n = 2 * self.info.bars.len();
        let thick = floor(b.h / (n as f32 + (n - 1) as f32 * 0.5)).max(1.0);
        let gap = floor(thick * 0.5).max(1.0);
        let top = b.y + floor((b.h - thick * n as f32 - gap * (n - 1) as f32) / 2.0);
        for i in 0..n {
            let v = self.info.bars[if i < n / 2 { n / 2 - 1 - i } else { i - n / 2 }];
            let mut w = round(v * b.w).max(1.0);
            if w > 1.0 {
                w = (round(w * 0.5) * 2.0).max(2.0);
            }
            let color = blend(u.p.secondary, u.p.tertiary, i as f32 / (n - 1) as f32);
            u.c.fill(r(b.x + floor((b.w - w) * 0.5), top + i as f32 * (thick + gap), w, thick), 0.0, color, 1.0);
        }
    }

    pub(super) fn click_media(&mut self, id: Id, a: &At) -> Go {
        let act = |p| Go::Act(Act::Play(p));
        let m = self.info.media.as_ref();
        match id {
            Id(BUTTON, 0) => act(Play::Repeat((m.map_or(0, |m| m.repeat) + 1) % 3)),
            Id(BUTTON, 1) => act(Play::Previous),
            Id(BUTTON, 2) => act(Play::Toggle),
            Id(BUTTON, 3) => act(Play::Next),
            Id(BUTTON, 4) => act(Play::Shuffle(!m.is_some_and(|m| m.shuffle))),
            Id(PLAYERS, _) => self.open_menu(CHOICE, a),
            Id(CHOICE, n) if n != u32::MAX => {
                self.menu = None;
                Go::Act(Act::Player(n))
            }
            _ => Go::Stay,
        }
    }
}
