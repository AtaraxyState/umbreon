//! How loud everything is, and where the sound goes.
use super::*;
use alloc::format;

pub const FIRST: u16 = 30;
pub const LAST: u16 = 34;
/// Of the output (0), the input (1), then applications by number, from 2.
pub const SLIDER: u16 = 30;
const MUTE: u16 = 31;
const MORE: u16 = 32;
/// Menus: outputs, inputs.
const OUT: u16 = 33;
const IN: u16 = 34;

const ROW: f32 = 58.0;

impl Control {
    pub(super) fn audio(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures) {
        self.device(u, &b, 0.0, 0);
        self.device(u, &b, 254.5, 1);

        let q = at(u, &b, 0.0, 122.0, 497.0, 326.0);
        u.card(q);
        u.label(Face::Bold, TITLE, "Application Volumes", b.x + u.s(MD), b.y + u.s(146.0), u.s(400.0), u.p.on_surface, 1.0);
        let room = at(u, &b, 12.0, 166.0, 473.0, 270.0);
        if self.info.apps.is_empty() {
            u.nothing(room.x, room.y, room.w, "No Application Audio", "No application playback streams are currently available.");
        }
        let all = u.s((ROW + SM) * self.info.apps.len() as f32 - SM);
        let (view, down) = self.roll(u, room, all);
        for n in 0..self.info.apps.len() {
            let a = self.info.apps[n].clone();
            let q = r(view.x, round(view.y + u.s((ROW + SM) * n as f32) - down), view.w, u.s(ROW));
            if q.bottom() < room.y || q.y > room.bottom() {
                continue;
            }
            u.well(q);
            let icon = r(q.x + u.s(MD), round(q.cy() - u.s(14.0)), u.s(28.0), u.s(28.0));
            let mut x = icon.x;
            if let Some(p) = pics.get(Pic::Sound(a.id), icon.w as i32) {
                u.c.picture(p, icon, u.rad(RADIUS_MD), 1.0);
                x = icon.right() + u.s(SM);
            }
            let mute = r(q.right() - u.s(MD + 32.0), round(q.cy() - u.s(16.0)), u.s(32.0), u.s(32.0));
            let end = mute.x - u.s(MD);
            let (w, y) = (end - u.s(60.0 + SM) - x, q.y + u.s(19.5));
            let title = if a.what.is_empty() { w } else { (w - u.s(XS)) * 0.68 };
            let done = u.label(Face::Bold, BODY, &a.name, x, y, title, u.p.on_surface, 1.0);
            if !a.what.is_empty() {
                u.label(Face::Regular, CAPTION, &a.what, x + done + u.s(XS), y, w - done - u.s(XS), u.p.on_surface_variant, 1.0);
            }
            u.label_end(Face::Bold, BODY, &percent(a.level.at), end, y, u.p.on_surface, 1.0);
            let id = a.id + 2;
            self.rail(u, r(x, q.y + u.s(30.0), end - x, u.s(20.0)), Id(SLIDER, id), a.level.at, 8.0, 18.0, true);
            let (g, look) = if a.level.mute { (icons::VOLUME_MUTE, Look::Danger) } else { (icons::VOLUME_HIGH, Look::Default) };
            u.button(mute, Id(MUTE, id), look, Some(g), BODY, "", false, true);
        }
        self.rolled(u);

        if let Some((kind @ (OUT | IN), x, y)) = self.menu {
            let (names, on) = if kind == OUT { &self.info.outputs } else { &self.info.inputs };
            let lines: Vec<String> = names.iter().enumerate().map(|(n, t)| if n == *on { format!("• {t}") } else { t.clone() }).collect();
            let lines: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
            let wide = lines.iter().map(|t| u.wide(Face::Regular, CAPTION, t) / u.k).fold(0.0, f32::max);
            u.menu(x, y, (wide + 30.0).clamp(200.0, 340.0), &b, kind, &lines);
        }
    }

