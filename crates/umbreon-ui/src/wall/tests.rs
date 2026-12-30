use super::*;
use crate::font::Fonts;

struct Nothing;
impl Pictures for Nothing {
    fn get(&mut self, _: Pic, _: i32) -> Option<&Picture> {
        None
    }
}

fn file(path: &str, when: u64) -> Entry {
    Entry { path: path.into(), name: path.rsplit('\\').next().unwrap().into(), when, ..Entry::default() }
}

fn sample() -> Wall {
    let mut w = Wall { monitors: ["A".into(), "B".into()].into(), current: ["C:\\P\\b2.png".into(), String::new()].into(), day: true, ..Wall::default() };
    w.open("", 0.0);
    let folder = Entry { folder: true, ..file("C:\\P\\Zoo", 0) };
    w.fill([file("C:\\P\\b10.png", 3), file("C:\\P\\b2.png", 5), file("C:\\P\\A.jpg", 4), folder].into(), Vec::new());
    draw(&mut w);
    w
}

fn draw(w: &mut Wall) -> Vec<(R, Id)> {
    let (mut f, p, mut hits) = (Fonts::new(), TOKYO_NIGHT_MOON.derive(), Vec::new());
    let (pw, ph) = (1000, 720);
    let mut px = alloc::vec![0u32; pw * ph];
    let mut u = Ui { c: Canvas::new(&mut px, pw as i32, ph as i32), f: &mut f, p: &p, k: 1.0, hot: None, was: None, turn: 1.0, held: None, hits: &mut hits, now: 1e4, busy: false, inside: 1.0 };
    w.draw(&mut u, r(10.0, 0.0, WIDE, TALL), &mut Nothing);
    hits
}

fn names(w: &Wall) -> Vec<&str> {
    w.seen.iter().map(|e| e.name.as_str()).collect()
}

/// Presses and lets go in the middle of it.
fn click(w: &mut Wall, id: Id) -> Go {
    let (hits, f) = (draw(w), Fonts::new());
    let at = hits.iter().rev().find(|h| h.1 == id).unwrap_or_else(|| panic!("{id:?} is not there")).0;
    let (x, y) = (at.cx(), at.cy());
    let top = hits.iter().rev().find(|h| h.0.has(x, y)).map(|h| h.1);
    let mut a = At { f: &f, now: 0.0, x, y, id: top, held: top };
    w.press(&a);
    a.held = None;
    w.click(&a, false)
}

fn key(w: &mut Wall, k: Key) -> Go {
    w.key(k, Mods::default(), 0.0)
}

#[test]
fn order() {
    let mut w = sample();
    assert_eq!(names(&w), ["Zoo", "A.jpg", "b2.png", "b10.png"]);
    let mut seen = Vec::new();
    for _ in 0..3 {
        click(&mut w, Id(SORT, 0));
        seen.push(names(&w).join(" "));
    }
    assert_eq!(seen, ["Zoo b10.png b2.png A.jpg", "Zoo b10.png A.jpg b2.png", "Zoo b2.png A.jpg b10.png"]);
    click(&mut w, Id(SORT, 0));
    assert_eq!((w.seen.len(), names(&w)[0]), (4, "Zoo"));
    assert_eq!([natural("a2", "a10"), natural("Image(1)", "image(1)"), natural("file", "file1"), natural("a007b", "a7c")], [Ordering::Less, Ordering::Equal, Ordering::Less, Ordering::Less]);
}

#[test]
fn putting_one() {
    let mut w = sample();
    assert_eq!(click(&mut w, Id(TILE, 1)), Go::Wall(Ask::Put("C:\\P\\A.jpg".into())));
    assert_eq!((w.kept.all.as_str(), w.current[1].as_str(), w.monitor()), ("C:\\P\\A.jpg", "C:\\P\\A.jpg", None));
    // On the second monitor only.
    click(&mut w, Id(MONITOR, 0));
    click(&mut w, Id(MONITORS, 2));
    assert_eq!((w.menu, w.monitor()), (None, Some(1)));
    key(&mut w, Key::Down);
    key(&mut w, Key::Right);
    key(&mut w, Key::Right);
    assert_eq!(key(&mut w, Key::Enter), Go::Wall(Ask::Put("C:\\P\\b2.png".into())));
    assert_eq!((w.kept.all.as_str(), w.current[0].as_str(), w.current[1].as_str()), ("C:\\P\\A.jpg", "C:\\P\\A.jpg", "C:\\P\\b2.png"));
    // Folders open, and one comes back.
    assert_eq!(click(&mut w, Id(TILE, 0)), Go::Wall(Ask::List));
    assert_eq!((w.folder(), w.ready), ("C:\\P\\Zoo", false));
    w.fill([file("C:\\P\\Zoo\\c.png", 1)].into(), Vec::new());
    assert_eq!(names(&w), ["c.png"]);
    assert_eq!(click(&mut w, Id(UP, 0)), Go::Wall(Ask::List));
    assert_eq!(w.folder(), "");
}

