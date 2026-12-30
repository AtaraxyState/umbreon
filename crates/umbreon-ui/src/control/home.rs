//! Who is here, what plays, the time and the weather, and six switches.
use super::*;
use alloc::format;

pub const FIRST: u16 = 20;
pub const LAST: u16 = 24;
const CARD: u16 = 20;
const SWITCH: u16 = 21;

impl Control {
    pub(super) fn home(&mut self, u: &mut Ui, b: R, pics: &mut dyn Pictures) {
        let i = &self.info;
        let me = at(u, &b, 0.0, 0.0, 497.0, 201.0);
        let line = u.s(BORDER).max(1.0);
        let inner = me.inset(line);
        match pics.get(Pic::Wallpaper, inner.w as i32) {
            Some(p) => {
                u.c.picture(p, inner, u.k * RADIUS_XL - line, 1.0);
                // Dark at the left, where the text is.
                u.c.veil(inner, u.k * RADIUS_XL - line, u.p.surface, &[(0.0, 0.92), (0.55, 0.85), (0.85, 0.48), (1.0, 0.16)]);
            }
            None => u.c.fill(me, u.rad(RADIUS_XL), u.p.surface_container, 1.0),
        }
        self.rim(u, me, Id(CARD, 0));
        if let Some(p) = pics.get(Pic::Avatar, u.s(125.0) as i32) {
            let q = at(u, &b, 13.0, 39.0, 124.0, 124.0);
            let rad = if prefs::on(S::RoundAvatar) { q.w / 2.0 } else { u.rad(RADIUS_LG) };
            u.c.picture(p, q, rad, 1.0);
            if prefs::on(S::AvatarRing) {
                u.c.border(q, rad, u.s(3.0 * BORDER), if u.hot == Some(Id(CARD, 0)) { u.p.hover } else { u.p.primary }, 1.0);
            }
        }
        let x = b.x + u.s(138.0);
        u.label(Face::Bold, TITLE * 1.12, &i.user, x, b.y + u.s(56.0), u.s(340.0), u.p.on_surface, 1.0);
        for (n, t) in i.about.iter().enumerate() {
            u.label(Face::Regular, CAPTION, t, x, b.y + u.s(82.0 + 22.0 * n as f32), u.s(340.0), u.p.on_surface_variant, 1.0);
        }

        // What plays.
        let (top, wide) = (213.0, 302.7);
        let q = at(u, &b, 0.0, top, wide, 130.0);
        u.card(q);
        self.rim(u, q, Id(CARD, 1));
        let art = at(u, &b, 11.0, top + 12.0, 106.0, 106.0);
        match i.media.as_ref().and_then(|_| pics.get(Pic::Cover, art.w as i32)) {
            Some(p) => u.c.picture(p, art, u.rad(RADIUS_LG), 1.0),
            None => u.icon(icons::DISC, 58.0, art.cx(), art.cy(), u.p.on_surface_variant, 1.0),
        }
        let (x, room) = (b.x + u.s(126.0), u.s(wide - 126.0 - 12.0));
        let far = i.media.as_ref().map_or(String::new(), |m| {
            let how = if m.playing { "Playing" } else { "Paused" };
            if m.long > 0 { format!("{how} · {} / {}", spent(m.at.clamp(0, m.long)), spent(m.long.max(1_000_000))) } else { how.into() }
        });
        let (title, rest): (&str, [&str; 2]) = match &i.media {
            None => ("Nothing Playing", ["Idle", ""]),
            Some(m) => (
                if m.title.is_empty() { "Unknown track" } else { &m.title },
                [if m.artist.is_empty() { "Unknown artist" } else { &m.artist }, &far],
            ),
        };
        let y = q.cy() - if rest[1].is_empty() { u.s(11.0) } else { u.s(22.0) };
        u.label(Face::Regular, BODY * 0.95, title, x, y, room, u.p.on_surface, 1.0);
        for (n, t) in rest.iter().enumerate() {
            u.label(Face::Regular, CAPTION, t, x, y + u.s(22.0 * (n + 1) as f32), room, if n == 1 && i.media.as_ref().is_some_and(|m| m.playing) { u.p.primary } else { u.p.on_surface_variant }, 1.0);
        }

        // The time, the date, the weather.
        let q = at(u, &b, 0.0, top + 142.0, wide, 92.0);
        u.card(q);
        self.rim(u, q, Id(CARD, 2));
        let clock = u.wide(Face::Bold, TITLE * 1.7, &i.time);
        // Nothing when it is switched off.
        let told = !i.weather.1.is_empty();
        let sky = u.s(CAPTION * 1.12) + u.s(XS);
        let text = u.wide(Face::Regular, BODY * 0.9, &i.date).max(if told { sky } else { 0.0 } + u.wide(Face::Regular, CAPTION, &i.weather.1));
        let x = floor(q.cx() - (clock + u.s(LG) + text) / 2.0) - 0.5;
        u.label(Face::Bold, TITLE * 1.7, &i.time, x, q.cy() - 0.5, clock + 1.0, u.p.primary, 1.0);
        let x = x + clock + u.s(LG);
        u.label(Face::Regular, BODY * 0.9, &i.date, x, q.cy() - if told { u.s(11.0) } else { 0.0 }, q.right() - x, u.p.on_surface, 1.0);
        if told {
            u.icon(i.weather.0, CAPTION * 1.12, x + (sky - u.s(XS)) / 2.0, q.cy() + u.s(11.0), if i.weather.0 == icons::WEATHER_CLOUD { u.p.on_surface_variant } else { u.p.primary }, 1.0);
            u.label(Face::Regular, CAPTION, &i.weather.1, x + sky, q.cy() + u.s(11.0), q.right() - x - sky, u.p.on_surface_variant, 1.0);
        }

        // The switches.
        let net = match (&i.net, i.wifi) {
            (Net::Wifi(n), _) => (wifi_icon(*n), i.net_name.as_str(), true),
            (Net::Cable, Some(true) | None) => (icons::ETHERNET, i.net_name.as_str(), true),
            (_, on) => (icons::WIFI_OFF, "Wi-Fi", on == Some(true)),
        };
        let all = [
            (net, i.wifi.is_some() || i.net == Net::Cable),
            ((if i.bluetooth == Some(true) { icons::BLUETOOTH } else { icons::BLUETOOTH_OFF }, "Bluetooth", i.bluetooth == Some(true)), i.bluetooth.is_some()),
            ((if i.caffeine { icons::CAFFEINE_ON } else { icons::CAFFEINE_OFF }, "Caffeine", i.caffeine), true),
            ((if i.night { icons::NIGHTLIGHT_ON } else { icons::NIGHTLIGHT_OFF }, "Night Light", i.night), true),
            ((if i.quiet { icons::BELL_OFF } else { icons::BELL }, "DND", i.quiet), true),
            (
                match i.power {
                    Some(0) => (icons::POWERSAVER, "Power Saver", true),
                    Some(2) => (icons::PERFORMANCE, "Performance", true),
                    _ => (icons::BALANCED, "Balanced", false),
                },
                i.power.is_some(),
            ),
        ];
        let (x, w, h) = (wide + 12.0, (497.0 - wide - 24.0) / 2.0, 70.0);
        for (n, ((g, name, on), enabled)) in all.iter().enumerate() {
            let q = at(u, &b, x + (n % 2) as f32 * (w + 12.0), top + (n / 2) as f32 * (h + 12.0), w, h);
            let id = Id(SWITCH, n as u32);
            let s = u.skin(if *on { Look::Primary } else { Look::Default }, id, false, *enabled);
            let a = if *enabled { 1.0 } else { DISABLED };
            u.wear(q, u.rad(RADIUS_XL), &s, a);
            if prefs::on(S::ShortcutLabels) {
                u.icon(*g, TITLE * 1.35, q.cx(), q.y + u.s(24.0), s.ink, a);
                u.centred(Face::Regular, MINI, name, q.cx(), q.y + u.s(48.0), q.w - u.s(16.0), s.ink, a);
            } else {
                u.icon(*g, TITLE * 1.35, q.cx(), q.cy(), s.ink, a);
            }
            if *enabled {
                u.hit(q, id);
            }
        }
    }

