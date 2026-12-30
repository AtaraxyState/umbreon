//! Draws the choice of a part of the screen for tools/compare.py: `cargo run --example shot -- FOLDER`. FOLDER holds screen.raw,
//! a screen of 2560 × 1440 without anything on it.
use umbreon_ui::{font::*, shot::*, style::*};
use strip_core::Rect;

fn main() {
    let folder = std::env::args().nth(1).unwrap();
    let b = std::fs::read(format!("{folder}/screen.raw")).unwrap();
    let clear: Vec<u32> = b.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let (w, h) = (2560, 1440);
    let (mut out, mut fonts, look) = (vec![0; clear.len()], Fonts::new(), TOKYO_NIGHT_MOON.derive());
    let t = std::time::Instant::now();
    let mut s = Shade::new(w, h, 1.0, &clear, &mut out);
    println!("dark: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0);
    for (name, r) in [("s1", Rect::new(900, 400, 1500, 800)), ("s2", Rect::new(700, 20, 900, 400))] {
        let t = std::time::Instant::now();
        let parts = s.choose(Some(r), Some((r.w(), r.h())), &clear, &mut out, &mut fonts, &look);
        println!("{name}: {:.2} ms, {} parts", t.elapsed().as_secs_f64() * 1000.0, parts.len());
        let mut o = format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
        out.iter().for_each(|p| o.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]));
        std::fs::write(format!("{folder}/{name}.pam"), o).unwrap();
    }
}
