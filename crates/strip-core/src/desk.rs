//! Where the monitors sit in Windows' desktop, and how to live with it.
//!
//! Windows cannot clip a window at a monitor's edge: whatever hangs over is drawn on the neighbour. If the monitors touch
//! only at their corners, nothing lies beside, above or below any of them, so Windows clips for free. `staircase` builds
//! that arrangement, `doors` lets the mouse cross as if the monitors were still side by side, and `park` finds a place for
//! hidden windows.

use crate::Rect;

pub const MAX: usize = 16;

/// True when a window can slide off any side of any monitor without showing up on another.
pub fn is_clear(mons: &[Rect]) -> bool {
    mons.iter()
        .enumerate()
        .all(|(i, a)| mons[i + 1..].iter().all(|b| a.overlap_x(b) == 0 && a.overlap_y(b) == 0))
}

/// Monitor indices from left to right, then top to bottom.
fn order(mons: &[Rect]) -> ([usize; MAX], usize) {
    let n = mons.len().min(MAX);
    let mut idx = [0; MAX];
    for (i, v) in idx.iter_mut().enumerate() {
        *v = i;
    }
    idx[..n].sort_unstable_by_key(|&i| (mons[i].l, mons[i].t));
    (idx, n)
}

/// Corner-to-corner arrangement, keeping the left-to-right order. The primary monitor stays at (0, 0), as Windows requires.
pub fn staircase(mons: &[Rect], primary: usize) -> [Rect; MAX] {
    let mut out = [Rect::default(); MAX];
    let (idx, n) = order(mons);
    let (mut x, mut y) = (0, 0);
    for &i in &idx[..n] {
        out[i] = Rect::at(x, y, mons[i].w(), mons[i].h());
        x += mons[i].w();
        y += mons[i].h();
    }
    let p = out[primary];
    for r in &mut out[..n] {
        *r = Rect::at(r.l - p.l, r.t - p.t, r.w(), r.h());
    }
    out
}

pub fn bounds(mons: &[Rect]) -> Rect {
    mons.iter().skip(1).fold(mons[0], |a, m| Rect::new(a.l.min(m.l), a.t.min(m.t), a.r.max(m.r), a.b.max(m.b)))
}

/// The monitor Windows would assign to this rectangle, and so the DPI it would use.
pub fn owner(mons: &[Rect], r: &Rect) -> usize {
    let area = |m: &Rect| m.overlap_x(r) as i64 * m.overlap_y(r) as i64;
    let mut best = 0;
    for i in 1..mons.len() {
        let (a, b) = (area(&mons[i]), area(&mons[best]));
        if a > b || (a == 0 && b == 0 && mons[i].dist2(r) < mons[best].dist2(r)) {
            best = i;
        }
    }
    best
}

/// Top-left corner for a hidden window of `own`.
///
/// It is outside the bounding box of all monitors, because Chromium and Firefox stop drawing there and keep drawing in the
/// empty space inside it. It is nearest to `own`, because Windows would otherwise rescale the window for another monitor.
/// With three or more monitors a middle one may have no such place; the closest candidate is returned.
pub fn park(mons: &[Rect], own: usize, w: i32, h: i32) -> (i32, i32) {
    let (m, bb) = (mons[own], bounds(mons));
    let spots = [(m.l, bb.b + 1), (m.l, bb.t - h - 1), (bb.r + 1, m.t), (bb.l - w - 1, m.t)];
    let cost = |&(x, y): &(i32, i32)| {
        let r = Rect::at(x, y, w, h);
        (owner(mons, &r) != own, m.dist2(&r))
    };
    spots.into_iter().min_by_key(cost).unwrap_or(spots[0])
}

/// Whether a window of `own` is to be shown there: `seen` is what one sees of it, `whole` counts its invisible borders.
///
/// Sliding out, a window as high as the usable area keeps a thin strip on its monitor while its invisible bottom border lies
/// along the whole top of the next one. That one then has more of it, and Windows gives the window that one's scale: it became
/// half as large again and spread over the neighbour. These last pixels are not worth it.
pub fn shows(mons: &[Rect], own: usize, seen: &Rect, whole: &Rect) -> bool {
    mons.get(own).is_some_and(|m| seen.hits(m)) && owner(mons, whole) == own
}

