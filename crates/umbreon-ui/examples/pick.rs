//! Does with the loupe what was done in the photographs of Noctalia's, for tools/compare.py:
//! `cargo run --release --example pick -- SCREEN.raw FOLDER`. The screen is 2560 × 1440.
use umbreon_ui::{canvas::*, font::*, pick::*, style::*};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut px: Vec<u32> = std::fs::read(&a[0]).unwrap().chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let (mut f, look) = (Fonts::new(), TOKYO_NIGHT_MOON.derive());
    let mut l = Loupe::new(2560, 1440, 1.0, &f);
    for (n, at, level, part) in [
        (0, (900, 700), 2, r(813.0, 621.0, 176.0, 195.0)),
        (1, (905, 1380), 2, r(813.0, 1262.0, 176.0, 178.0)),
        (2, (3, 3), 2, r(0.0, 0.0, 180.0, 130.0)),
        (3, (1100, 720), 3, r(1013.0, 640.0, 180.0, 200.0)),
        (4, (1100, 720), 0, r(1013.0, 635.0, 180.0, 205.0)),
        (7, (900, 700), 2, r(940.0, 1375.0, 680.0, 65.0)),
    ] {
        if n == 7 {
            l.show(&mut px, None, level, &mut f, &look);
            l = Loupe::new(2560, 1440, 1.0, &f);
            px = std::fs::read(&a[0]).unwrap().chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        }
        let t = std::time::Instant::now();
        let (_, rgb) = l.show(&mut px, Some(at), level, &mut f, &look);
        println!("{n}: {} in {:.2} ms", name(rgb), t.elapsed().as_secs_f64() * 1000.0);
        let mut o = format!("P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n", part.w + 40.0, part.h + 40.0).into_bytes();
        for y in part.y as i32 - 20..part.bottom() as i32 + 20 {
            for x in part.x as i32 - 20..part.right() as i32 + 20 {
                let p = if x < 0 || y < 0 || x >= 2560 || y >= 1440 { 0 } else { px[(y * 2560 + x) as usize] };
                o.extend([(p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8]);
            }
        }
        std::fs::write(format!("{}/cp{n}.pam", a[1]), o).unwrap();
    }
}