    fn device(&mut self, u: &mut Ui, b: &R, x: f32, n: u32) {
        let q = at(u, b, x, 0.0, 242.5, 110.0);
        u.card(q);
        let (title, none, d) = if n == 0 { ("Output", "No output device selected", &self.info.output) } else { ("Input", "No input device selected", &self.info.input) };
        let (name, level, some) = d.as_ref().map_or((none, Level::default(), false), |d| (d.name.as_str(), d.level, true));
        let left = q.x + u.s(MD);
        u.label(Face::Bold, TITLE, title, left, b.y + u.s(24.0), u.s(180.0), u.p.on_surface, 1.0);
        u.label(Face::Regular, CAPTION, name, left, b.y + u.s(46.0), u.s(182.0), u.p.on_surface_variant, 1.0);
        let more = at(u, b, x + 198.9, 18.0, 32.0, 32.0);
        // Another device can be chosen even when the one in use could not be read.
        let listed = !(if n == 0 { &self.info.outputs } else { &self.info.inputs }).0.is_empty();
        u.button(more, Id(MORE, n), Look::Ghost, Some(icons::MORE_VERTICAL), CAPTION, "", false, some || listed);
        self.rail(u, at(u, b, x + 12.0, 60.0, 137.0, 38.0), Id(SLIDER, n), level.at, 8.0, 18.0, some);
        u.label_end(Face::Bold, BODY, &percent(level.at), q.x + u.s(191.0), b.y + u.s(79.0), u.p.on_surface, 1.0);
        let g = match (n, level.mute) {
            (0, false) => icons::VOLUME_HIGH,
            (0, true) => icons::VOLUME_MUTE,
            (_, false) => icons::MICROPHONE,
            (_, true) => icons::MICROPHONE_MUTE,
        };
        let look = if level.mute { Look::Danger } else { Look::Default };
        u.button(at(u, b, x + 198.9, 63.0, 32.0, 32.0), Id(MUTE, n), look, Some(g), BODY, "", false, some);
    }

    fn voice(n: u32) -> Voice {
        match n {
            0 => Voice::Out,
            1 => Voice::In,
            n => Voice::App(n - 2),
        }
    }

    pub(super) fn level(&self, n: u32) -> Option<Level> {
        match n {
            0 => self.info.output.as_ref().map(|d| d.level),
            1 => self.info.input.as_ref().map(|d| d.level),
            n => self.info.apps.iter().find(|a| a.id == n - 2).map(|a| a.level),
        }
    }

    fn change(&mut self, n: u32, f: impl Fn(&mut Level)) {
        match n {
            0 => self.info.output.iter_mut().for_each(|d| f(&mut d.level)),
            1 => self.info.input.iter_mut().for_each(|d| f(&mut d.level)),
            n => self.info.apps.iter_mut().filter(|a| a.id == n - 2).for_each(|a| f(&mut a.level)),
        }
    }

    pub(super) fn set_level(&mut self, n: u32, v: f32) -> Go {
        let v = round(v * 100.0) / 100.0;
        if self.level(n).is_none_or(|l| l.at == v) {
            return Go::Stay;
        }
        self.change(n, |l| l.at = v);
        Go::Act(Act::Volume(Self::voice(n), v))
    }

    pub(super) fn click_audio(&mut self, id: Id, a: &At) -> Go {
        match id {
            Id(MUTE, n) => {
                let Some(l) = self.level(n) else { return Go::Stay };
                self.change(n, |l| l.mute = !l.mute);
                Go::Act(Act::Mute(Self::voice(n), !l.mute))
            }
            Id(MORE, n) => self.open_menu(if n == 0 { OUT } else { IN }, a),
            Id(kind @ (OUT | IN), n) if n != u32::MAX => {
                self.menu = None;
                Go::Act(if kind == OUT { Act::Output(n) } else { Act::Input(n) })
            }
            _ => Go::Stay,
        }
    }
}

fn percent(v: f32) -> String {
    format!("{}%", round(v * 100.0) as i32)
}
