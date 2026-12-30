//! Draws the clipboard panel for tools/compare.py: `cargo run --example clip -- FOLDER [scale]`. FOLDER holds row.raw and
//! page.raw, the copied picture at the two sizes shown.
use umbreon_ui::{canvas::*, clip::*, edit::*, font::*, style::*, ui::*};

struct Files(String, Option<Picture>);
impl Pictures for Files {
    fn get(&mut self, p: Pic, size: i32) -> Option<&Picture> {
        let name = match p {
            Pic::Clip(_) => "row",
            Pic::Clipped(_) => "page",
            _ => return None,
        };
        let b = std::fs::read(format!("{}/{name}.raw", self.0)).ok()?;
        let px: Vec<u32> = b.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        self.1 = Some(Picture { w: size, h: px.len() as i32 / size, px });
        self.1.as_ref()
    }
}

struct Stage {
    folder: String,
    k: f32,
    fonts: Fonts,
    files: Files,
}

impl Stage {
    fn save(&mut self, name: &str, c: &mut Clip, hot: Option<Id>) -> Vec<(R, Id)> {
        let (k, m) = (self.k, 20.0 * self.k);
        let (w, h) = (c.size().0 * k, c.size().1 * k);
        let (pw, ph) = ((w + 2.0 * m).round() as i32, (h + 2.0 * m).round() as i32);
        let mut px = vec![0u32; (pw * ph) as usize];
        let (mut hits, look) = (Vec::new(), TOKYO_NIGHT_MOON.derive());
        let mut ms = Vec::new();
        for n in 0..4 {
            px.fill(0);
            hits.clear();
            let t = std::time::Instant::now();
            let mut u = Ui { c: Canvas::new(&mut px, pw, ph), f: &mut self.fonts, p: &look, k, hot, was: None, turn: 1.0, held: None, hits: &mut hits, now: 600.0 + 1060.0 * n as f32, busy: false, inside: 1.0 };
            c.draw(&mut u, r(m, m, w.round(), h.round()), &mut self.files);
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let mut o = format!("P7\nWIDTH {pw}\nHEIGHT {ph}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
        px.iter().for_each(|p| o.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]));
        std::fs::write(format!("{}/{name}.pam", self.folder), o).unwrap();
        println!("{name}: first {:.2} ms, then {:.2} ms, {} places to click", ms[0], ms[3], hits.len());
        hits
    }

    fn click(&mut self, c: &mut Clip, kind: u16) {
        let mut hits = self.save("tmp", c, None);
        hits.retain(|h| h.1.0 == kind);
        let (at, id) = hits[0];
        let mut a = At { f: &self.fonts, now: 0.0, x: at.cx(), y: at.cy(), id: Some(id), held: Some(id) };
        c.press(&a);
        a.held = None;
        c.click(&a, false);
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let k = a.get(2).map_or(1.0, |s| s.parse().unwrap());
    let mut s = Stage { folder: a[1].clone(), k, fonts: Fonts::new(), files: Files(a[1].clone(), None) };
    let code = "fn main() {\n\tlet x = 3;\n\tprintln!(\"{x}\");\n}\n\n// Une longue ligne de commentaire qui doit passer à la ligne toute seule dans l aperçu du presse-papiers.\n";
    let long = "Une ligne de texte assez longue pour dépasser la largeur de la liste et finir par des points";
    let mut c = Clip::default();
    c.time = 1000;
    c.open("", 0.0);
    s.save("none", &mut c, None);
    for (n, t) in [long, code, "#d7729f", "", "https://example.org/un/lien", "Bonjour"].iter().enumerate() {
        let image = t.is_empty();
        c.add(Entry {
            kind: if image { Kind::Image } else { Kind::Text },
            title: if image { "Image".into() } else { title(t) },
            size: if image { 249_242 } else { t.len() as u64 },
            hash: n as u64,
            shape: (2560, 1440),
            when: 1000,
            ..Entry::default()
        });
    }
    c.open("", 0.0);
    let mut show = |c: &mut Clip, name: &str, hot: Option<Id>| {
        if let Some(id) = c.missing() {
            let t = [long, code, "#d7729f", "", "https://example.org/un/lien", "Bonjour"][id as usize - 1];
            let (t, cut) = body(t);
            c.body = Some((id, t, cut));
        }
        s.save(name, c, hot);
    };
    let down = |c: &mut Clip, n: u32| (0..n).for_each(|_| drop(c.key(Key::Down, Mods::default(), 0.0)));
    show(&mut c, "k0", None);
    down(&mut c, 2);
    show(&mut c, "k1", None);
    down(&mut c, 1);
    show(&mut c, "k2", None);
    down(&mut c, 1);
    show(&mut c, "k3", None);
    down(&mut c, 1);
    s.click(&mut c, 8);
    let (t, cut) = body(long);
    c.body = Some((1, t, cut));
    s.save("k5", &mut c, None);
    s.click(&mut c, 9);
    s.save("k6", &mut c, None);
    s.save("k8", &mut c, Some(Id(1, 1)));
    s.click(&mut c, 6);
    s.save("k7", &mut c, None);
    c.open("", 0.0);
    "zzzz".chars().for_each(|l| drop(c.key(Key::Char(l), Mods::default(), 0.0)));
    s.save("k9", &mut c, None);
}
