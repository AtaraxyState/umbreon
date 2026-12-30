//! Draws every panel into raw pictures for tools/compare.py: `cargo run --example shots -- FOLDER [scale]`.
//! `PREFS="osd.border_width=3;bar.default.position=bottom"` draws them with these settings.
use umbreon_ui::{bar, canvas::*, control::{self, Control, Gadget, Info, Known, Machine, Note, Screen, Station, Words}, edit::*, font::*, icons, launcher::*, osd, session::SessionPanel, style::*, ui::*};

/// Emoji only, from Windows' font when the third argument says where it is.
struct Some_(Option<Emoji>, Option<Picture>);
impl Pictures for Some_ {
    fn get(&mut self, p: Pic, size: i32) -> Option<&Picture> {
        if p == Pic::Wallpaper || p == Pic::Cover {
            // Raw: width, height, then pixels as the canvas has them.
            let b = std::fs::read(std::env::var(if p == Pic::Cover { "COVER" } else { "WALL" }).ok()?).ok()?;
            let v: Vec<u32> = b.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            self.1 = Some(Picture { w: v[0] as i32, h: v[1] as i32, px: v[2..].to_vec() });
            return self.1.as_ref();
        }
        let Pic::Emoji(c) = p else { return None };
        self.1 = self.0.as_ref()?.draw(c, size);
        self.1.as_ref()
    }
}

struct Shots {
    folder: String,
    k: f32,
    fonts: Fonts,
}

impl Shots {
    fn save(&mut self, name: &str, w: f32, h: f32, hot: Option<Id>, mut draw: impl FnMut(&mut Ui, R)) {
        let (k, m) = (self.k, 20.0 * self.k);
        let (pw, ph) = ((w * k + 2.0 * m).round() as i32, (h * k + 2.0 * m).round() as i32);
        let mut px = vec![0u32; (pw * ph) as usize];
        let (p, mut hits, mut ms) = (TOKYO_NIGHT_MOON.derive(), Vec::new(), Vec::new());
        for _ in 0..5 {
            px.fill(0);
            hits.clear();
            let t = std::time::Instant::now();
            let mut u = Ui { c: Canvas::new(&mut px, pw, ph), f: &mut self.fonts, p: &p, k, hot, was: None, turn: 1.0, held: None, hits: &mut hits, now: 1e5, busy: false, inside: 1.0 };
            draw(&mut u, r(m, m, (w * k).round(), (h * k).round()));
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let mut o = format!("P7\nWIDTH {pw}\nHEIGHT {ph}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
        px.iter().for_each(|p| o.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]));
        std::fs::write(format!("{}/{name}.pam", self.folder), o).unwrap();
        println!("{name}: {pw}x{ph}, first {:.2} ms, then {:.2} ms, {} places to click", ms[0], ms[4], hits.len());
    }
}

