use super::*;
use crate::font::Fonts;

struct Nothing;
impl Pictures for Nothing {
    fn get(&mut self, _: Pic, _: i32) -> Option<&Picture> {
        None
    }
}

fn text(s: &str) -> Entry {
    Entry { title: title(s), size: s.len() as u64, hash: s.bytes().fold(7, |h, b| h * 31 + b as u64), when: 1000, ..Entry::default() }
}

fn image(size: u64) -> Entry {
    Entry { kind: Kind::Image, title: "Image".into(), size, hash: size, shape: (1920, 1080), ..Entry::default() }
}

fn sample() -> Clip {
    let mut c = Clip { time: 1000, ..Clip::default() };
    ["un", "deux", "trois"].iter().for_each(|s| assert_eq!(c.add(text(s)), Some(vec![])));
    c.open("", 0.0);
    draw(&mut c);
    c
}

fn draw(c: &mut Clip) -> Vec<(R, Id)> {
    let (mut f, p, mut hits) = (Fonts::new(), TOKYO_NIGHT_MOON.derive(), Vec::new());
    let mut px = vec![0u32; 740 * 580];
    let mut u = Ui { c: Canvas::new(&mut px, 740, 580), f: &mut f, p: &p, k: 1.0, hot: None, was: None, turn: 1.0, held: None, hits: &mut hits, now: 1e4, busy: false, inside: 1.0 };
    c.draw(&mut u, r(10.0, 10.0, WIDE, TALL), &mut Nothing);
    hits
}

fn titles(c: &Clip) -> Vec<&str> {
    c.seen.iter().map(|n| c.all[*n].title.as_str()).collect()
}

/// Presses and lets go in the middle of it.
fn click(c: &mut Clip, kind: u16, n: u32) -> Go {
    let (hits, f, id) = (draw(c), Fonts::new(), Id(kind, n));
    let at = hits.iter().rev().find(|h| h.1 == id).unwrap_or_else(|| panic!("{id:?} is not there")).0;
    let (x, y) = (at.cx(), at.cy());
    let top = hits.iter().rev().find(|h| h.0.has(x, y)).map(|h| h.1);
    let mut a = At { f: &f, now: 0.0, x, y, id: top, held: top };
    c.press(&a);
    a.held = None;
    c.click(&a, false)
}

fn key(c: &mut Clip, k: Key) -> Go {
    c.key(k, Mods::default(), 0.0)
}

#[test]
fn order() {
    let mut c = sample();
    assert_eq!(titles(&c), ["trois", "deux", "un"]);
    // The same again changes nothing; an older one comes back as new.
    assert_eq!(c.add(text("trois")), None);
    assert_eq!(c.add(text("un")), Some(vec![]));
    assert_eq!(titles(&c), ["un", "trois", "deux", "un"]);
    // Pinned, it stays above whatever comes, and is not taken twice.
    click(&mut c, ROWS, 2);
    assert_eq!(click(&mut c, PIN, 0), Go::Clip(Ask::Keep(vec![], false)));
    assert_eq!((titles(&c)[0], c.selected), ("deux", 0));
    assert_eq!(c.add(text("deux")), None);
    c.add(text("quatre"));
    assert_eq!(titles(&c), ["deux", "quatre", "un", "trois", "un"]);
    // Used, a pinned one stays where it is and another becomes the newest.
    assert!(matches!(key(&mut c, Key::Enter), Go::Clip(Ask::Put(_, true))));
    assert_eq!(titles(&c)[0], "deux");
    (0..3).for_each(|_| drop(key(&mut c, Key::Down)));
    assert!(matches!(click(&mut c, COPY, 0), Go::Clip(Ask::Put(_, false))));
    assert_eq!(titles(&c), ["deux", "trois", "quatre", "un", "un"]);
    assert_eq!(c.selected, 1);
    // Not pinned any more: the first of the others.
    click(&mut c, ROWS, 0);
    click(&mut c, PIN, 0);
    assert!(c.all.iter().all(|e| !e.pinned));
    assert_eq!(titles(&c)[0], "deux");
}

