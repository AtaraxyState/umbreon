//! What the computer is connected to: networks, VPNs and Bluetooth devices.
use super::*;
use alloc::format;

pub const FIRST: u16 = 40;
pub const LAST: u16 = 59;
const LEAVE_IT: u16 = 40;
const WIFI: u16 = 41;
const SCAN: u16 = 42;
/// Of a network: connect or leave, forget, unfold; then of a Bluetooth device.
const JOIN: u16 = 43;
const FORGET: u16 = 44;
const UNFOLD: u16 = 45;
const LESS: u16 = 46;
const MORE: u16 = 47;
const VPNS: u16 = 48;
const VPN: u16 = 49;
const SECRET: u16 = 50;
const CLEAR: u16 = 51;
const REVEAL: u16 = 52;
const ENTER: u16 = 53;
const CANCEL: u16 = 54;
const POWER: u16 = 55;
const VISIBLE: u16 = 56;
const LINK: u16 = 57;
const AUTO: u16 = 58;
const PAIR: u16 = 59;

/// Known and near, or only near.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Known {
    Used,
    Saved,
    New,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Station {
    pub name: String,
    pub strength: u8,
    pub locked: bool,
    pub known: Known,
    /// Its place among the saved ones, first to be tried.
    pub place: Option<i32>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Gadget {
    pub id: u64,
    pub icon: char,
    pub name: String,
    pub known: Known,
    pub battery: Option<u8>,
    pub signal: Option<u8>,
    pub busy: bool,
    pub address: String,
    pub auto: bool,
}

/// A device that wants to be paired: its name, what to do, the code to compare.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Pairing {
    pub name: String,
    pub code: String,
}

/// A row: what is at its left and right.
struct Row<'a> {
    icon: char,
    size: f32,
    name: &'a str,
    bold: bool,
    lock: bool,
    /// Small icon and text before the buttons.
    notes: &'a [(Option<char>, String)],
    busy: bool,
    buttons: &'a [(char, Look, Id)],
    /// Unfolded or not, if it can.
    open: Option<(bool, Id)>,
}

impl Control {
    /// A row that may unfold, 48 high. Its box is drawn by the caller.
    fn row(u: &mut Ui, q: R, w: &Row) {
        let cy = q.cy();
        let mut x = q.right() - u.s(MD);
        if let Some((open, id)) = w.open {
            let hot = u.hot == Some(id);
            u.icon(if open { icons::CHEVRON_UP } else { icons::CHEVRON_DOWN }, BODY, x - u.s(6.0), cy, if hot { u.p.hover } else { u.p.on_surface_variant }, 1.0);
        }
        x -= u.s(MD);
        if w.open.is_some() {
            x -= u.s(17.0);
        }
        for (g, look, id) in w.buttons.iter().rev() {
            let b = r(x - u.s(32.0), round(cy - u.s(16.0)), u.s(32.0), u.s(32.0));
            let s = u.skin(*look, *id, false, true);
            u.wear(b, u.rad(RADIUS_SM), &s, 1.0);
            u.icon(*g, BODY, b.cx(), b.cy(), s.ink, 1.0);
            u.hit(b, *id);
            x -= u.s(40.0);
        }
        if w.busy {
            u.busy = true;
            u.c.spinner(x - u.s(16.0), cy, u.s(TITLE), u.now / 900.0 - floor(u.now / 900.0), u.p.primary);
            x -= u.s(40.0);
        }
        for (g, t) in w.notes.iter().rev() {
            let wide = u.wide(Face::Regular, CAPTION, t);
            u.label(Face::Regular, CAPTION, t, x - wide, cy, wide + 1.0, u.p.on_surface_variant, 1.0);
            x -= wide + u.s(XS);
            if let Some(g) = g {
                u.icon(*g, CAPTION, x - u.s(CAPTION / 2.0), cy, u.p.on_surface_variant, 1.0);
                x -= u.s(CAPTION + XS);
            }
            x -= u.s(XS);
        }
        if w.lock {
            u.icon(icons::LOCK, TITLE, x - u.s(8.0), cy, u.p.on_surface_variant, 1.0);
            x -= u.s(24.0);
        }
        let left = q.x + u.s(24.0);
        u.icon(w.icon, w.size, left + u.s(w.size / 2.0), cy, u.p.on_surface, 1.0);
        let left = left + u.s(w.size + SM);
        u.label(if w.bold { Face::Bold } else { Face::Regular }, BODY, w.name, left, cy, x - left, u.p.on_surface, 1.0);
    }