/// Where a window sent from monitor `a` to monitor `b` starts sliding to its new place: where it was, as seen from `b` on the
/// desk. So it comes in through the edge they share, as in Umbriel, which cuts it off at that edge. Each monitor is its place in
/// Windows' desktop, its place on the desk and its scale.
pub fn enter(a: (Rect, Rect, f64), b: (Rect, Rect, f64), x: f64, y: f64) -> (f64, f64) {
    let ((ra, da, sa), (rb, db, sb)) = (a, b);
    let (k, l, t) = (sb / sa, rb.l as f64, rb.t as f64);
    let (dx, dy) = ((x - ra.l as f64) * k, (y - ra.t as f64) * k);
    if db.l >= da.r {
        (l + (x - ra.r as f64) * k, t + dy)
    } else if db.r <= da.l {
        (rb.r as f64 + dx, t + dy)
    } else if db.t >= da.b {
        (l + dx, t + (y - ra.b as f64) * k)
    } else if db.b <= da.t {
        (l + dx, rb.b as f64 + dy)
    } else {
        (l + dx, t + dy)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    /// The way out through this side, one step on x and y.
    pub fn dir(self) -> (i32, i32) {
        match self {
            Side::Left => (-1, 0),
            Side::Right => (1, 0),
            Side::Top => (0, -1),
            Side::Bottom => (0, 1),
        }
    }
}

/// One edge of a monitor that leads to another monitor.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    pub on: usize,
    pub to: usize,
    pub side: Side,
}

impl Door {
    /// The one-pixel line the cursor stops at.
    pub fn line(&self, mons: &[Rect]) -> Rect {
        let m = mons[self.on];
        match self.side {
            Side::Left => Rect::new(m.l, m.t, m.l + 1, m.b),
            Side::Right => Rect::new(m.r - 1, m.t, m.r, m.b),
            Side::Top => Rect::new(m.l, m.t, m.r, m.t + 1),
            Side::Bottom => Rect::new(m.l, m.b - 1, m.r, m.b),
        }
    }
    /// True when a cursor heading for (x, y) has pushed through this door.
    pub fn passed(&self, mons: &[Rect], x: i32, y: i32) -> bool {
        let m = mons[self.on];
        match self.side {
            Side::Left => x < m.l,
            Side::Right => x >= m.r,
            Side::Top => y < m.t,
            Side::Bottom => y >= m.b,
        }
    }
    /// How far past the line this point is.
    pub fn beyond(&self, mons: &[Rect], x: i32, y: i32) -> i32 {
        let (line, (dx, dy)) = (self.line(mons), self.side.dir());
        (x - line.l) * dx + (y - line.t) * dy
    }

    /// How far past the line the cursor would be, had nothing stopped it there. `past`: where the mouse meant to go, the latest first.
    pub fn thrust(&self, mons: &[Rect], past: &[(i32, i32)]) -> i32 {
        past.iter().map(|p| self.beyond(mons, p.0, p.1)).take_while(|v| *v > 0).sum()
    }

    /// Where the cursor comes out: just inside the other monitor, or further by `more` pixels of the one it leaves, a quarter of
    /// the monitor at most. `real`: how long the edge of each is, in the same unit. Side by side, the monitors stand on the same
    /// table: what is level is counted from the bottom, and above the lower one it comes out at its top. Two equal lengths: at the
    /// same relative height.
    pub fn land(&self, mons: &[Rect], x: i32, y: i32, more: i32, real: (i32, i32)) -> (i32, i32) {
        const IN: i32 = 2;
        let (a, b) = (mons[self.on], mons[self.to]);
        let (ra, rb) = (real.0.max(1) as i64, real.1.max(1) as i64);
        // From pixels of one to pixels of the other, `al` and `bl` long.
        let scale = |v: i32, al: i32, bl: i32| {
            let (n, d) = (v as i64 * ra * bl as i64, al.max(1) as i64 * rb);
            ((n + d / 2) / d) as i32
        };
        let map = |v: i32, a0: i32, al: i32, b0: i32, bl: i32| b0 + bl - 1 - scale((a0 + al - 1 - v).clamp(0, al - 1), al, bl).min(bl - 1);
        let deep = |al: i32, bl: i32, room: i32| IN + scale(more.clamp(0, 1 << 16), al, bl).min(room / 4);
        match self.side {
            Side::Left => (b.r - 1 - deep(a.h(), b.h(), b.w()), map(y, a.t, a.h(), b.t, b.h())),
            Side::Right => (b.l + deep(a.h(), b.h(), b.w()), map(y, a.t, a.h(), b.t, b.h())),
            Side::Top => (map(x, a.l, a.w(), b.l, b.w()), b.b - 1 - deep(a.w(), b.w(), b.h())),
            Side::Bottom => (map(x, a.l, a.w(), b.l, b.w()), b.t + deep(a.w(), b.w(), b.h())),
        }
    }
}

