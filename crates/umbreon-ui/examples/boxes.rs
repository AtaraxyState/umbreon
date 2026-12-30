//! Draws Umbriel's boxes for tools/compare.py: `cargo run --example boxes -- FOLDER BINDS`. BINDS: a line per shortcut, its keys,
//! a tab, what it does. The third argument is the scale.
use umbreon_ui::{boxes::*, canvas::Canvas, font::*};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let k: f32 = a.get(3).map_or(1.0, |k| k.parse().unwrap());
    let binds: Vec<(String, String)> = std::fs::read_to_string(&a[2]).unwrap().lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.into(), b.into())).collect();
    let (mut fonts, c) = (Fonts::new(), Colours::default());
    for (name, b) in [("keys", Board::shortcuts("Umbriel", "Super", &binds, &c, (2560.0 * k, 1440.0 * k), k)), ("quit", Board::quit("Umbriel", &c, k)), ("error", Board::banner(true, &[("config.toml:220:11".into(), "Error while parsing value: could not determine value type".into())], &c, 2560.0 * k, k)), ("warn", Board::banner(false, &[(String::new(), "ignoring keybind 'Mod+Foo' (bad chord)".into()), (String::new(), "ignoring keybind 'Mod+Q' (unknown action 'window-cloze')".into())], &c, 2560.0 * k, k))] {
        let (w, h) = (b.w as i32 + 40, b.h as i32 + 40);
        let mut px = vec![0u32; (w * h) as usize];
        let t = std::time::Instant::now();
        b.draw(&mut Canvas::new(&mut px, w, h), &mut fonts, 20.0, 20.0);
        println!("{name}: {} x {}, {:.2} ms", b.w, b.h, t.elapsed().as_secs_f64() * 1000.0);
        let mut o = format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
        px.iter().for_each(|p| o.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]));
        std::fs::write(format!("{}/{name}.pam", a[1]), o).unwrap();
    }
}