    pub(super) fn network(&mut self, u: &mut Ui, b: R) {
        let card = at(u, &b, 0.0, 0.0, 497.0, 88.0);
        u.card(card);
        let (x, cy) = (card.x + u.s(MD), card.y + u.s(60.0));
        u.label(Face::Bold, TITLE, "Current Connection", x, card.y + u.s(24.0), u.s(400.0), u.p.on_surface, 1.0);
        let (title, detail) = (&self.info.link.0, &self.info.link.1);
        let on = self.info.net != Net::Off;
        let w = u.label(Face::Bold, BODY, if on { title } else { "Not connected" }, x, cy, u.s(260.0), u.p.on_surface, 1.0);
        u.label(Face::Regular, CAPTION, detail, x + w + u.s(SM), cy, u.s(433.0) - w, u.p.on_surface_variant, 1.0);
        // A cable is unplugged by hand.
        if matches!(self.info.net, Net::Wifi(_)) {
            let q = at(u, &b, 453.0, 44.0, 32.0, 32.0);
            let id = Id(LEAVE_IT, 0);
            let s = u.skin(Look::Danger, id, false, true);
            u.wear(q, u.rad(RADIUS_SM), &s, 1.0);
            u.icon(icons::PLUG_OFF, TITLE, q.cx(), q.cy(), s.ink, 1.0);
            u.hit(q, id);
        }

        let i = self.info.clone();
        let room = at(u, &b, 0.0, 100.0, 497.0, 348.0);
        let nets = &i.stations;
        // Heights first: what does not fit scrolls.
        let group = |k: Known| nets.iter().enumerate().filter(move |(_, s)| s.known == k);
        let open = self.open;
        let opened = |n: &Station| open == Some(crate::search::hash(&n.name)) && n.place.is_some();
        let tall = |n: &Station| if opened(n) { 48.0 + 46.0 } else { 48.0 };
        let mut wifi = 24.0 + 32.0;
        if nets.is_empty() || i.wifi != Some(true) {
            wifi += 8.0 + 20.0;
        } else {
            for (k, gap) in [(Known::Used, 8.0), (Known::Saved, 4.0), (Known::New, 4.0)] {
                let all: f32 = group(k).map(|(_, s)| tall(s) + gap).sum();
                if all > 0.0 {
                    wifi += all + if k == Known::Used { 0.0 } else { 8.0 + 21.0 };
                }
            }
        }
        let vpn = if i.vpns.is_empty() { 0.0 } else { 24.0 + 32.0 + if self.hide_vpns { 0.0 } else { 56.0 * i.vpns.len() as f32 } };
        let ask = if self.asking.is_some() { 98.0 } else { 0.0 };
        let gap = |v: f32| if v > 0.0 { v + 12.0 } else { 0.0 };
        let has_wifi = i.wifi.is_some();
        let all = u.s(gap(ask) + gap(vpn) + if has_wifi { wifi } else { 0.0 });
        let (view, down) = self.roll(u, room, all);
        let wide = view.w / u.k;
        let place = |u: &Ui, x: f32, y: f32, w: f32, h: f32| {
            let q = at(u, &view, x, y, w, h);
            r(q.x, q.y - down, q.w, q.h)
        };
        let mut y = 0.0;

        if let Some(name) = self.asking.clone() {
            let q = place(u, 0.0, y, wide, 98.0);
            u.card(q);
            u.label(Face::Bold, BODY, &format!("Enter password for {name}"), q.x + u.s(MD), q.y + u.s(23.0), q.w - u.s(24.0), u.p.on_surface, 1.0);
            let (go, no) = (u.wide(Face::Regular, BODY, "Connect") + u.s(24.0), u.wide(Face::Regular, BODY, "Cancel") + u.s(24.0));
            let (top, h) = (q.y + u.s(48.0), u.s(CONTROL));
            let mut x = q.right() - u.s(MD) - no;
            u.button(r(x, top, no, h), Id(CANCEL, 0), Look::Ghost, None, BODY, "Cancel", false, true);
            x -= u.s(SM) + go;
            u.button(r(x, top, go, h), Id(ENTER, 0), Look::Default, None, BODY, "Connect", false, !self.secret.text.is_empty());
            x -= u.s(SM + 32.0);
            u.button(r(x, top + u.s(3.0), u.s(32.0), u.s(32.0)), Id(REVEAL, 0), Look::Ghost, Some(if self.shown { icons::EYE_OFF } else { icons::EYE }), TITLE, "", false, true);
            let field = r(q.x + u.s(MD), top, x - u.s(SM) - q.x - u.s(MD), h);
            if self.shown {
                u.field(field, Id(SECRET, 0), &self.secret, true, true, "Password", Id(CLEAR, 0));
            } else {
                u.field(field, Id(SECRET, 0), &self.secret.dots(), true, true, "Password", Id(CLEAR, 0));
            }
            y += 110.0;
        }

        if !i.vpns.is_empty() {
            let q = place(u, 0.0, y, wide, vpn);
            u.card(q);
            u.label(Face::Bold, BODY, "VPNs", q.x + u.s(MD), q.y + u.s(28.0), u.s(200.0), u.p.on_surface, 1.0);
            u.toggle(q.right() - u.s(MD + 40.0) + 1.0, q.y + u.s(28.0), Id(VPNS, 0), if self.hide_vpns { 0.0 } else { 1.0 }, true);
            for (n, (name, on)) in i.vpns.iter().enumerate().take(if self.hide_vpns { 0 } else { 99 }) {
                let q = place(u, 12.0, y + 52.0 + 56.0 * n as f32, wide - 24.0, 48.0);
                u.well(q);
                let id = Id(VPN, n as u32);
                u.label(if *on { Face::Bold } else { Face::Regular }, BODY, name, q.x + u.s(MD), q.cy(), q.w - u.s(70.0), u.p.on_surface, 1.0);
                let b = r(q.right() - u.s(MD + 32.0) + 1.0, round(q.cy() - u.s(16.0)), u.s(32.0), u.s(32.0));
                let s = u.skin(if *on { Look::Danger } else { Look::Default }, id, false, true);
                u.wear(b, u.rad(RADIUS_SM), &s, 1.0);
                u.icon(if *on { icons::PLUG_OFF } else { icons::PLUG }, TITLE, b.cx(), b.cy(), s.ink, 1.0);
                if u.hot == Some(id) {
                    u.c.border(q, u.rad(RADIUS_MD), u.s(BORDER).max(1.0), u.p.hover, 1.0);
                }
                u.hit(q, id);
            }
            y += vpn + 12.0;
        }

        if has_wifi {
            let q = place(u, 0.0, y, wide, wifi);
            u.card(q);
            let cy = q.y + u.s(28.0);
            u.label(Face::Bold, BODY, "Wi-Fi", q.x + u.s(MD), cy, u.s(200.0), u.p.on_surface, 1.0);
            let right = q.right() - u.s(MD) + 1.0;
            let t = self.lever(u, 0, i.wifi == Some(true));
            u.toggle(right - u.s(40.0), cy, Id(WIFI, 0), t, true);
            let b = r(right - u.s(80.0), round(cy - u.s(16.0)), u.s(32.0), u.s(32.0));
            self.again(u, b, Id(SCAN, 0), i.wifi == Some(true));
            if i.scanning {
                u.busy = true;
                u.c.spinner(right - u.s(96.0), cy, u.s(TITLE), u.now / 900.0 - floor(u.now / 900.0), u.p.primary);
            }
            if nets.is_empty() || i.wifi != Some(true) {
                let t = if i.wifi == Some(true) { "No networks in range" } else { "Wi-Fi is off" };
                u.label(Face::Regular, BODY, t, q.x + u.s(MD), q.y + u.s(62.0), u.s(400.0), u.p.on_surface_variant, 1.0);
            } else {
                let mut top = y + 44.0;
                for (k, gap) in [(Known::Used, 8.0), (Known::Saved, 4.0), (Known::New, 4.0)] {
                    if k != Known::Used && group(k).next().is_some() {
                        top += 8.0;
                        let q = place(u, 20.0, top, 200.0, 21.0);
                        u.label(Face::Bold, MINI, if k == Known::Saved { "Saved" } else { "Available" }, q.x, q.cy() + 0.5, q.w, u.p.on_surface, 1.0);
                        top += 21.0;
                    }
                    for (n, s) in group(k) {
                        top += gap;
                        let q = place(u, 12.0, top, wide - 24.0, tall(s));
                        u.well(q);
                        let id = |kind| Id(kind, n as u32);
                        let mut buttons = Vec::new();
                        buttons.push(if k == Known::Used { (icons::PLUG_OFF, Look::Danger, id(JOIN)) } else { (icons::PLUG, Look::Default, id(JOIN)) });
                        if k != Known::New {
                            buttons.push((icons::TRASH, Look::Ghost, id(FORGET)));
                        }
                        let open = s.place.map(|_| (opened(s), id(UNFOLD)));
                        let head = r(q.x, q.y, q.w, u.s(48.0));
                        if open.is_some() {
                            u.hit(head, id(UNFOLD));
                        }
                        let notes = [(None, format!("{}%", s.strength))];
                        Self::row(
                            u,
                            head,
                            &Row { icon: wifi_icon(s.strength), size: TITLE, name: &s.name, bold: k == Known::Used, lock: s.locked, notes: &notes, busy: false, buttons: &buttons, open },
                        );
                        if let (true, Some(v)) = (opened(s), s.place) {
                            let cy = head.bottom() + u.s(20.0);
                            u.label(Face::Regular, CAPTION, "Priority", q.x + u.s(24.0), cy, u.s(200.0), u.p.on_surface_variant, 1.0);
                            let w = u.s(32.0);
                            let (more, less) = (r(q.right() - u.s(24.0) - w, round(cy - w / 2.0), w, w), r(q.right() - u.s(24.0) - w - u.s(76.0), round(cy - w / 2.0), w, w));
                            u.button(less, id(LESS), Look::Default, Some(icons::MINUS), BODY, "", false, true);
                            u.button(more, id(MORE), Look::Default, Some(icons::PLUS), BODY, "", false, true);
                            u.centred(Face::Regular, BODY, &format!("{v}"), (less.right() + more.x) / 2.0, cy, u.s(44.0), u.p.on_surface, 1.0);
                        }
                        top += tall(s);
                    }
                }
            }
        }
        self.rolled(u);
    }