    /// The outline of something that can be clicked.
    fn rim(&self, u: &mut Ui, q: R, id: Id) {
        let hot = u.hot == Some(id);
        if hot || prefs::on(S::CardBorders) {
            u.c.border(q, u.rad(RADIUS_XL), u.s(BORDER).max(1.0), if hot { u.p.hover } else { u.p.outline_variant }, 1.0);
        }
        u.hit(q, id);
    }

    pub(super) fn click_home(&mut self, id: Id, a: &At, right: bool) -> Go {
        let i = &mut self.info;
        match id {
            Id(CARD, 0) => Go::Do(What::Panel("wallpaper")),
            Id(CARD, n) => {
                let to = if n == 1 { 1 } else { 8 };
                self.go(to, a.now);
                Go::Act(Act::Tab(to))
            }
            // A right click goes to the page.
            Id(SWITCH, n @ (0 | 1 | 5)) if right => {
                let to = [6, 7, 0, 0, 0, 5][n as usize];
                self.go(to, a.now);
                Go::Act(Act::Tab(to))
            }
            Id(SWITCH, 0) => i.wifi.map_or(Go::Stay, |on| Go::Act(Act::Wifi(!on))),
            Id(SWITCH, 1) => i.bluetooth.map_or(Go::Stay, |on| Go::Act(Act::Bluetooth(!on))),
            Id(SWITCH, 2) => Go::Act(Act::Caffeine(!i.caffeine)),
            Id(SWITCH, 3) => Go::Act(Act::NightLight(!i.night)),
            Id(SWITCH, 4) => Go::Act(Act::Quiet(!i.quiet)),
            Id(SWITCH, 5) => Go::Act(Act::Power(i.power.map_or(1, |p| (p + 1) % 3))),
            _ => Go::Stay,
        }
    }
}

/// "3:07" or "1:02:03" from microseconds.
fn spent(t: i64) -> String {
    let s = t / 1_000_000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}
