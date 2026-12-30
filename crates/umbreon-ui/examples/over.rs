//! Puts the overview's layers together as Windows does, for tools/compare.py: `cargo run --release --example over -- OUT.pam WALL.raw`
//! The windows are plain colours, those of the photograph.
use umbreon_ui::{canvas::Picture, font::Fonts, over::*};
use strip_core::Rect;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[2]).unwrap();
    let v: Vec<u32> = b.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let desk = Picture { w: v[0] as i32, h: v[1] as i32, px: v[2..].to_vec() };
    let card = |id: isize, l: i32| Card { id, r: Rect::at(l, 44, 1264, 1386), hidden: false };
    let rows = vec![
        Row { key: 1, focus: 3, cards: vec![card(1, -1266), card(2, 10), card(3, 1286)] },
        Row { key: 2, focus: 4, cards: vec![card(4, 648)] },
        Row { key: 3, focus: 6, cards: vec![card(5, 10), card(6, 1286)] },
        Row { key: 4, focus: 0, cards: vec![] },
    ];
    let names = ["", "Rouge", "Vert", "Bleu", "Jaune", "Violet", "Cyan"];
    let colours = [0, 0xCC0403, 0x19CB00, 0x0D73CC, 0xCECB00, 0xCB1ED1, 0x0DCDCD];
    let mut o = Over::new(Scene { screens: vec![Screen { at: Rect::at(0, 0, desk.w, desk.h), k: 1.0, top: 34, active: 1, rows }], focused: 0, air: None });
    match a.get(3) {
        Some(t) => _ = (0..t.parse::<u32>().unwrap()).fold((), |_, _| _ = o.step(0.001)),
        None => o.settle(),
    }
    let small = shrink(&desk);
    let t = std::time::Instant::now();
    let back = backdrop(&small, 1.0);
    let blur = t.elapsed();
    let (mut s, mut f) = (Sheet::new(Some((back.w, back.h)), 640), Fonts::new());
    let t = std::time::Instant::now();
    o.furnish(0, &mut s, &f, &mut |id| names[id as usize].into());
    let mut px = vec![0u32; (s.w * s.h) as usize];
    s.lay(&back, &mut px);
    o.draw(0, &mut s, &mut f, &mut px);
    let layers = o.layers(0, &s);
    println!("blur {blur:.1?}, sheet {}x{} in {:.1?}, {} layers", s.w, s.h, t.elapsed(), layers.len());
    let sheet = Picture { w: s.w, h: s.h, px };
    let mut out = vec![[0f32; 3]; (desk.w * desk.h) as usize];
    for l in layers {
        let plain;
        let (p, from) = match l.src {
            Src::Desk => (&desk, l.from),
            Src::Sheet => (&sheet, l.from),
            Src::Win(id) => {
                plain = Picture { w: 1, h: 1, px: vec![0xFF00_0000 | colours[id as usize]] };
                (&plain, Rect::at(0, 0, 1, 1))
            }
        };
        let (kx, ky) = (from.w() as f32 / l.to.w() as f32, from.h() as f32 / l.to.h() as f32);
        for y in l.to.t.max(0)..l.to.b.min(desk.h) {
            for x in l.to.l.max(0)..l.to.r.min(desk.w) {
                let (fx, fy) = (from.l as f32 + (x - l.to.l) as f32 * kx + kx / 2.0, from.t as f32 + (y - l.to.t) as f32 * ky + ky / 2.0);
                let c = sample(p, fx, fy, kx);
                let a = l.alpha as f32 / 255.0;
                let d = &mut out[(y * desk.w + x) as usize];
                (0..3).for_each(|i| d[i] = c[i] * a + d[i] * (1.0 - c[3] * a));
            }
        }
    }
    let mut o = format!("P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n", desk.w, desk.h).into_bytes();
    out.iter().for_each(|p| o.extend([(p[0] * 255.0 + 0.5) as u8, (p[1] * 255.0 + 0.5) as u8, (p[2] * 255.0 + 0.5) as u8, 255]));
    std::fs::write(&a[1], o).unwrap();
}

/// The nearest pixel when it grows, as Windows does; bilinear else; the mean of four points when the picture shrinks to half.
fn sample(p: &Picture, x: f32, y: f32, k: f32) -> [f32; 4] {
    if k > 1.5 {
        let q = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(|d| sample(p, x + d.0, y + d.1, 1.0));
        return core::array::from_fn(|i| q.iter().map(|v| v[i]).sum::<f32>() / 4.0);
    }
    let (x, y) = if k < 1.0 { (x.floor(), y.floor()) } else { (x - 0.5, y - 0.5) };
    let (x0, y0) = (x.floor(), y.floor());
    let get = |x: f32, y: f32| {
        let c = p.px[((y as i32).clamp(0, p.h - 1) * p.w + (x as i32).clamp(0, p.w - 1)) as usize];
        [16, 8, 0, 24].map(|s| (c >> s & 255) as f32 / 255.0)
    };
    let (a, b, c, d) = (get(x0, y0), get(x0 + 1.0, y0), get(x0, y0 + 1.0), get(x0 + 1.0, y0 + 1.0));
    let (u, v) = (x - x0, y - y0);
    core::array::from_fn(|i| (a[i] * (1.0 - u) + b[i] * u) * (1.0 - v) + (c[i] * (1.0 - u) + d[i] * u) * v)
}

fn shrink(p: &Picture) -> Picture {
    let n = SMALLER;
    let (w, h) = (p.w / n, p.h / n);
    let px = (0..w * h).map(|i| {
        let (x, y) = (i % w * n, i / w * n);
        [16, 8, 0].iter().fold(0xFF00_0000, |o, s| {
            let sum: u32 = (0..n * n).map(|j| p.px[((y + j / n) * p.w + x + j % n) as usize] >> s & 255).sum();
            o | (sum + 8) / 16 << s
        })
    });
    Picture { w, h, px: px.collect() }
}
