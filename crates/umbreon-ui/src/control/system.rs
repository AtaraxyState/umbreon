//! The processor, the memory, the graphics card and the network over the last two minutes, and what the computer is.
use super::*;
use alloc::format;
use alloc::string::ToString;

/// What is measured. Lines go from 0 to 1, one value a second.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Machine {
    /// Use, heat; memory; use, memory, heat of the graphics card; down, up.
    pub lines: [Vec<f32>; 8],
    pub values: [String; 8],
    pub what: [String; 6],
    pub use_: Vec<(char, String, String)>,
    /// When the last value came, in the panel's time.
    pub since: f32,
    /// The programs that use the processor most: name, share, memory in bytes.
    pub procs: Vec<(String, f32, u64)>,
    /// The one followed on the bar, as the settings name it.
    pub watched: String,
}

const PROCESS: u16 = 80;
pub const FIRST: u16 = 80;
pub const LAST: u16 = 80;
/// Lines of the list of programs.
const ROWS: usize = 8;

impl Control {
    pub(super) fn system(&mut self, u: &mut Ui, b: R) {
        // Below what fits, the programs: the page rolls.
        let all = 448.0 + 12.0 + 52.0 + 30.0 * ROWS as f32 + 8.0;
        let (view, down) = self.roll(u, b, u.s(all));
        let wide = view.w / u.k;
        let b = r(view.x, view.y - down, view.w, view.h);
        let half = (wide - 12.0) / 2.0;
        let i = self.info.machine.clone();
        let i = &i;
        let p = u.p;
        let lines = [
            (p.primary, icons::CPU_USAGE),
            (p.error, icons::CPU_TEMPERATURE),
            (p.secondary, icons::MEMORY),
            (p.primary, icons::GPU_USAGE),
            (p.secondary, icons::MEMORY),
            (p.error, icons::TEMPERATURE),
            (p.tertiary, icons::DOWNLOAD_SPEED),
            (p.secondary, icons::UPLOAD_SPEED),
        ];
        let gpu = !i.values[3].is_empty() || !i.values[4].is_empty() || !i.values[5].is_empty();
        let cards = [("CPU", 0..2, true), ("Memory", 2..3, true), ("GPU", 3..6, gpu), ("Network", 6..8, true)];
        let slid = ((u.now - i.since) / 1000.0).clamp(0.0, 1.0);
        for (n, (title, which, shown)) in cards.into_iter().enumerate() {
            if !shown {
                continue;
            }
            let (x, w) = if n == 3 && !gpu { (0.0, wide) } else { ((n % 2) as f32 * (half + 12.0), half) };
            let y = (n / 2) as f32 * 136.7;
            let q = at(u, &b, x, y, w, 124.7);
            u.card(q);
            u.label(Face::Bold, TITLE, title, q.x + u.s(MD), q.y + u.s(20.0), u.s(200.0), u.p.on_surface, 1.0);
            let g = at(u, &b, x + 12.0, y + 35.0, w - 24.0, 63.0);
            let series: Vec<(&[f32], u32)> = which.clone().map(|l| (i.lines[l].as_slice(), lines[l].0)).collect();
            u.c.graph(g, &series, slid, 0.75 * u.k, u.k);
            let widths: Vec<f32> = which.clone().map(|l| if i.values[l].is_empty() { 0.0 } else { u.s(CAPTION + XS) + u.wide(Face::Regular, CAPTION, &i.values[l]) }).collect();
            let some = widths.iter().filter(|w| **w > 0.0).count().max(1);
            let mut x = q.cx() - (widths.iter().sum::<f32>() + u.s(MD) * (some - 1) as f32) / 2.0;
            for (l, w) in which.zip(widths) {
                if w > 0.0 {
                    let cy = q.y + u.s(111.0);
                    u.icon(lines[l].1, CAPTION, x + u.s(CAPTION / 2.0), cy, lines[l].0, 1.0);
                    u.label(Face::Regular, CAPTION, &i.values[l], x + u.s(CAPTION + XS), cy, w, lines[l].0, 1.0);
                    x += w + u.s(MD);
                }
            }
        }

        let y = 273.4;
        for (n, title) in ["System", "Resources"].into_iter().enumerate() {
            let q = at(u, &b, n as f32 * (half + 12.0), y, half, 174.6);
            u.card(q);
            u.label(Face::Bold, TITLE, title, q.x + u.s(MD), q.y + u.s(24.0), u.s(200.0), u.p.on_surface, 1.0);
        }
        let ink = u.p.on_surface_variant;
        let row = |u: &mut Ui, x: f32, n: usize, g: char, name: &str, value: &str| {
            let (x, cy) = (b.x + u.s(x), b.y + u.s(322.0 + 21.0 * n as f32));
            u.icon(g, MINI, x + u.s(MINI / 2.0), cy, ink, 1.0);
            let w = u.wide(Face::Regular, MINI, value);
            u.label(Face::Regular, MINI, name, x + u.s(MINI + XS), cy, u.s(half - 24.0 - MINI - XS) - w, ink, 1.0);
            u.label(Face::Regular, MINI, value, x + u.s(half - 24.0) - w, cy, w + 1.0, ink, 1.0);
        };
        let glyphs = [icons::CPU_USAGE, icons::VIDEO, icons::DEVICE_DESKTOP, icons::LAYERS_INTERSECT, icons::APP_WINDOW, icons::CLOCK];
        for (n, t) in i.what.iter().enumerate() {
            row(u, 12.0, n, glyphs[n], t, "");
        }
        for (n, (g, name, value)) in i.use_.iter().enumerate() {
            row(u, half + 24.0, n, *g, name, value);
        }
        self.programs(u, &b, wide, i);
        self.rolled(u);
    }