/// Doors between neighbours, taken from how the monitors stood before `staircase`. Two per neighbouring pair.
pub fn doors(before: &[Rect]) -> ([Door; MAX * 2], usize) {
    let mut out = [Door { on: 0, to: 0, side: Side::Left }; MAX * 2];
    let (idx, n) = order(before);
    let mut k = 0;
    for p in idx[..n].windows(2) {
        let (a, b) = (p[0], p[1]);
        let stacked = before[a].overlap_x(&before[b]) > before[a].overlap_y(&before[b]);
        let (a, b) = if stacked && before[a].t > before[b].t { (b, a) } else { (a, b) };
        let (there, back) = if stacked { (Side::Bottom, Side::Top) } else { (Side::Right, Side::Left) };
        out[k] = Door { on: a, to: b, side: there };
        out[k + 1] = Door { on: b, to: a, side: back };
        k += 2;
    }
    (out, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DELL: Rect = Rect::at(-2560, 0, 2560, 1440);
    const MAIN: Rect = Rect::at(0, 0, 3840, 2160);

    fn mine() -> [Rect; 2] {
        let s = staircase(&[DELL, MAIN], 1);
        [s[0], s[1]]
    }

    #[test]
    fn side_by_side_spills_and_staircase_does_not() {
        assert!(!is_clear(&[DELL, MAIN]));
        let now = mine();
        assert_eq!(now, [Rect::at(-2560, -1440, 2560, 1440), MAIN]);
        assert!(is_clear(&now));
        // Slide a window off every side of both monitors: it must never touch the other one.
        for own in 0..2 {
            let m = now[own];
            for d in -5000..5000 {
                for r in [Rect::at(m.l + d, m.t + 10, 1900, m.h() - 20), Rect::at(m.l + 10, m.t + d, 1900, 1000)] {
                    let inside_lane = r.overlap_x(&m) == r.w().min(m.w()) || r.overlap_y(&m) == r.h().min(m.h());
                    assert!(inside_lane && !r.hits(&now[1 - own]), "own {own} d {d}");
                }
            }
        }
    }

    #[test]
    fn monitors_keep_touching_so_windows_accepts_it() {
        let now = mine();
        assert_eq!((now[0].r, now[0].b), (now[1].l, now[1].t));
        let three = [Rect::at(0, 0, 1920, 1080), Rect::at(1920, 0, 2560, 1440), Rect::at(4480, 200, 1080, 1920)];
        let s = staircase(&three, 1);
        assert!(is_clear(&s[..3]));
        assert_eq!((s[1].l, s[1].t), (0, 0));
        assert_eq!((s[0].r, s[0].b, s[1].r, s[1].b), (s[1].l, s[1].t, s[2].l, s[2].t));
    }

    #[test]
    fn parked_windows_are_outside_the_desktop_and_keep_their_monitor() {
        let now = mine();
        let bb = bounds(&now);
        for own in 0..2 {
            for (w, h) in [(300, 200), (1900, 2100), (3800, 2140), (5000, 3000)] {
                let (x, y) = park(&now, own, w, h);
                let r = Rect::at(x, y, w, h);
                assert!(!r.hits(&bb), "browsers would keep drawing");
                assert_eq!(owner(&now, &r), own, "Windows would rescale it");
            }
        }
    }

    #[test]
    fn sliding_columns_keep_their_monitor_while_any_part_shows() {
        let now = mine();
        for x in -1899..3840 {
            assert_eq!(owner(&now, &Rect::at(x, 8, 1900, 2100)), 1);
        }
    }

    #[test]
    fn a_window_to_the_edges_never_takes_the_scale_of_the_other_monitor() {
        let now = mine();
        let whole = |r: &Rect| Rect::new(r.l - 7, r.t, r.r + 7, r.b + 7);
        // Measured: Windows changes the scale with 12 pixels left, not with 13. Seven of them are the invisible border.
        for x in -2560..=0 {
            let seen = Rect::at(x, -1406, 2560, 1406);
            assert_eq!(shows(&now, 0, &seen, &whole(&seen)), x <= -6, "{x}");
        }
        // The other ways out are seen to the end.
        for d in 0..3840 {
            for (own, r) in [
                (0, Rect::at(-2560, -1406 - d, 2560, 1406)),
                (0, Rect::at(-2560 - d, -1406, 2560, 1406)),
                (1, Rect::at(d, 51, 3840, 2109)),
                (1, Rect::at(-d, 51, 3840, 2109)),
            ] {
                assert_eq!(shows(&now, own, &r, &whole(&r)), r.hits(&now[own]), "own {own} d {d}");
            }
        }
    }

    #[test]
    fn a_window_sent_over_comes_in_through_the_shared_edge() {
        let now = mine();
        let (left, main) = ((now[0], DELL, 1.0), (now[1], MAIN, 1.5));
        // The right half of the left one, and of the main one: both start just out of sight, on the side they come from.
        let (x, y) = enter(left, main, -1274.0, -1396.0);
        assert_eq!((x, y), (-1911.0, 66.0));
        assert!(x + 1896.0 <= 0.0);
        let (x, y) = enter(main, left, 1929.0, 66.0);
        assert_eq!((x, y), (1286.0, -1396.0));
        // To the edges: a whole screen away.
        assert_eq!(enter(left, main, -2560.0, -1406.0), (-3840.0, 51.0));
        assert_eq!(enter(main, left, 0.0, 51.0), (0.0, -1406.0));
        // One above the other.
        let (up, down) = ((Rect::at(0, -1080, 1920, 1080), Rect::at(0, -1080, 1920, 1080), 1.0), (Rect::at(0, 0, 1920, 1080), Rect::at(0, 0, 1920, 1080), 1.0));
        assert_eq!(enter(up, down, 10.0, -1070.0), (10.0, -1070.0));
        assert_eq!(enter(down, up, 10.0, 10.0), (10.0, 10.0));
    }

    #[test]
    fn mouse_crosses_everywhere_and_does_not_bounce() {
        let now = mine();
        let (d, n) = doors(&[DELL, MAIN]);
        assert_eq!(n, 2);
        for door in &d[..n] {
            let (m, line) = (now[door.on], door.line(&now));
            let (dx, dy) = door.side.dir();
            assert!(door.passed(&now, line.l + dx, line.t + dy) && !door.passed(&now, line.l, line.t));
            for y in m.t..m.b {
                let (x2, y2) = door.land(&now, line.l, y, 0, (1, 1));
                assert!(now[door.to].has(x2, y2));
                assert!(d[..n].iter().all(|o| !o.line(&now).has(x2, y2)), "landed on a door");
            }
        }
        // From the middle of one monitor to the middle of the other.
        let (_, y) = d[0].land(&now, -1, -720, 0, (1, 1));
        assert!((y - 1080).abs() <= 1);
        assert!(d[0].passed(&now, 0, -700) && !d[0].passed(&now, -1, -700));
    }

    #[test]
    fn mouse_goes_on_past_a_door() {
        let now = mine();
        let (d, _) = doors(&[DELL, MAIN]);
        // As Windows told it: 17 pixels too far.
        assert_eq!(d[1].thrust(&now, &[(-17, 1212), (10, 1213), (32, 1215)]), 17);
        assert_eq!(d[1].thrust(&now, &[(-8, 500), (-9, 500), (4, 500)]), 17);
        assert_eq!(d[0].thrust(&now, &[(29, -700), (-6, -700)]), 30);
        assert_eq!(d[0].thrust(&now, &[(-1, -700), (-1, -720)]), 0);
        assert_eq!(d[0].thrust(&now, &[]), 0);
        // The left one is 1440 high where the right one is 2160: two thirds as far.
        assert_eq!(d[1].land(&now, 0, 1080, 26, (1, 1)).0, -1 - 2 - 17);
        assert_eq!(d[1].land(&now, 0, 1080, 1_000_000, (1, 1)).0, -1 - 2 - 640);
        assert_eq!(d[0].land(&now, -1, -700, 30, (1, 1)).0, 2 + 45);
    }

    #[test]
    fn mouse_stays_level_between_monitors_of_different_heights() {
        let now = mine();
        let (d, _) = doors(&[DELL, MAIN]);
        // 336 mm on the left, 399 on the right, on the same table.
        let to_left = |y: i32| d[1].land(&now, 0, y, 0, (399, 336)).1;
        let to_right = |y: i32| d[0].land(&now, -1, y, 0, (336, 399)).1;
        assert_eq!((to_left(2159), to_right(-1)), (-1, 2159));
        // As high above the table on both, to half a millimetre.
        for y in (0..2160).step_by(7) {
            let (mm, left) = ((2159 - y) as f64 * 399.0 / 2160.0, (-1 - to_left(y)) as f64 * 336.0 / 1440.0);
            assert!((mm.min(1439.0 * 336.0 / 1440.0) - left).abs() < 0.5, "{y}: {mm} {left}");
            // Back where it came from, but from above the lower one.
            assert!(mm > 335.0 || (to_right(to_left(y)) - y).abs() <= 1, "{y}");
        }
        // The top of the lower one is 63 mm below the top of the other.
        assert!((to_right(-1440) - 341).abs() <= 2, "{}", to_right(-1440));
        assert_eq!(to_left(0), -1440);
    }

    #[test]
    fn stacked_monitors_get_top_and_bottom_doors() {
        let (d, n) = doors(&[Rect::at(0, 0, 1920, 1080), Rect::at(0, -1080, 1920, 1080)]);
        assert_eq!(n, 2);
        assert_eq!((d[0].on, d[0].to, d[0].side), (1, 0, Side::Bottom));
        assert_eq!((d[1].on, d[1].to, d[1].side), (0, 1, Side::Top));
    }
}