#[test]
fn room() {
    let mut c = Clip::default();
    c.add(text("kept"));
    c.again(None);
    c.pin(1);
    c.add(text("old"));
    (0..5).for_each(|n| drop(c.add(image((60 << 20) + n))));
    // The oldest picture leaves, not the older text.
    assert_eq!(c.all.iter().filter(|e| e.kind == Kind::Image).count(), 4);
    assert_eq!(c.all.last().unwrap().title, "old");
    let gone: usize = (0..100).map(|n| c.add(text(&format!("t{n}"))).unwrap().len()).sum();
    assert_eq!((c.all.len(), gone), (100 + 1, 5));
    assert!(c.all[0].pinned);
    let mut ids: Vec<u32> = c.all.iter().map(|e| e.id).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 100 + 1);
}

#[test]
fn deleting() {
    let mut c = sample();
    let id = |c: &Clip| c.chosen().unwrap().id;
    // Twice the key, or the key and the button.
    let first = id(&c);
    assert_eq!(key(&mut c, Key::Delete), Go::Draw);
    assert_eq!(key(&mut c, Key::Delete), Go::Clip(Ask::Keep(vec![first], false)));
    assert_eq!(titles(&c), ["deux", "un"]);
    click(&mut c, DELETE, 0);
    click(&mut c, CANCEL, 0);
    assert_eq!(titles(&c).len(), 2);
    // Choosing another one asks again.
    click(&mut c, DELETE, 0);
    key(&mut c, Key::Down);
    assert_eq!(c.ask, None);
    let (one, two) = (c.all[0].id, c.all[1].id);
    click(&mut c, PIN, 0);
    click(&mut c, CLEAR, 0);
    assert_eq!(click(&mut c, KEEP, 0), Go::Clip(Ask::Keep(vec![one], false)));
    // Only pinned ones are left: no choice any more.
    click(&mut c, CLEAR, 0);
    assert!(!draw(&mut c).iter().any(|h| h.1.0 == KEEP));
    assert_eq!(click(&mut c, SURE, 0), Go::Clip(Ask::Keep(vec![two], true)));
    assert!(!draw(&mut c).iter().any(|h| [CLEAR, DELETE, ROWS].contains(&h.1.0)));
    assert_eq!(key(&mut c, Key::Enter), Go::Stay);
}

#[test]
fn looking_for_one() {
    let mut c = sample();
    c.add(image(5));
    "TR".chars().for_each(|l| drop(key(&mut c, Key::Char(l))));
    assert_eq!(titles(&c), ["trois"]);
    assert_eq!(c.missing(), Some(3));
    c.body = Some((3, "trois".into(), false));
    assert_eq!(c.missing(), None);
    // The key deletes letters while there are some after the caret.
    key(&mut c, Key::Home);
    key(&mut c, Key::Delete);
    assert_eq!((c.field.text.as_str(), c.ask), ("R", None));
    click(&mut c, CROSS, 0);
    assert_eq!(titles(&c), ["Image", "trois", "deux", "un"]);
    // What comes in the meantime does not move what one looks at.
    click(&mut c, ROWS, 2);
    c.add(text("cinq"));
    assert_eq!(c.chosen().unwrap().title, "deux");
    draw(&mut c);
    assert!(c.wanted.iter().any(|w| matches!(w.0, Pic::Clip(_))));
}