    /// The busiest programs. One click follows it on the bar, another stops.
    fn programs(&self, u: &mut Ui, b: &R, wide: f32, i: &Machine) {
        let top = 460.0;
        let q = at(u, b, 0.0, top, wide, 52.0 + 30.0 * ROWS as f32);
        u.card(q);
        u.label(Face::Bold, TITLE, "Processes", q.x + u.s(MD), q.y + u.s(24.0), u.s(200.0), u.p.on_surface, 1.0);
        let hint = if i.watched.is_empty() { "Click one to follow it on the bar" } else { "Followed on the bar" };
        u.label_end(Face::Regular, MINI, hint, q.right() - u.s(MD), q.y + u.s(24.0), u.p.on_surface_variant, 1.0);
        let plain = |n: &str| {
            let n = n.trim().to_lowercase();
            n.strip_suffix(".exe").map(String::from).unwrap_or(n)
        };
        let watched = plain(&i.watched);
        // The followed one stays in the list even when it is quiet.
        let mut list: Vec<&(String, f32, u64)> = i.procs.iter().take(ROWS).collect();
        if !watched.is_empty() && !list.iter().any(|p| plain(&p.0) == watched) && let Some(p) = i.procs.iter().find(|p| plain(&p.0) == watched) {
            list.truncate(ROWS - 1);
            list.push(p);
        }
        for (n, p) in list.into_iter().enumerate() {
            let row = at(u, b, 6.0, top + 44.0 + 30.0 * n as f32, wide - 12.0, 28.0);
            let id = Id(PROCESS, n as u32);
            let on = !watched.is_empty() && plain(&p.0) == watched;
            let s = u.skin(Look::Ghost, id, on, true);
            u.wear(row, u.rad(RADIUS_MD), &s, 1.0);
            u.icon(if on { icons::EYE } else { icons::APP_WINDOW }, BODY, row.x + u.s(MD + 4.0), row.cy(), s.ink, 1.0);
            let name = p.0.trim_end_matches(".exe");
            u.label(Face::Medium, CAPTION, name, row.x + u.s(MD + 18.0), row.cy(), u.s(wide - 190.0), s.ink, 1.0);
            u.label_end(Face::Regular, CAPTION, &crate::bar::short_bytes(p.2), row.right() - u.s(MD), row.cy(), s.ink, 1.0);
            u.label_end(Face::Regular, CAPTION, &format!("{:.0}%", p.1 * 100.0), row.right() - u.s(MD + 70.0), row.cy(), s.ink, 1.0);
            u.hit(row, id);
        }
    }

    pub(super) fn click_system(&mut self, id: Id) -> Go {
        let m = &self.info.machine;
        let plain = |n: &str| n.trim().to_lowercase().trim_end_matches(".exe").to_string();
        let mut list: Vec<&(String, f32, u64)> = m.procs.iter().take(ROWS).collect();
        let watched = plain(&m.watched);
        if !watched.is_empty() && !list.iter().any(|p| plain(&p.0) == watched) && let Some(p) = m.procs.iter().find(|p| plain(&p.0) == watched) {
            list.truncate(ROWS - 1);
            list.push(p);
        }
        let Some(p) = list.get(id.1 as usize) else { return Go::Stay };
        let name = p.0.trim_end_matches(".exe").to_string();
        let to = if plain(&name) == watched { String::new() } else { name };
        self.info.machine.watched = to.clone();
        Go::Act(Act::Watch(to))
    }
}
