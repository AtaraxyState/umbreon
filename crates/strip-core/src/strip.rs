//! Column positions and scrolling, following Umbriel's `src/layout/scrolling.cpp` (MIT).

fn round(v: f64) -> i32 {
    if v < 0.0 { -((-v + 0.5) as i64 as i32) } else { (v + 0.5) as i64 as i32 }
}

/// Position and width of column `i`, measured from the start of the strip. `view` is the usable width without outer gaps.
pub fn column(extents: &[f64], i: usize, view: i32, gap: i32) -> (i32, i32) {
    let slot = (view + gap) as f64;
    let start = extents[..i].iter().sum::<f64>() * slot;
    let (a, b) = (round(start), round(start + extents[i] * slot));
    (a, (b - a - gap).max(1))
}

pub fn total(extents: &[f64], view: i32, gap: i32) -> i32 {
    match extents.len() {
        0 => 0,
        n => {
            let (x, w) = column(extents, n - 1, view, gap);
            x + w
        }
    }
}

/// Extra offset that centres a strip narrower than the screen.
pub fn centre(extents: &[f64], view: i32, gap: i32) -> i32 {
    ((view - total(extents, view, gap)) / 2).max(0)
}

/// The scroll position that shows column `i` whole, moving as little as possible.
pub fn reveal(extents: &[f64], i: usize, scroll: i32, view: i32, gap: i32) -> i32 {
    let (x, w) = column(extents, i, view, gap);
    let max = (total(extents, view, gap) - view).max(0);
    let s = if x < scroll { x } else { scroll.max(x + w - view) };
    s.clamp(0, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    const V: i32 = 3816;
    const G: i32 = 12;

    #[test]
    fn halves_and_thirds_fill_the_view() {
        assert!((total(&[0.5, 0.5], V, G) - V).abs() <= 1);
        assert!((total(&[1.0 / 3.0; 3], V, G) - V).abs() <= 1);
        assert_eq!(column(&[1.0], 0, V, G), (0, V));
    }

    #[test]
    fn narrow_strip_is_centred() {
        let e = [0.5];
        assert_eq!(centre(&e, V, G), (V - column(&e, 0, V, G).1) / 2);
        assert_eq!(centre(&[0.5, 0.667], V, G), 0);
    }

    #[test]
    fn reveal_is_minimal_and_always_whole() {
        let e = [0.5, 0.667, 0.5, 1.0 / 3.0, 0.5];
        let mut s = 0;
        for step in 0..500 {
            let i = (step * 7 + step / 3) % e.len();
            let (x, w) = column(&e, i, V, G);
            let before = s;
            s = reveal(&e, i, s, V, G);
            assert!(x >= s && x + w <= s + V, "column {i} cut");
            if x >= before && x + w <= before + V {
                assert_eq!(s, before, "moved for nothing");
            } else {
                assert!(x == s || x + w == s + V, "not flush");
            }
        }
    }
}