    /// A small button that looks again.
    fn again(&self, u: &mut Ui, b: R, id: Id, enabled: bool) {
        let s = u.skin(Look::Ghost, id, false, enabled);
        u.c.fill(b, u.rad(RADIUS_SM), s.fill, s.fa);
        u.icon(icons::REFRESH, TITLE, b.cx(), b.cy(), s.ink, if enabled { 1.0 } else { DISABLED });
        if enabled {
            u.hit(b, id);
        }
    }

    pub(super) fn bluetooth(&mut self, u: &mut Ui, b: R) {
        let i = self.info.clone();
        let on = i.bluetooth == Some(true);
        let open = self.open;
        let opened = |g: &Gadget| open == Some(g.id as u32 ^ (g.id >> 32) as u32);
        let tall = |g: &Gadget| if opened(g) { 48.0 + if g.known == Known::New { 32.0 } else { 58.0 } } else { 48.0 };
        let groups = [("Connected", Known::Used), ("Paired", Known::Saved), ("Available", Known::New)];
        let of = |k: Known| i.gadgets.iter().enumerate().filter(move |(_, g)| g.known == k);
        let high = |k: Known| of(k).map(|(_, g)| tall(g) + 8.0).sum::<f32>();
        let ask = if i.pairing.is_some() { 142.0 } else { 0.0 };
        let mut all = 96.0 + if ask > 0.0 { ask + 12.0 } else { 0.0 };
        if on {
            for (_, k) in groups {
                if high(k) > 0.0 {
                    all += 12.0 + 56.0 + high(k);
                }
            }
        }
        let (view, down) = self.roll(u, b, u.s(all));
        let wide = view.w / u.k;
        let place = |u: &Ui, x: f32, y: f32, w: f32, h: f32| {
            let q = at(u, &view, x, y, w, h);
            r(q.x, q.y - down, q.w, q.h)
        };
        let mut y = 0.0;
        if let Some(p) = &i.pairing {
            let q = place(u, 0.0, 0.0, wide, ask);
            u.card(q);
            let x = q.x + u.s(MD);
            u.label(Face::Bold, BODY, &format!("Pair {}", p.name), x, q.y + u.s(23.0), q.w - u.s(24.0), u.p.on_surface, 1.0);
            let what = if p.code.is_empty() { "Accept the incoming pairing request?" } else { "Confirm that this code matches the one shown on the device:" };
            u.label(Face::Regular, CAPTION, what, x, q.y + u.s(50.0), q.w - u.s(24.0), u.p.on_surface_variant, 1.0);
            u.label(Face::Bold, TITLE, &p.code, x, q.y + u.s(76.0), q.w - u.s(24.0), u.p.primary, 1.0);
            let (yes, no) = (u.wide(Face::Regular, BODY, "Accept") + u.s(24.0), u.wide(Face::Regular, BODY, "Reject") + u.s(24.0));
            u.button(r(x, q.y + u.s(94.0), yes, u.s(36.0)), Id(PAIR, 1), Look::Default, None, BODY, "Accept", false, true);
            u.button(r(x + yes + u.s(SM), q.y + u.s(94.0), no, u.s(36.0)), Id(PAIR, 0), Look::Ghost, None, BODY, "Reject", false, true);
            y += ask + 12.0;
        }

        let q = place(u, 0.0, y, wide, 96.0);
        u.card(q);
        let x = q.x + u.s(MD);
        let right = q.right() - u.s(MD);
        let some = i.bluetooth.is_some();
        for (n, t) in ["Bluetooth", "Discoverable by nearby devices"].into_iter().enumerate() {
            u.label(Face::Regular, BODY, t, x, q.y + u.s(28.0 + 40.0 * n as f32), u.s(300.0), u.p.on_surface, 1.0);
        }
        let t = self.lever(u, 1, on);
        u.toggle(right - u.s(40.0), q.y + u.s(28.0), Id(POWER, 0), t, some);
        self.again(u, r(right - u.s(76.0), round(q.y + u.s(12.0)), u.s(32.0), u.s(32.0)), Id(SCAN, 1), on);
        if i.searching {
            u.busy = true;
            u.c.spinner(right - u.s(92.0), q.y + u.s(28.0), u.s(TITLE), u.now / 900.0 - floor(u.now / 900.0), u.p.primary);
        }
        let t = self.lever(u, 2, i.discoverable);
        u.toggle(right - u.s(40.0), q.y + u.s(68.0), Id(VISIBLE, 0), t, on);
        y += 108.0;

        if !on {
            let t = if some { "Bluetooth is off" } else { "Bluetooth service unavailable" };
            u.label(Face::Regular, BODY, t, view.x, view.y + u.s(y + 10.0) - down, view.w, u.p.on_surface_variant, 1.0);
        } else if i.gadgets.is_empty() {
            u.label(Face::Regular, BODY, "No devices found. Start scanning to discover nearby Bluetooth devices.", view.x, view.y + u.s(y + 10.0) - down, view.w, u.p.on_surface_variant, 1.0);
        }
        for (title, k) in groups.into_iter().filter(|_| on) {
            let h = high(k);
            if h == 0.0 {
                continue;
            }
            let q = place(u, 0.0, y, wide, 56.0 + h);
            u.card(q);
            u.label(Face::Bold, BODY, title, q.x + u.s(MD), q.y + u.s(28.0), u.s(300.0), u.p.on_surface, 1.0);
            let mut top = y + 52.0;
            for (n, g) in of(k) {
                let q = place(u, 12.0, top, wide - 24.0, tall(g));
                u.well(q);
                let id = |kind| Id(kind, n as u32 | 0x1000);
                let head = r(q.x, q.y, q.w, u.s(48.0));
                u.hit(head, id(UNFOLD));
                let mut buttons = Vec::new();
                if !g.busy {
                    buttons.push(match k {
                        Known::Used => (icons::PLUG_OFF, Look::Danger, id(LINK)),
                        Known::Saved => (icons::PLUG, Look::Default, id(LINK)),
                        Known::New => (icons::BLUETOOTH, Look::Default, id(LINK)),
                    });
                }
                if k != Known::New {
                    buttons.push((icons::TRASH, Look::Ghost, id(FORGET)));
                }
                let mut notes = Vec::new();
                notes.extend(g.battery.map(|v| (Some(icons::BATTERY), format!("{v}%"))));
                notes.extend(g.signal.filter(|_| k == Known::New).map(|v| (Some(icons::ANTENNA_BARS_5), format!("{v}%"))));
                Self::row(
                    u,
                    head,
                    &Row { icon: g.icon, size: BODY, name: &g.name, bold: k == Known::Used, lock: false, notes: &notes, busy: g.busy, buttons: &buttons, open: Some((opened(g), id(UNFOLD))) },
                );
                if opened(g) {
                    let (x, end) = (q.x + u.s(24.0), q.right() - u.s(24.0));
                    let mut cy = head.bottom() + u.s(13.0);
                    if k != Known::New {
                        u.label(Face::Regular, CAPTION, "Auto-reconnect", x, cy, u.s(200.0), u.p.on_surface_variant, 1.0);
                        u.small_toggle(end - u.s(30.0), cy, id(AUTO), if g.auto { 1.0 } else { 0.0 });
                        cy += u.s(26.0);
                    }
                    u.label(Face::Regular, CAPTION, "Address", x, cy, u.s(200.0), u.p.on_surface_variant, 1.0);
                    u.label_end(Face::Regular, CAPTION, &g.address, end, cy, u.p.on_surface, 1.0);
                }
                top += tall(g) + 8.0;
            }
            y += 56.0 + h + 12.0;
        }
        self.rolled(u);
    }