fn launcher() -> Launcher {
    let mut l = Launcher::new();
    // What the photographs show, in their order.
    let recent = [("Konsole", "Terminal", 7), ("Bitwarden", "Password Manager", 8), ("Discord", "Internet Messenger", 0), ("Zen Browser", "Web Browser", 0), ("Dolphin", "File Manager", 7),
        ("Ankama Launcher 2", "The Ankama Launcher", 3), ("Steam", "Application for managing and playing games on Steam", 0), ("Firefox", "Web Browser", 0),
        ("Supersonic", "A lightweight cross-platform desktop client for self-hosted music servers", 1), ];
    let more = [("KDE Connect", "Device Synchronization", 0), ("KDE Connect Indicator", "Display information about your devices", 0), ("KDE Connect SMS", "Text Messaging", 0),
        ("Sunshine", "Self-hosted game stream host for Moonlight", 0), ("Qt Designer", "Interface Designer", 2), ("GIMP", "Image Editor", 4), ("Emacs", "", 2)];
    l.apps = recent.iter().chain(&more).map(|(n, a, k)| App { id: n.to_string(), name: n.to_string(), about: a.to_string(), exe: String::new(), kind: *k }).collect();
    let all = 100 - l.apps.len();
    l.apps.extend((0..all).map(|n| App { id: format!("x{n}"), name: format!("App {n}"), kind: 255, ..Default::default() }));
    recent.iter().rev().for_each(|a| l.usage.record(a.0));
    l
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let set = std::env::var("PREFS").unwrap_or_default();
    let set = set.split(';').filter_map(|p| p.split_once('=')).map(|(p, v)| {
        let v = match v {
            "true" | "false" => Value::On(v == "true"),
            _ => v.parse().map_or_else(|_| Value::Text(v.into()), Value::Num),
        };
        (p.to_string(), v)
    });
    umbreon_ui::prefs::all().take(set.collect());
    let k = a.get(2).map_or(1.0, |s| s.parse().unwrap());
    let mut s = Shots { folder: a[1].clone(), k, fonts: Fonts::new() };
    let font = a.get(3).map(|p| &*std::fs::read(p).unwrap().leak());
    let mut pics = Some_(font.and_then(Emoji::new), None);
    let (w, h) = osd::Note::volume(0.65, false).size();
    s.save("osd-65", w, h, None, |u, b| osd::Note::volume(0.65, false).draw(u, b, 1.0));
    s.save("osd-mute", osd::WIDTH, osd::HEIGHT, None, |u, b| osd::Note { icon: icons::VOLUME_X, ..osd::Note::volume(1.0, true) }.draw(u, b, 1.0));
    let shown = bar::Shown { clock: "23:54".into(), media: None, tray: vec![], unread: false, quiet: true, net: bar::Net::Wifi(50), net_name: "Maison".into(), blue: Some((true, 0)), sound: Some((0.0, false)), battery: Some((81, false)), light: None, monitor: None, more: bar::More::NONE };
    s.save("bar", 2560.0 - 2.0 * bar::ends(), bar::height(), None, |u, b| {
        bar::shadow(&mut u.c, b, (bar::form().1 * u.k).round(), bar::form().0, u.k);
        shown.draw(u, b, &bar::Spaces { shown: 0, count: 1, focused: true, used: 0 }, &mut bar::Motion::default(), &mut Some_(None, None))
    });
    let mut p = SessionPanel::default();
    s.save("session", p.size().0, p.size().1, None, |u, b| p.draw(u, b, &mut Some_(None, None)));
    let i = Info {
        user: "Rain".into(),
        about: ["rain@Icathia", "Uptime – 3 minutes", "Noctalia v5.8.0 (v5.8.0)", "Umbriel 1.1.0 (v1.1.0)"].map(String::from),
        time: "23:54".into(),
        date: "samedi, 26/12/2026".into(),
        weather: (icons::WEATHER_CLOUD, "No location set".into()),
        net: bar::Net::Wifi(48),
        net_name: "Maison".into(),
        wifi: Some(true),
        bluetooth: Some(true),
        quiet: true,
        power: Some(2),
        ..Info::default()
    };
    let mut c = Control::default();
    c.info = i;
    c.info.screens = vec![Screen { name: "Headless output 1".into(), detail: "2560x1440 @ 100%".into(), light: None }];
    c.info.batteries = vec![(icons::KEYBOARD, "G502 X PLUS".into(), 81)];
    c.info.link = ("Maison".into(), "192.168.1.75  •  48%  •  5 GHz".into());
    c.info.vpns = vec![("Bureau".into(), false)];
    c.info.scanning = true;
    let station = |name: &str, strength, locked, known| Station { name: name.into(), strength, locked, known, place: (known != Known::New).then_some(0) };
    c.info.stations = vec![
        station("Maison", 48, true, Known::Used),
        station("Enceinte du salon", 59, false, Known::New),
        station("Voisin 1", 45, true, Known::New),
        station("Voisin 2", 30, true, Known::New),
    ];
    let gadget = |id, icon, name: &str| Gadget { id, icon, name: name.into(), known: Known::Saved, battery: None, signal: None, busy: false, address: "00:11:22:33:44:55".into(), auto: true };
    c.info.gadgets = vec![gadget(1, icons::BLUETOOTH_DEVICE_GAMEPAD, "DualSense Wireless Controller"), gadget(2, icons::BLUETOOTH_DEVICE_HEADSET, "WH-1000XM3")];
    let flat = |v: f32, last: f32| (0..120).map(|n| if n > 116 { last } else { v }).collect::<Vec<f32>>();
    let wave = |a: f32, b: f32| (0..120).map(|n| if n < 85 { 0.0 } else { a + b * ((n * 7919 % 13) as f32 / 13.0) }).collect::<Vec<f32>>();
    c.info.machine = Machine {
        lines: [flat(0.02, 0.05), flat(0.18, 0.55), flat(0.12, 0.12), flat(0.0, 0.0), flat(0.0, 0.0), flat(0.0, 0.34), wave(0.3, 0.2), wave(0.6, 0.4)],
        values: ["3%", "59°C", "7.8 GiB · 12%", "6%", "1.9 GiB", "47°C", "3.7 MB/s", "7.5 MB/s"].map(String::from),
        what: ["AMD Ryzen 9 3900X 12-Core Processor", "NVIDIA GeForce RTX 4070", "CachyOS", "Linux 7.4.0-5-cachyos", "Umbriel", "Up 4 minutes · 8 days"].map(String::from),
        use_: [
            (icons::ACTIVITY, "CPU Load", "0.65 / 0.69 / 0.33"),
            (icons::MEMORY, "RAM", "7.8 / 62.7 GiB"),
            (icons::ARROWS_EXCHANGE, "Swap", "0.0 / 62.7 GiB"),
            (icons::STORAGE, "/", "0.8 / 2.0 TB (40%)"),
        ]
        .map(|(g, a, b)| (g, a.into(), b.into()))
        .to_vec(),
        since: 0.0,
        procs: Vec::new(),
        watched: String::new(),
    };
    let words = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
    c.info.today = (2026, 12, 26);
    c.info.words = Words {
        months: words("January February March April May June July August September October November December").try_into().unwrap(),
        days: words("dimanche lundi mardi mercredi jeudi vendredi samedi").try_into().unwrap(),
        short: words("dim. lun. mar. mer. jeu. ven. sam.").try_into().unwrap(),
        first: 1,
    };
    let note = |id, app: &str, title: &str, body: &str| Note { id, app: app.into(), title: title.into(), body: body.into(), when: "just now".into(), ..Note::default() };
    let long = "A message that is a little longer, to see how the text goes on to the next line when it does not fit on a single line of the card, and what happens after that when there is really far too much of it.";
    let notes = [
        note(4, "System", "Low battery", "5 % left"),
        note(3, "Discord", "Rain", "Second message"),
        note(2, "Discord", "Rain", long),
        note(1, "Firefox", "Download finished", "umbreon.zip was saved to Downloads."),
    ];
    for t in control::TABS.iter() {
        Panel::open(&mut c, t.0, 0.0);
        s.save(&format!("cc-{}", t.0), c.size().0, c.size().1, None, |u, b| c.draw(u, b, &mut Some_(None, None)));
    }
    {
        use umbreon_ui::toast::*;
        let toast = |id: u32, title: &str, body: &str, answers: &[&str]| Toast { id, app: "Essai".into(), title: title.into(), body: body.into(), answers: answers.iter().map(|a| a.to_string()).collect(), lasts: Some(1e9), ..Toast::default() };
        let long = "A title that is really very long and does not fit on a single line at all, nor even on two of them, so it is cut";
        let kinds = [
            toast(1, "Deux boutons", "Une question ?", &["Oui", "Non"]),
            Toast { urgent: true, lasts: None, ..toast(2, "Urgent", "Batterie presque vide", &[]) },
            toast(3, "Titre seul", "", &[]),
            toast(4, long, "Court", &[]),
            toast(5, "Quatre boutons", "Texte", &["Accepter", "Refuser", "Rappeler plus tard", "Un bouton au texte long"]),
        ];
        let reply = |id| Toast { reply: Some((0, "Reply".into())), ..toast(id, "Direct reply", "Hi, how are you?", &["Reply"]) };
        let answers = [reply(1), toast(2, "Trois boutons", "Texte", &["Accepter", "Refuser", "Rappeler plus tard"]), reply(3)];
        let text = "A message that is a little longer, to see how the text goes on to the next line when it does not fit on a single line of the card.";
        let four = [
            Toast { app: "Firefox".into(), ..toast(1, "Download finished", "umbreon.zip was saved to Downloads.", &[]) },
            Toast { app: "Noctalia".into(), art: Some((2560.0, 1440.0)), icon: Some(umbreon_ui::icons::SCREENSHOT), ..toast(2, "Screenshot saved", "screenshot_20261227_005024.png", &["a", "b", "c", "d"]) },
            Toast { app: "Discord".into(), ..toast(3, "Rain", text, &[]) },
        ];
        for (name, list, typed) in [("n-kinds", &kinds[..], false), ("n-replying", &answers[..], true), ("n-four", &four[..], false)] {
            let mut pile = Toasts::new(1000.0, s.k);
            list.iter().for_each(|t| pile.add(t.clone(), None, &s.fonts, -1000.0));
            if typed {
                pile.click(Id(10, 1), false, 0.0);
                pile.measure(&s.fonts, -1000.0);
            }
            s.save(name, width(), pile.height(), None, |u, b| pile.draw(u, b, &mut Some_(None, None), false));
        }
    }
    let song = control::Media { title: "Morceau de test".into(), artist: "Umbreon".into(), playing: true, long: 20_000_000, previous: true, next: true, ..Default::default() };
    for (tab, name) in [("home", "play-home-1"), ("media", "play-0"), ("media", "play-1")] {
        c.open(tab, Default::default());
        c.info.media = Some(control::Media { album: if name == "play-1" { "Album de test".into() } else { String::new() }, ..song.clone() });
        c.info.players = vec!["Lecteur".into()];
        s.save(name, c.size().0, c.size().1, None, |u, b| c.draw(u, b, &mut Some_(None, None)));
    }
    c.info.media = None;
    c.info.quiet = false;
    c.open("notifications", Default::default());
    c.info.notes = [(2, "Un", "Un bouton", &["Ouvrir"][..]), (1, "Trois", "Trois boutons", &["Accepter", "Refuser", "Rappeler plus tard"][..])]
        .map(|(id, app, title, a)| Note { answers: a.iter().map(|a| (String::new(), a.to_string())).collect(), ..note(id, app, title, "Texte") })
        .to_vec();
    s.save("n-hist4", c.size().0, c.size().1, None, |u, b| c.draw(u, b, &mut Some_(None, None)));
    c.info.notes = notes.to_vec();
    s.save("n-hist", c.size().0, c.size().1, None, |u, b| c.draw(u, b, &mut Some_(None, None)));
    let rows = |v: &[(&str, &str)]| Tip::Rows(v.iter().map(|r| (r.0.to_string(), r.1.to_string())).collect());
    let net = rows(&[("Network", "Maison"), ("Signal", "48%"), ("Band", "5 GHz"), ("Interface", "wlan0"), ("IP", "192.168.1.75"), ("Download", "202.9 kB/s"), ("Upload", "12.3 MB/s"), ("Networks", "1 network")]);
    for (name, t) in [("t-net", net), ("t-bat", rows(&[("G502 X PLUS", "81%")]))] {
        let (w, h) = t.size(&s.fonts, 1.0);
        println!("{name} {w} x {h}");
        s.save(name, w, h, None, |u, b| u.told(b, &t));
    }
    let mut l = launcher();
    let no = Mods::default();
    let mut shot = |name: &str, l: &mut Launcher, hot| s.save(name, 760.0, HEIGHT, hot, |u, b| l.draw(u, b, &mut pics));
    let fonts = Fonts::new();
    let point = |l: &mut Launcher, id, right, x, y| drop(l.click(&At { f: &fonts, now: 0.0, x, y, id: Some(id), held: None }, right));
    let write = |l: &mut Launcher, t: &str| {
        l.begin("", 1e5);
        t.chars().for_each(|c| drop(l.key(Key::Char(c), no, 1e5)));
    };
    l.begin("", 1e5);
    shot("launcher", &mut l, None);
    shot("l-hover", &mut l, Some(Id(2, 3)));
    point(&mut l, Id(1, 2), false, 0.0, 0.0);
    shot("l-categories", &mut l, None);
    l.begin("", 1e5);
    point(&mut l, Id(8, 0), false, 0.0, 0.0);
    shot("l-session", &mut l, None);
    write(&mut l, "/");
    shot("launcher-cmd", &mut l, None);
    write(&mut l, "/emo ");
    shot("l-emoji", &mut l, None);
    write(&mut l, "2*(3+4)");
    shot("l-calc", &mut l, None);
    write(&mut l, "zzzz");
    shot("l-none", &mut l, None);
    point(&mut l, Id(1, 1), false, 0.0, 0.0);
    shot("l-menu-before", &mut l, None);
    point(&mut l, Id(2, 4), true, 20.0 + 215.0, 20.0 + 290.0);
    shot("l-menu", &mut l, None);
    point(&mut l, Id(6, 0), false, 0.0, 0.0);
    l.begin("", 1e5);
    point(&mut l, Id(6, 0), false, 0.0, 0.0);
    shot("l-grid", &mut l, None);

    // The settings window, page by page, with what the photographs have.
    use umbreon_ui::{prefs::{self, S, Value}, settings::Settings};
    let p = prefs::all();
    p.put(S::Source, Value::Pick(2));
    p.put(S::Community, Value::Text("Tokyo Night Moon".into()));
    p.put(S::End, Value::List("media tray notifications clipboard network bluetooth volume brightness battery mediaserver control-center session".split(' ').map(String::from).collect()));
    let page = |s: &mut Shots, name: &str, then: &mut dyn FnMut(&mut Settings, &Fonts)| {
        let mut w = Settings::default();
        w.open(name.split(' ').next().unwrap(), 0.0);
        then(&mut w, &s.fonts);
        s.save(&format!("st-{}", name.replace(' ', "-")), 1020.0, 900.0, None, |u, b| w.draw(u, b, &mut Some_(None, None)));
    };
    for n in prefs::SECTIONS {
        page(&mut s, n.0, &mut |_, _| ());
    }
    let click = |w: &mut Settings, f: &Fonts, id: Id| {
        let a = At { f, now: 0.0, x: 0.0, y: 0.0, id: Some(id), held: Some(id) };
        w.press(&a);
        w.click(&a, false)
    };
    page(&mut s, "bar list", &mut |w, f| {
        click(w, f, Id(310, 0));
        click(w, f, Id(310, 5));
    });
    // A window as narrow as half of a small screen.
    let mut w = Settings::default();
    w.open("appearance", 0.0);
    s.save("st-narrow", 784.0, 846.0, None, |u, b| w.draw(u, b, &mut Some_(None, None)));
    page(&mut s, "bar add", &mut |w, f| _ = click(w, f, Id(326, 1)));
    page(&mut s, "appearance search", &mut |w, _| "border".chars().for_each(|c| _ = w.key(Key::Char(c), Mods::default(), 0.0)));
    let (k, mut w) = (s.k, Settings::default());
    w.open("osd", 0.0);
    let mut opened = false;
    s.save("st-osd-drop", 1020.0, 900.0, None, |u, b| {
        w.draw(u, b, &mut Some_(None, None));
        if !core::mem::replace(&mut opened, true) {
            let (r, id) = *u.hits.iter().find(|h| h.1.0 == 314).unwrap();
            let a = At { f: u.f, now: 0.0, x: r.x + k, y: r.y + k, id: Some(id), held: Some(id) };
            w.click(&a, false);
        }
    });
}
