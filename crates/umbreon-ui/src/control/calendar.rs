//! The month, the events of a day, and the weather.
use super::*;
use alloc::format;

pub const FIRST: u16 = 60;
pub const LAST: u16 = 65;
const PREVIOUS: u16 = 60;
const NEXT: u16 = 61;
const DAY: u16 = 62;
pub const EVENTS: Id = Id(7, 0);
const VIEW: u16 = 63;
const TODAY: u16 = 64;
const MONTH: u16 = 65;

/// Year, month from 1, day.
pub type Date = (i32, u32, u32);

/// The words of the user's language. Days begin with Sunday.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Words {
    pub months: [String; 12],
    pub days: [String; 7],
    pub short: [String; 7],
    /// The day weeks begin with, 0 for Sunday.
    pub first: u32,
}

/// What the page looks at.
#[derive(Clone, Copy, Default)]
pub(super) struct Leaf {
    /// Months from now, and before the last change.
    month: i32,
    was: i32,
    run: Move,
    chosen: Option<Date>,
    hourly: bool,
    alone: bool,
}

fn long(y: i32, m: u32) -> u32 {
    match m {
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 0 for Sunday.
pub fn weekday((y, m, d): Date) -> u32 {
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    (y + y / 4 - y / 100 + y / 400 + t[m as usize - 1] + d as i32).rem_euclid(7) as u32
}

/// The number of the week a Thursday is in: weeks belong to the year their Thursday is in.
fn week((y, m, d): Date) -> u32 {
    ((1..m).map(|m| long(y, m)).sum::<u32>() + d - 1) / 7 + 1
}

fn shift((y, m, _): Date, by: i32) -> (i32, u32) {
    let n = y * 12 + m as i32 - 1 + by;
    (n.div_euclid(12), n.rem_euclid(12) as u32 + 1)
}

impl Control {
    pub(super) fn calendar(&mut self, u: &mut Ui, b: R) {
        let (today, l) = (self.info.today, self.leaf);
        let chosen = l.chosen.unwrap_or(today);
        let wide = if l.alone { 497.0 } else { 291.0 };
        let card = at(u, &b, 0.0, 0.0, wide, 448.0);
        u.card(card);
        u.label(Face::Medium, TITLE, &self.info.date, card.x + u.s(MD), card.y + u.s(24.0), u.s(wide - 24.0), u.p.secondary, 1.0);
        u.hit(at(u, &b, 12.0, 12.0, wide - 24.0, 24.0), Id(TODAY, 0));
        let (year, month) = shift(today, l.month);
        let name = format!("{} {year}", self.info.words.months[month as usize - 1]);
        u.centred(Face::Bold, TITLE + XS, &name, card.x + u.s(wide / 2.0) - 0.5, card.y + u.s(63.0), u.s(wide - 116.0), u.p.on_surface, 1.0);
        if (l.month, chosen) != (0, today) {
            u.hit(at(u, &b, 60.0, 44.0, wide - 120.0, 38.0), Id(MONTH, 0));
        }
        for (x, g, id) in [(12.0, icons::CHEVRON_LEFT, PREVIOUS), (wide - 50.0, icons::CHEVRON_RIGHT, NEXT)] {
            u.button(at(u, &b, x, 44.0, 38.0, 38.0), Id(id, 0), Look::Ghost, Some(g), BODY, "", false, true);
        }

        // The old month leaves, then the new one comes.
        let (half, n) = (lasts(FAST), u.now - l.run.start);
        let room = r(card.x + u.s(MD), card.y + u.s(88.0), u.s(wide - 24.0), u.s(350.0));
        let going = l.run.ms > 0.0 && n < 2.0 * half;
        let way = if l.month > l.was { room.w } else { -room.w };
        let (shown, dx, alpha) = if !going {
            (l.month, 0.0, 1.0)
        } else if n < half {
            let (t, _) = Move::new(l.run.start, FAST).at(u.now);
            (l.was, -way * t, 1.0 - 0.3 * t)
        } else {
            let (t, _) = Move::new(l.run.start + half, FAST).at(u.now);
            (l.month, way * (1.0 - t), 0.7 + 0.3 * t)
        };
        u.busy |= going;
        let (clip, old) = (u.c.clip, u.c.alpha);
        u.c.clip = room.both(&clip);
        u.c.alpha = old * alpha;
        self.grid(u, r(room.x + round(dx), room.y, room.w, room.h), shift(today, shown), chosen, !going);
        (u.c.clip, u.c.alpha) = (clip, old);

        if !l.alone {
            let q = at(u, &b, 303.0, 0.0, 194.0, 448.0);
            u.card(q);
            let w = &self.info.words;
            let title = format!("{} {} {}", w.days[weekday(chosen) as usize], chosen.2, w.months[chosen.1 as usize - 1]);
            u.label(Face::Bold, TITLE, &title, q.x + u.s(MD), q.y + u.s(24.0), q.w - u.s(24.0), u.p.on_surface, 1.0);
            u.label(Face::Regular, BODY, "No events.", q.x + u.s(LG), q.y + u.s(63.0), q.w - u.s(32.0), u.p.on_surface_variant, 1.0);
        }
    }

    fn grid(&self, u: &mut Ui, b: R, (year, month): (i32, u32), chosen: Date, live: bool) {
        let (today, w) = (self.info.today, &self.info.words);
        let weeks = prefs::on(prefs::S::WeekNums);
        // Their numbers take less room than a day.
        let lead = if weeks { u.s(26.0) } else { 0.0 };
        let step = (b.w - lead + u.s(SM)) / 7.0;
        let col = step - u.s(SM);
        let centre = |n: u32| b.x + lead + col / 2.0 + step * n as f32;
        for n in 0..7 {
            let d = (w.first + n) % 7;
            let ink = if d == 0 || d == 6 { u.p.secondary } else { u.p.on_surface_variant };
            u.centred(Face::Medium, CAPTION, &w.short[d as usize], centre(n) - 0.5, b.y + u.s(12.0), step, ink, 1.0);
        }
        let before = (weekday((year, month, 1)) + 7 - w.first) % 7;
        let ((py, pm), (ny, nm)) = (shift((year, month, 1), -1), shift((year, month, 1), 1));
        let (last, past) = (long(year, month), long(py, pm));
        let side = floor(col.min(u.s(CONTROL_LG)));
        let day = |i: u32| {
            if i < before {
                ((py, pm, past - before + i + 1), false)
            } else if i - before >= last {
                ((ny, nm, i - before - last + 1), false)
            } else {
                ((year, month, i - before + 1), true)
            }
        };
        for row in (0..6).filter(|_| weeks) {
            let thursday = day(row * 7 + (4 + 7 - w.first) % 7).0;
            u.centred(Face::Medium, CAPTION, &format!("{}", week(thursday)), b.x + u.s(11.0), b.y + u.s(47.5 + 56.0 * row as f32), lead, u.p.secondary, 0.75);
        }
        for i in 0..42 {
            let (date, inside) = day(i);
            let (cx, cy) = (centre(i % 7), b.y + u.s(47.5 + 56.0 * (i / 7) as f32));
            let q = r(floor(cx - side / 2.0), floor(cy - side / 2.0), side, side);
            let id = Id(DAY, i);
            let on = inside && date == chosen;
            let mut s = u.skin(if on { Look::Primary } else { Look::Ghost }, id, false, true);
            if !on && u.hot != Some(id) {
                s.ink = match inside {
                    false => u.p.on_surface_variant,
                    true if date == today => u.p.primary,
                    _ => u.p.on_surface,
                };
            }
            u.wear(q, u.rad(RADIUS_MD), &s, 1.0);
            let face = if inside && !on { Face::Bold } else { Face::Regular };
            u.centred(face, BODY, &format!("{}", date.2), q.cx(), q.cy(), q.w, s.ink, if inside || u.hot == Some(id) { 1.0 } else { 0.75 });
            if live {
                u.hit(q, id);
            }
        }
    }

    fn turn(&mut self, by: i32, now: f32) -> Go {
        let l = &mut self.leaf;
        (l.was, l.month, l.run) = (l.month, l.month + by, Move::new(now, 2.0 * FAST));
        Go::Draw
    }

    pub(super) fn calendar_wheel(&mut self, a: &At, up: f32) -> Go {
        self.turn(if up > 0.0 { -1 } else { 1 }, a.now)
    }

    /// Next to the title: shows the events or not.
    pub(super) fn calendar_button(&self, u: &mut Ui, q: R) {
        let on = !self.leaf.alone;
        u.button(q, EVENTS, Look::Default, Some(if on { icons::CALENDAR_EVENT } else { icons::CALENDAR_OFF }), BODY, "", on, true);
    }

    pub(super) fn click_calendar(&mut self, id: Id, a: &At) -> Go {
        let (today, l) = (self.info.today, self.leaf);
        match id.0 {
            PREVIOUS => self.turn(-1, a.now),
            NEXT => self.turn(1, a.now),
            TODAY | MONTH => {
                self.leaf.chosen = None;
                if l.month != 0 { self.turn(-l.month, a.now) } else { Go::Draw }
            }
            DAY => {
                let (y, m) = shift(today, l.month);
                let before = (weekday((y, m, 1)) + 7 - self.info.words.first) % 7;
                let n = id.1 as i32 - before as i32 + 1;
                let (by, d) = if n < 1 {
                    let (y, m) = shift((y, m, 1), -1);
                    (-1, long(y, m) as i32 + n)
                } else if n > long(y, m) as i32 {
                    (1, n - long(y, m) as i32)
                } else {
                    (0, n)
                };
                let (y, m) = shift((y, m, 1), by);
                self.leaf.chosen = Some((y, m, d as u32));
                if by != 0 { self.turn(by, a.now) } else { Go::Draw }
            }
            VIEW => {
                self.leaf.hourly = id.1 == 1;
                Go::Draw
            }
            _ => Go::Stay,
        }
    }

    pub(super) fn click_events(&mut self) -> Go {
        self.leaf.alone = !self.leaf.alone;
        Go::Draw
    }

    /// The weather of the place in the settings, or why there is none.
    pub(super) fn weather(&mut self, u: &mut Ui, b: R) {
        let q = at(u, &b, 0.0, 0.0, 291.0, 177.0);
        u.card(q);
        let soft = u.p.on_surface_variant;
        let sky = self.info.sky.clone();
        let deg = |v: f32, s: &Sky| format!("{}{}", round(v) as i32, s.units.0);
        match &sky {
            Some(s) => {
                u.icon(s.icon, CONTROL_LG * 1.6, q.x + u.s(52.0), q.y + u.s(80.0), u.p.primary, 1.0);
                let x = q.x + u.s(100.0);
                u.label(Face::Bold, TITLE * 1.9, &deg(s.now, s), x, q.y + u.s(66.0), u.s(180.0), u.p.on_surface, 1.0);
                u.label(Face::Medium, BODY * 1.1, &s.said, x, q.y + u.s(100.0), u.s(180.0), u.p.on_surface, 1.0);
                if prefs::on(prefs::S::ShowPlace) {
                    u.icon(icons::MAP_PIN, BODY, x + u.s(6.0), q.y + u.s(126.0), soft, 1.0);
                    u.label(Face::Regular, BODY, &s.place, x + u.s(18.0), q.y + u.s(126.0), u.s(165.0), soft, 1.0);
                }
            }
            None => {
                u.icon(icons::MAP_PIN_OFF, CONTROL_LG, q.x + u.s(26.0), q.y + u.s(87.5), soft, 1.0);
                let x = q.x + u.s(60.0);
                let none = self.info.sky_said.is_empty() && !prefs::text(prefs::S::Place).is_empty();
                let (title, why) = match () {
                    _ if prefs::text(prefs::S::Place).is_empty() => ("No location set", "Add your address in Location settings."),
                    _ if none => ("Loading weather…", "Asking Open-Meteo."),
                    _ => ("Weather unavailable", self.info.sky_said.as_str()),
                };
                u.label(Face::Bold, BODY * 1.1, title, x, q.y + u.s(67.0), u.s(222.0), u.p.on_surface, 1.0);
                for (n, t) in u.f.wrap(Face::Regular, why, text(BODY) * u.k, u.s(227.0), 4).iter().enumerate() {
                    u.label(Face::Regular, BODY, t, x, q.y + u.s(92.0 + 20.0 * n as f32), u.s(228.0), soft, 1.0);
                }
            }
        }
        let q = at(u, &b, 0.0, 189.0, 291.0, 258.0);
        u.card(q);
        let values: [String; 9] = match &sky {
            Some(s) => [
                deg(s.feels, s),
                deg(s.low, s),
                deg(s.high, s),
                format!("{} {}", round(s.wind) as i32, s.units.1),
                s.sunrise.clone(),
                s.sunset.clone(),
                format!("{} m", round(s.elevation) as i32),
                format!("{:.1}", s.uv),
                s.zone.clone(),
            ],
            None => core::array::from_fn(|_| "--".into()),
        };
        let rows = [
            (icons::THERMOMETER, "Feels Like"),
            (icons::TEMPERATURE, "Temperature Min"),
            (icons::TEMPERATURE_SUN, "Temperature Max"),
            (icons::WIND, "Wind"),
            (icons::WEATHER_SUNRISE, "Sunrise"),
            (icons::WEATHER_SUNSET, "Sunset"),
            (icons::MOUNTAIN, "Elevation"),
            (icons::SUN, "UV Index"),
            (icons::CLOCK, "Timezone"),
        ];
        for (n, ((g, t), v)) in rows.into_iter().zip(values.iter()).enumerate() {
            let cy = b.y + u.s(214.0 + 26.0 * n as f32);
            u.icon(g, BODY + XS, q.x + u.s(21.0), cy, soft, 1.0);
            u.label(Face::Regular, BODY, t, q.x + u.s(42.0), cy, u.s(140.0), soft, 1.0);
            u.label_end(Face::Bold, BODY, v, q.right() - u.s(MD), cy, u.p.on_surface, 1.0);
        }
        let q = at(u, &b, 303.0, 0.0, 194.0, 447.0);
        u.card(q);
        let ground = u.p.surface;
        u.segments(at(u, &b, 315.0, 12.0, 170.0, 32.0), VIEW, &[(None, "Daily"), (None, "Hourly")], self.leaf.hourly as usize, ground, CAPTION);
        let Some(s) = &sky else { return };
        // One line each: when, the sky, and the temperatures.
        let lines: Vec<(String, char, String)> = if self.leaf.hourly {
            s.hours.iter().take(8).map(|(h, i, v)| (h.clone(), *i, deg(*v, s))).collect()
        } else {
            s.days.iter().take(7).map(|(d, i, lo, hi)| (d.clone(), *i, format!("{} / {}", round(*hi) as i32, deg(*lo, s)))).collect()
        };
        let step = if self.leaf.hourly { 47.0 } else { 54.0 };
        for (n, (when, icon, v)) in lines.iter().enumerate() {
            let cy = b.y + u.s(80.0 + step * n as f32);
            u.label(Face::Medium, BODY, when, q.x + u.s(MD), cy, u.s(60.0), u.p.on_surface, 1.0);
            u.icon(*icon, BODY * 1.5, q.x + u.s(88.0), cy, u.p.primary, 1.0);
            u.label_end(Face::Regular, BODY, v, q.right() - u.s(MD), cy, soft, 1.0);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn days_and_months() {
        assert_eq!((weekday((2026, 12, 27)), weekday((2000, 2, 29)), weekday((2100, 3, 1))), (0, 2, 1));
        assert_eq!((shift((2026, 12, 27), 1), shift((2026, 1, 1), -1), shift((2026, 6, 1), -18)), ((2027, 1), (2025, 12), (2024, 12)));
        // Thursdays.
        assert_eq!((week((2026, 1, 1)), week((2026, 12, 31)), week((2025, 1, 2)), week((2026, 7, 2))), (1, 53, 1, 27));
        assert_eq!((long(2100, 2), long(2028, 2), long(2026, 9)), (28, 29, 30));
    }
}
