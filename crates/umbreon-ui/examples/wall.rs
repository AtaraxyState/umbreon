//! Draws the wallpaper panel for tools/compare.py: `cargo run --example wall -- FOLDER [scale]`. FOLDER holds list.txt
//! (name, whether it is a folder, when it was written) and NAME.raw, pictures already as large as shown.
use umbreon_ui::{canvas::*, edit::*, font::*, search::hash, style::*, theme, ui::*, wall::{Entry, Star, Wall, shape}};
use std::collections::HashMap;

struct Files(String, HashMap<u32, String>, Option<Picture>);
impl Pictures for Files {
    fn get(&mut self, p: Pic, size: i32) -> Option<&Picture> {
        let Pic::Tile(n) = p else { return None };
        let b = std::fs::read(format!("{}/{}.raw", self.0, self.1.get(&n)?)).ok()?;
        let (w, h) = shape(size);
        if b.len() != (w * h * 4) as usize {
            return None;
        }
        self.2 = Some(Picture { w, h, px: b.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() });
        self.2.as_ref()
    }
}

struct Stage {
    folder: String,
    k: f32,
    fonts: Fonts,
    files: Files,
    look: Palette,
}

impl Stage {
    fn save(&mut self, name: &str, w: &mut Wall, hot: Option<Id>) -> Vec<(R, Id)> {
        let (k, m) = (self.k, 20.0 * self.k);
        let (pw, ph) = ((w.size().0 * k + 2.0 * m).round() as i32, (w.size().1 * k + 2.0 * m).round() as i32);
        let mut px = vec![0u32; (pw * ph) as usize];
        let mut hits = Vec::new();
        let mut ms = Vec::new();
        for n in 0..4 {
            px.fill(0);
            hits.clear();
            let t = std::time::Instant::now();
            let now = 1e4 + 1000.0 * n as f32;
            let mut u = Ui { c: Canvas::new(&mut px, pw, ph), f: &mut self.fonts, p: &self.look, k, hot, was: None, turn: 1.0, held: None, hits: &mut hits, now, busy: false, inside: 1.0 };
            w.draw(&mut u, r(m, m, (w.size().0 * k).round(), (w.size().1 * k).round()), &mut self.files);
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let mut o = format!("P7\nWIDTH {pw}\nHEIGHT {ph}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
        px.iter().for_each(|p| o.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]));
        std::fs::write(format!("{}/{name}.pam", self.folder), o).unwrap();
        println!("{name}: first {:.2} ms, then {:.2} ms, {} places to click", ms[0], ms[3], hits.len());
        hits
    }

    fn click(&mut self, w: &mut Wall, hits: &[(R, Id)], kind: u16, n: u32) {
        let at = hits.iter().rev().find(|h| h.1 == Id(kind, n)).unwrap().0;
        let mut a = At { f: &self.fonts, now: 1e4, x: at.cx(), y: at.cy(), id: Some(Id(kind, n)), held: Some(Id(kind, n)) };
        w.press(&a);
        a.held = None;
        w.click(&a, false);
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let k = a.get(2).map_or(1.0, |s| s.parse().unwrap());
    let list = std::fs::read_to_string(format!("{}/list.txt", a[1])).unwrap();
    let listed: Vec<Entry> = list
        .lines()
        .map(|l| {
            let v: Vec<&str> = l.split('\t').collect();
            Entry { path: format!("/P/{}", v[0]), name: v[0].into(), folder: v[1] == "1", when: v[2].parse().unwrap(), missing: false }
        })
        .collect();
    let files = Files(a[1].clone(), listed.iter().map(|e| (hash(&e.path), e.name.clone())).collect(), None);
    let mut s = Stage { folder: a[1].clone(), k, fonts: Fonts::new(), files, look: TOKYO_NIGHT_MOON.derive() };
    let mut w = Wall::default();
    if let Some(c) = a.get(3) {
        w.community = theme::catalogue(&std::fs::read_to_string(c).unwrap());
    }
    w.monitors = vec!["HEADLESS-1".into()];
    let first: Vec<String> = listed.iter().filter(|e| ["HJ9X", "j92h", "Stud"].iter().any(|p| e.name.starts_with(p))).map(|e| e.path.clone()).collect();
    w.kept.stars = first.iter().map(|p| Star { path: p.clone(), ..Star::default() }).collect();
    if let Some(s) = w.kept.stars.last_mut() {
        s.mode = Some(theme::Mode::Dark);
    }
    w.kept.all = first.last().cloned().unwrap_or_default();
    w.open("", 0.0);
    w.fill(listed, Vec::new());
    let hits = s.save("wall", &mut w, None);
    s.save("wall-hot", &mut w, Some(Id(14, 5)));
    for (name, kind) in [("wall-mon", 5), ("wall-fill", 12), ("wall-pal", 10), ("wall-pen", 6)] {
        s.click(&mut w, &hits, kind, 0);
        s.save(name, &mut w, Some(Id(kind, 0)));
        w.key(Key::Escape, Mods::default(), 0.0);
    }
    s.look = theme::builtin("Catppuccin", true);
    s.save("wall-light", &mut w, None);
}