#[test]
fn favourites_bring_their_colours() {
    let mut w = sample();
    click(&mut w, Id(TILE, 3));
    assert_eq!(click(&mut w, Id(FAVOURITE, 0)), Go::Wall(Ask::Look(false)));
    assert_eq!((names(&w)[0], w.stars), ("b10.png", 1));
    assert_eq!(w.kept.stars[0], Star { path: "C:\\P\\b10.png".into(), mode: Some(Mode::Dark), palette: Some((Source::Community, theme::FIRST.into())) });
    // Still standing on it, the buttons change its colours only, and put it on the screen.
    assert_eq!(w.at, Some(0));
    assert_eq!(click(&mut w, Id(MODE, 1)), Go::Wall(Ask::Put("C:\\P\\b10.png".into())));
    assert_eq!((w.kept.theme.mode, w.kept.now().mode), (Mode::Dark, Mode::Light));
    click(&mut w, Id(SOURCE, 0));
    assert_eq!((w.kept.theme.source, w.kept.now().source), (Source::Community, Source::Builtin));
    // Elsewhere, those of everything.
    w.at = Some(2);
    assert_eq!(click(&mut w, Id(MODE, 2)), Go::Wall(Ask::Look(true)));
    assert_eq!((w.kept.theme.mode, w.kept.now().mode), (Mode::Auto, Mode::Light));
    let k = Kept::restore(&w.kept.save());
    assert_eq!(k, w.kept);
    // Gone from the folder.
    w.fill([file("C:\\P\\A.jpg", 4)].into(), ["c:/p/B10.png".into()].into());
    assert!(w.seen[0].missing);
    click(&mut w, Id(STAR, 0));
    assert_eq!((names(&w), w.stars), (["A.jpg"].into(), 0));
}

#[test]
fn choosing_a_palette() {
    let mut w = sample();
    click(&mut w, Id(SOURCE, 0));
    click(&mut w, Id(PALETTE, 0));
    "nord".chars().for_each(|c| assert_eq!(key(&mut w, Key::Char(c)), Go::Draw));
    assert_eq!(key(&mut w, Key::Enter), Go::Wall(Ask::Look(false)));
    assert_eq!((w.kept.theme.name(), w.picker.is_some(), w.field.text.as_str()), ("Nord", true, ""));
    // Beside it: it closes, nothing else.
    let (hits, f) = (draw(&mut w), Fonts::new());
    assert_eq!(hits[0].1, Id(AWAY, 0));
    w.press(&At { f: &f, now: 0.0, x: 20.0, y: 20.0, id: Some(Id(AWAY, 0)), held: None });
    assert!(w.picker.is_none());
    click(&mut w, Id(SOURCE, 1));
    click(&mut w, Id(PALETTE, 0));
    key(&mut w, Key::Down);
    key(&mut w, Key::Enter);
    assert_eq!(w.kept.theme.name(), "m3-tonal-spot");
    assert_eq!((key(&mut w, Key::Escape), key(&mut w, Key::Escape)), (Go::Draw, Go::Close));
}

#[test]
fn a_plain_colour() {
    let mut w = sample();
    click(&mut w, Id(PEN, 0));
    w.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, 0.0);
    w.paste("102030", 0.0);
    draw(&mut w);
    assert_eq!(key(&mut w, Key::Enter), Go::Wall(Ask::Put("color:#102030".into())));
    click(&mut w, Id(FAVOURITE, 0));
    assert_eq!((names(&w)[0], w.seen[0].missing), ("#102030", false));
    "a.j".chars().for_each(|c| assert_eq!(key(&mut w, Key::Char(c)), Go::Draw));
    assert_eq!(names(&w), ["A.jpg"]);
}