    pub(super) fn click_network(&mut self, id: Id, _: &At) -> Go {
        let n = (id.1 & 0xFFF) as usize;
        let gadget = id.1 & 0x1000 != 0;
        match id.0 {
            LEAVE_IT => Go::Act(Act::Leave),
            WIFI => Go::Act(Act::Wifi(self.info.wifi != Some(true))),
            SCAN => Go::Act(if id.1 == 0 { Act::Scan } else { Act::Search }),
            JOIN => {
                let Some(s) = self.info.stations.get(n).cloned() else { return Go::Stay };
                match s.known {
                    Known::Used => Go::Act(Act::Leave),
                    Known::New if s.locked => {
                        self.asking = Some(s.name);
                        self.secret = Field::default();
                        self.rolls[self.tab] = Roll::default();
                        Go::Draw
                    }
                    _ => Go::Act(Act::Join(s.name, None)),
                }
            }
            FORGET if gadget => self.info.gadgets.get(n).map_or(Go::Stay, |g| Go::Act(Act::Unpair(g.id))),
            FORGET => self.info.stations.get(n).map_or(Go::Stay, |s| Go::Act(Act::Forget(s.name.clone()))),
            UNFOLD => {
                let key = match gadget {
                    true => self.info.gadgets.get(n).map(|g| g.id as u32 ^ (g.id >> 32) as u32),
                    false => self.info.stations.get(n).map(|s| crate::search::hash(&s.name)),
                };
                self.open = if self.open == key { None } else { key };
                Go::Draw
            }
            LESS | MORE => {
                let d = if id.0 == LESS { -1 } else { 1 };
                match self.info.stations.get(n) {
                    Some(s) if s.place.is_some() => Go::Act(Act::Place(s.name.clone(), s.place.unwrap_or(0) + d)),
                    _ => Go::Stay,
                }
            }
            VPNS => {
                self.hide_vpns = !self.hide_vpns;
                match self.info.vpns.iter().position(|v| v.1) {
                    Some(n) if self.hide_vpns => Go::Act(Act::Vpn(n as u32, false)),
                    _ => Go::Draw,
                }
            }
            VPN => self.info.vpns.get(n).map_or(Go::Stay, |v| Go::Act(Act::Vpn(n as u32, !v.1))),
            CLEAR => {
                self.secret = Field::default();
                Go::Draw
            }
            REVEAL => {
                self.shown = !self.shown;
                Go::Draw
            }
            ENTER => self.enter(),
            CANCEL => {
                self.asking = None;
                Go::Draw
            }
            POWER => Go::Act(Act::Bluetooth(self.info.bluetooth != Some(true))),
            VISIBLE => Go::Act(Act::Discoverable(!self.info.discoverable)),
            LINK => self.info.gadgets.get(n).map_or(Go::Stay, |g| Go::Act(Act::Link(g.id, g.known != Known::Used))),
            AUTO => self.info.gadgets.get(n).map_or(Go::Stay, |g| Go::Act(Act::Auto(g.id, !g.auto))),
            PAIR => Go::Act(Act::Pair(id.1 == 1)),
            _ => Go::Stay,
        }
    }

    /// The password has been typed.
    pub(super) fn enter(&mut self) -> Go {
        match self.asking.take() {
            Some(name) if !self.secret.text.is_empty() => Go::Act(Act::Join(name, Some(core::mem::take(&mut self.secret).text))),
            other => {
                self.asking = other;
                Go::Stay
            }
        }
    }
}
