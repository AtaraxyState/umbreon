//! Screens and their brightness; how fast the computer runs, and the batteries of what is connected.
use super::*;
use alloc::format;

pub const FIRST: u16 = 36;
pub const LAST: u16 = 38;
/// Brightness of a screen.
pub const LIGHT: u16 = 36;
const PROFILE: u16 = 37;
const RESCAN: u16 = 38;

#[derive(Clone, PartialEq, Debug)]
pub struct Screen {
    pub name: String,
    pub detail: String,
    /// 0 to 1. None: it cannot be changed from here.
    pub light: Option<f32>,
}

/// What has a battery: picture, name, percent.
pub type Battery = (char, String, u8);

impl Control {
    pub(super) fn monitor(&mut self, u: &mut Ui, b: R) {
        let all = u.s(138.0 * self.info.screens.len() as f32 - 12.0);
        if self.info.screens.is_empty() {
            u.centred(Face::Regular, BODY, "No monitors available", b.cx(), b.cy(), b.w, u.p.on_surface_variant, 1.0);
        }
        let (view, down) = self.roll(u, b, all);
        for n in 0..self.info.screens.len() {
            let s = self.info.screens[n].clone();
            let q = r(view.x, view.y + u.s(138.0 * n as f32) - down, view.w, u.s(126.0));
            u.card(q);
            u.icon(icons::DEVICE_DESKTOP, TITLE, q.x + u.s(20.0), q.y + u.s(22.0), u.p.on_surface, 1.0);
            u.label(Face::Bold, BODY, &s.name, q.x + u.s(36.0), q.y + u.s(23.0), q.w - u.s(50.0), u.p.on_surface, 1.0);
            let ink = u.p.on_surface_variant;
            u.label(Face::Regular, CAPTION, &s.detail, q.x + u.s(MD), q.y + u.s(55.0), q.w - u.s(24.0), ink, 1.0);
            let text = s.light.map_or("Disabled".into(), |v| format!("{}%", round(v * 100.0) as i32));
            let w = u.wide(Face::Regular, BODY, &text).max(u.s(CONTROL_LG));
            let (end, cy) = (q.right() - u.s(MD) - w, q.y + u.s(96.0));
            u.icon(icons::BRIGHTNESS_LOW, TITLE, q.x + u.s(20.0), cy, ink, 1.0);
            u.label(Face::Regular, BODY, &text, end, cy, w, ink, 1.0);
            u.icon(icons::BRIGHTNESS_HIGH, TITLE, end - u.s(16.0), cy, ink, 1.0);
            let room = r(q.x + u.s(36.0), round(cy - u.s(19.0)), end - u.s(32.0) - q.x - u.s(36.0), u.s(CONTROL));
            self.rail(u, room, Id(LIGHT, n as u32), s.light.unwrap_or(0.0), 8.0, 18.0, s.light.is_some());
        }
        self.rolled(u);
    }

    /// Next to the title: looks for screens again.
    pub(super) fn rescan(&self, u: &mut Ui, q: R) {
        if self.info.screens.iter().any(|s| s.light.is_some()) {
            u.button(q, Id(RESCAN, 0), Look::Default, Some(icons::REFRESH), BODY, "", false, true);
        }
    }

    pub(super) fn power(&mut self, u: &mut Ui, b: R) {
        let i = &self.info;
        let mut y = 8.0;
        if let Some(now) = i.power {
            let q = at(u, &b, 4.0, y, 489.0, 102.0);
            u.card(q);
            u.label(Face::Bold, BODY, "Power Profile", q.x + u.s(MD), q.y + u.s(28.0), u.s(300.0), u.p.on_surface, 1.0);
            let items = [(Some(icons::POWERSAVER), "Power Saver"), (Some(icons::BALANCED), "Balanced"), (Some(icons::PERFORMANCE), "Performance")];
            let ground = u.p.surface;
            u.segments(at(u, &b, 16.0, y + 52.0, 465.0, 38.0), PROFILE, &items, now as usize, ground, CAPTION);
            y += 114.0;
        }
        if !i.batteries.is_empty() {
            let q = at(u, &b, 4.0, y, 489.0, 83.0 + 29.0 * (i.batteries.len() - 1) as f32);
            u.card(q);
            u.label(Face::Bold, BODY, "Connected Devices", q.x + u.s(MD), q.y + u.s(28.0), u.s(300.0), u.p.on_surface, 1.0);
            for (n, (g, name, percent)) in i.batteries.iter().enumerate() {
                let cy = q.y + u.s(62.0 + 29.0 * n as f32);
                u.icon(*g, BODY, q.x + u.s(19.0), cy, u.p.on_surface_variant, 1.0);
                u.label(Face::Regular, CAPTION, name, q.x + u.s(34.0), cy, u.s(380.0), u.p.on_surface, 1.0);
                u.label(Face::Regular, CAPTION, &format!("{percent}%"), q.right() - u.s(44.0), cy, u.s(44.0), u.p.on_surface_variant, 1.0);
            }
        }
    }

    pub(super) fn set_light(&mut self, n: u32, v: f32) -> Go {
        let v = round(v * 100.0) / 100.0;
        match self.info.screens.get_mut(n as usize) {
            Some(s) if s.light.is_some_and(|l| l != v) => {
                s.light = Some(v);
                Go::Act(Act::Light(n, v))
            }
            _ => Go::Stay,
        }
    }

    pub(super) fn click_power(&mut self, id: Id) -> Go {
        match id {
            Id(PROFILE, n) => {
                self.info.power = Some(n as u8);
                Go::Act(Act::Power(n as u8))
            }
            Id(RESCAN, _) => Go::Act(Act::Rescan),
            _ => Go::Stay,
        }
    }
}