#[test]
fn a_long_list_scrolls() {
    let mut c = Clip::default();
    (0..40).for_each(|n| drop(c.add(text(&format!("ligne {n}")))));
    c.open("", 0.0);
    let rows = |c: &mut Clip| draw(c).iter().filter(|h| h.1.0 == ROWS).map(|h| h.1.1).collect::<Vec<_>>();
    // The ninth is cut.
    assert_eq!(rows(&mut c), (0..9).collect::<Vec<_>>());
    key(&mut c, Key::PageDown);
    (0..60).for_each(|_| drop(key(&mut c, Key::Down)));
    assert_eq!(c.selected, 39);
    assert_eq!(rows(&mut c).last(), Some(&39));
    let f = Fonts::new();
    let q = c.roll.room;
    let a = At { f: &f, now: 0.0, x: q.cx(), y: q.cy(), id: None, held: None };
    assert_eq!(c.wheel(&a, 100.0), Go::Draw);
    assert_eq!(rows(&mut c)[0], 0);
    // A long text too.
    let long: String = (0..90).map(|n| format!("{n}\n")).collect();
    c.body = Some((c.chosen().unwrap().id, body(&long).0, false));
    draw(&mut c);
    let q = c.page.room;
    let a = At { f: &f, now: 1e4, x: q.cx(), y: q.cy(), id: None, held: None };
    assert_eq!(c.wheel(&a, -1.0), Go::Draw);
    assert!(c.page.down > 0.0);
}

#[test]
fn texts() {
    assert_eq!(title("  fn main() {\r\n\tlet x;\n}\n"), "fn main() { let x; }");
    assert_eq!(title(&"é".repeat(300)).chars().count(), 100);
    assert_eq!(body("a\tb\r\nc"), ("a    b\nc".into(), false));
    assert_eq!(body(&"\n".repeat(500)).0.len(), LINES - 1);
    assert!(body(&"x".repeat(LETTERS + 1)).1);
    assert_eq!([0, 1023, 1024, 249_242, 5 << 20].map(bytes), ["0 B", "1023 B", "1.0 KB", "243.4 KB", "5.0 MB"]);
    let now = 1_798_329_600; // 27 December 2026 at 0:00
    assert_eq!([0, 60, 7200, 86400, 6 * 86400].map(|s| ago(now, now - s, 0)), ["just now", "1 min ago", "2 hr ago", "1 day ago", "6 days ago"]);
    assert_eq!([8, 25, 56, 300, 361].map(|d| ago(now, now - d * 86400, 0)), ["Dec 19", "Dec  2", "Nov  1", "Mar  2", "Dec 31"]);
    assert_eq!(ago(now, now - 8 * 86400, -3600), "Dec 18");
}

#[test]
fn colours() {
    let c = |s| css(s).map(|c| c.0);
    assert_eq!(c(" #d7729f\n"), Some(0xd7729f));
    assert_eq!([c("#f0a"), c("#f0a8"), c("#11223380")], [Some(0xff00aa), Some(0xff00aa), Some(0x112233)]);
    assert_eq!([c("rgb(215, 114, 159)"), c("RGB(215 114 159 / 50%)"), c("rgba(100%,0%,0%,.5)")], [Some(0xd7729f), Some(0xd7729f), Some(0xff0000)]);
    assert_eq!([c("hsl(0, 100%, 50%)"), c("hsl(120deg 100% 25%)"), c("hsl(-120 100% 50%)"), c("hsl(0.5turn 100% 50%)")], [Some(0xff0000), Some(0x008000), Some(0x0000ff), Some(0x00ffff)]);
    assert_eq!([c("facade"), c("#12345"), c("#+12345"), c("rgb(300,0,0)"), c("rgb(1,2)"), c("red"), c("")], [None; 7]);
}

#[test]
fn comes_back() {
    let mut c = sample();
    c.add(image(5));
    c.pin(2);
    let mut d = Clip::default();
    d.restore(&c.save());
    assert_eq!(d.all, c.all);
    assert_eq!((d.latest().unwrap().kind, d.latest().unwrap().shape), (Kind::Image, (1920, 1080)));
    d.restore("1\t0\tnonsense\n\n7\t9\t1\t1\t0\t0\t1\t0\tx\n");
    assert!(d.all.is_empty());
}
