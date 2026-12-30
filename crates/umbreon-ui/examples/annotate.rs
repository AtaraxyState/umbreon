//! Does in the annotation editor what was done in the photographs of Noctalia's, for tools/compare.py:
//! `cargo run --release --example annotate -- PICTURE.raw W H FOLDER`. The screen is 2560 × 1440.
use umbreon_ui::{annotate::*, canvas::*, edit::*, font::*, style::*};

struct Desk {
    e: Editor,
    px: Vec<u32>,
    f: Fonts,
    now: f32,
    worst: f64,
}

const NO: Mods = Mods { shift: false, ctrl: false, alt: false };

impl Desk {
    fn frame(&mut self) {
        self.now += 200.0;
        let t = std::time::Instant::now();
        while self.e.moves() {
            self.e.frame(&mut self.px, &mut self.f, self.now);
        }
        self.worst = self.worst.max(t.elapsed().as_secs_f64() * 1000.0);
    }
    fn keys(&mut self, s: &str) {
        s.chars().for_each(|c| _ = self.e.key(Key::Char(c), NO, &mut self.f));
        self.frame();
    }
    fn drag(&mut self, v: &[(f32, f32)]) {
        self.e.moved(v[0].0, v[0].1, NO, &mut self.f, self.now);
        self.e.press(v[0].0, v[0].1, NO, &mut self.f);
        for p in &v[1..] {
            self.e.moved(p.0, p.1, NO, &mut self.f, self.now);
            self.frame();
        }
        let l = v[v.len() - 1];
        self.e.release(l.0, l.1, &mut self.f);
        self.frame();
    }
    fn click(&mut self, x: f32, y: f32) {
        self.drag(&[(x, y)]);
    }
    /// This part of the screen, and 20 pixels around it.
    fn part(&mut self, folder: &str, name: &str, x: i32, y: i32, w: i32, h: i32) {
        let mut o = format!("P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n", w + 40, h + 40).into_bytes();
        for j in y - 20..y + h + 20 {
            for i in x - 20..x + w + 20 {
                let p = if i < 0 || j < 0 || i >= 2560 || j >= 1440 { 0 } else { self.px[(j * 2560 + i) as usize] };
                o.extend([(p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8]);
            }
        }
        std::fs::write(format!("{folder}/{name}.pam"), o).unwrap();
        println!("{name}: slowest redraw {:.2} ms", std::mem::take(&mut self.worst));
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (w, h, to) = (a[1].parse().unwrap(), a[2].parse().unwrap(), a[3].as_str());
    let b = std::fs::read(&a[0]).unwrap();
    let base = Picture { w, h, px: b.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() };
    let new = |t| Desk { e: Editor::new(base.clone(), (2560, 1440, 1.0), "one", t, &TOKYO_NIGHT_MOON.derive()), px: vec![0; 2560 * 1440], f: Fonts::new(), now: 0.0, worst: 0.0 };
    let mut d = new(Tools::default());
    d.frame();
    d.part(to, "e0", 774, 12, 1012, 48);
    d.keys("l");
    d.drag(&[(850.0, 470.0), (1000.0, 520.0)]);
    d.keys("a");
    d.drag(&[(1050.0, 480.0), (1200.0, 540.0)]);
    d.keys("s");
    d.drag(&[(1250.0, 470.0), (1380.0, 560.0)]);
    d.keys("f");
    d.drag(&[(1420.0, 470.0), (1500.0, 560.0)]);
    d.keys("f");
    d.drag(&[(1520.0, 470.0), (1600.0, 560.0)]);
    d.keys("o");
    d.drag(&[(1620.0, 470.0), (1710.0, 560.0)]);
    d.keys("f");
    d.drag(&[(1250.0, 580.0), (1380.0, 640.0)]);
    d.keys("b");
    d.drag(&[(850.0, 600.0), (900.0, 560.0), (950.0, 640.0), (1040.0, 600.0)]);
    d.click(1080.0, 600.0);
    d.keys("h");
    d.drag(&[(850.0, 680.0), (1100.0, 700.0)]);
    d.click(1140.0, 700.0);
    d.keys("n");
    d.click(880.0, 780.0);
    d.click(940.0, 780.0);
    d.click(1000.0, 790.0);
    d.keys("u");
    d.drag(&[(1200.0, 740.0), (1450.0, 880.0)]);
    d.part(to, "e1", 830, 450, 900, 600);
    d.part(to, "e1b", 774, 12, 1012, 48);
    d.keys("t");
    d.click(1100.0, 980.0);
    d.keys("Bonjour, AVATAR 12");
    d.part(to, "e2", 830, 450, 900, 600);
    d.part(to, "e2b", 774, 12, 1012, 48);
    d.e.key(Key::Enter, NO, &mut d.f);
    d.keys("e");
    d.click(1464.0, 36.0);
    d.part(to, "e3", 774, 12, 1012, 130);
    d.click(1464.0, 36.0);
    d.keys("s");
    d.click(1444.0, 36.0);
    d.part(to, "e4", 754, 12, 1052, 150);
    d.click(1444.0, 36.0);
    d.keys("b");
    d.click(1510.0, 36.0);
    d.part(to, "e5", 774, 12, 1012, 110);
    d.click(1590.0, 36.0);
    d.part(to, "e6", 774, 12, 1012, 110);
    d.click(1638.0, 36.0);
    d.part(to, "e8", 774, 12, 1012, 110);
    d.click(1760.0, 90.0);
    d.part(to, "e9", 1462, 68, 324, 471);
    d.part(to, "e9b", 740, 350, 1080, 800);
    let ctrl = Mods { ctrl: true, ..NO };
    d.e.wheel(1280.0, 750.0, 1.0, ctrl);
    d.frame();
    d.part(to, "e10", 400, 200, 1700, 1100);
    d.e.key(Key::Char('0'), ctrl, &mut d.f);
    d.keys("c");
    d.drag(&[(900.0, 500.0), (1100.0, 600.0), (1300.0, 800.0)]);
    d.part(to, "e11", 740, 350, 1080, 800);
    let mut f = Fonts::new();
    let r = d.e.result(&mut f);
    println!("result: {} x {}", r.w, r.h);
}
