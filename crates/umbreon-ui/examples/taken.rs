//! The colours taken from a picture, for `tools/taken.py` to set against those of the real Noctalia.
//! `taken PICTURE.ppm…`: a line for each picture, scheme and mode.
use umbreon_ui::theme::{SCHEMES, taken};

fn main() {
    for name in std::env::args().skip(1) {
        let b = std::fs::read(&name).unwrap();
        let mut at = 0;
        let mut word = || {
            let from = at + b[at..].iter().position(|c| !c.is_ascii_whitespace()).unwrap();
            let to = from + b[from..].iter().position(|c| c.is_ascii_whitespace()).unwrap();
            at = to;
            std::str::from_utf8(&b[from..to]).unwrap().to_string()
        };
        assert_eq!(word(), "P6");
        let (w, h): (usize, usize) = (word().parse().unwrap(), word().parse().unwrap());
        word();
        let px: Vec<u32> = b[at + 1..].chunks_exact(3).map(|c| 0xFF00_0000 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32).collect();
        for (scheme, _) in SCHEMES {
            let t = std::time::Instant::now();
            let mut s = taken::Shrink::new(w, h, scheme);
            px.chunks_exact(w).for_each(|r| s.row(r));
            let small = s.done();
            // For the generator alone: the picture as small as it is looked at.
            if let Ok(dir) = std::env::var("SMALL") {
                let raw: Vec<u8> = small.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]).collect();
                std::fs::write(format!("{dir}/{}-{scheme}.raw", name.rsplit('/').next().unwrap()), raw).unwrap();
            }
            let (t, u) = (t.elapsed(), std::time::Instant::now());
            for light in [false, true] {
                let p = taken::palette(&small, scheme, light);
                let c: Vec<String> = p.all().iter().map(|c| format!("{c:06x}")).collect();
                println!("{name} {scheme} {} {}", if light { "light" } else { "dark" }, c.join(" "));
            }
            eprintln!("{name} {scheme} {:.1} ms + {:.1} ms", t.as_secs_f32() * 1e3, u.elapsed().as_secs_f32() * 5e2);
        }
    }
}
