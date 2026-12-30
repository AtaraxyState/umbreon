//! How long a 4K picture takes to be drawn at several sizes: `cargo run --release --example stretch`.
use umbreon_ui::canvas::*;

fn main() {
    let (w, h) = (3840, 2160);
    let p = Picture { w, h, px: (0..w * h).map(|n| 0xFF00_0000 | (n as u32).wrapping_mul(2_654_435_761) >> 8).collect() };
    let mut out = vec![0u32; (w * h) as usize];
    for (name, b, rad) in [("as it is", r(0.0, 0.0, 3840.0, 2160.0), 0.0), ("a little smaller", r(24.0, 90.0, 3595.0, 2022.0), 0.0), ("twice as large", r(-900.0, -500.0, 7680.0, 4320.0), 0.0), ("half", r(900.0, 500.0, 1920.0, 1080.0), 12.0)] {
        let mut best = f64::MAX;
        for _ in 0..15 {
            let t = std::time::Instant::now();
            Canvas::new(&mut out, w, h).stretched(&p, b, rad);
            best = best.min(t.elapsed().as_secs_f64() * 1000.0);
        }
        println!("{name}: {best:.1} ms, sum {:x}", out.iter().fold(0u32, |a, b| a.rotate_left(1) ^ b));
    }
}
