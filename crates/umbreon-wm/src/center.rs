//! What the control centre shows, and what it does. Nothing here is asked for while it is closed.
//!
//! Each page looks up its own things when it comes on screen; the slow ones come later and the page is drawn again.
use crate::{audio, bar, blue, inbox, keep, later, lights, listen, machine, media, mixer, monitor, panel, pic, quick, sys, toasts, weather, wifi};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ptr::null;
use core::sync::atomic::{AtomicBool, Ordering::*};
use umbreon_ui::bar::Net;
use umbreon_ui::control::{Act, Control, Device, Info, Level, Sky, Voice, Words};
use umbreon_ui::icons;
use umbreon_ui::osd::Note;
use umbreon_ui::prefs::{self, S};
use umbreon_ui::ui::Pic;
use windows_sys::Win32::Globalization::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::*;

const HOME: usize = 0;
const MEDIA: usize = 1;
const AUDIO: usize = 2;
const MONITOR: usize = 3;
const SYSTEM: usize = 4;
const NETWORK: usize = 6;
const BLUETOOTH: usize = 7;
const NOTES: usize = 10;

#[derive(Default)]
struct State {
    watch: machine::Watch,
    sound: mixer::Sound,
    /// The page on screen, None while closed.
    tab: Option<usize>,
    /// For the moving bars, and whether they do.
    ears: Option<listen::Listener>,
    moves: bool,
}

static mut STATE: Option<State> = None;
static MIXING: AtomicBool = AtomicBool::new(false);
static LISTING: AtomicBool = AtomicBool::new(false);
static PAIRED: AtomicBool = AtomicBool::new(false);

fn state() -> &'static mut State {
    unsafe { (*(&raw mut STATE)).get_or_insert_with(State::default) }
}

/// Changes what is shown, if it still is.
fn change(f: impl FnOnce(&mut Info)) {
    if state().tab.is_some() {
        f(&mut panel::control().info);
        panel::redraw();
    }
}

// ---- words and time ----

pub fn locale(what: u32) -> String {
    let mut b = [0u16; 100];
    unsafe { GetLocaleInfoEx(null(), what, b.as_mut_ptr(), 100) };
    sys::narrow(&b)
}

fn words() -> Words {
    let mut w = Words::default();
    for n in 0..12 {
        w.months[n] = locale(LOCALE_SMONTHNAME1 + n as u32);
    }
    // Windows begins with Monday.
    for n in 0..7 {
        w.days[(n + 1) % 7] = locale(LOCALE_SDAYNAME1 + n as u32);
        w.short[(n + 1) % 7] = locale(LOCALE_SABBREVDAYNAME1 + n as u32);
    }
    w.first = locale(LOCALE_IFIRSTDAYOFWEEK).parse::<u32>().map_or(1, |n| (n + 1) % 7);
    w
}

fn clock(i: &mut Info) {
    let t = keep::now();
    i.time = keep::written(prefs::text(S::TimeFormat), &t);
    i.date = keep::written(prefs::text(S::DateFormat), &t);
    i.today = (t.wYear as i32, t.wMonth as u32, t.wDay as u32);
    i.about[1] = format!("Uptime – {}", machine::long(machine::uptime()));
}

/// Who is here: "Rain", "rain@Icathia".
fn who() -> (String, String) {
    use windows_sys::Win32::System::WindowsProgramming::GetUserNameW;
    unsafe {
        let (mut b, mut n) = ([0u16; 260], 260);
        GetUserNameW(b.as_mut_ptr(), &mut n);
        let user = sys::narrow(&b);
        let (mut b, mut n) = ([0u16; 260], 260);
        GetComputerNameExW(ComputerNameDnsHostname, b.as_mut_ptr(), &mut n);
        let host = sys::narrow(&b);
        // The name of the account, which is not always the one it was made with.
        let (mut b, mut n) = ([0u16; 260], 260);
        let full = sys::late!("secur32.dll", "GetUserNameExW", unsafe extern "system" fn(i32, *mut u16, *mut u32) -> u8).is_some_and(|f| f(3, b.as_mut_ptr(), &mut n) != 0);
        let name = if full && n > 0 { sys::narrow(&b) } else { user.clone() };
        let mut c = name.chars();
        let name = c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect());
        (name, format!("{user}@{host}"))
    }
}

// ---- pictures ----

/// The user's own picture: the one chosen in the settings, "avatar.png" or "avatar.jpg" next to them, else that of the Windows
/// account.
fn avatar(own: &str) -> Vec<Vec<u16>> {
    let mut v: Vec<Vec<u16>> = (!own.is_empty()).then(|| sys::wide(own)).into_iter().collect();
    v.extend(["avatar.png", "avatar.jpg"].iter().map(|n| sys::config_path(n)));
    if let Some(sid) = sys::sid() {
        let key = format!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AccountPicture\\Users\\{sid}");
        v.extend(["Image240", "Image208", "Image192", "Image448"].iter().filter_map(|n| sys::registry(HKEY_LOCAL_MACHINE, &key, n)).map(|p| sys::wide(&p)));
    }
    v.push(sys::wide("C:\\ProgramData\\Microsoft\\User Account Pictures\\user-192.png"));
    v
}

pub fn wallpaper() -> Option<Vec<u16>> {
    sys::registry(HKEY_CURRENT_USER, "Control Panel\\Desktop", "WallPaper").filter(|p| !p.is_empty()).map(|p| sys::wide(&p))
}

/// Pictures that take time: made aside, drawn once they are there.
pub fn picture(p: Pic, size: i32, k: f32) {
    let s = |v: f32| (v * k + 0.5) as i32;
    // The box of the first page's top card, without its outline.
    let (line, small) = (s(1.0).max(1), size < s(90.0));
    let (w, h) = if p == Pic::Wallpaper { (size, s(201.0) - 2 * line) } else { (size, size) };
    let own: String = prefs::text(S::Avatar).trim().into();
    later::run(
        move || match p {
            Pic::Wallpaper => wallpaper().and_then(|f| pic::kept(&f, w, h, "wallpaper.raw")),
            // The launcher's is smaller than the control centre's.
            Pic::Avatar => avatar(&own).iter().find_map(|f| pic::kept(f, w, h, if small { "avatar-small.raw" } else { "avatar.raw" })),
            _ => None,
        },
        move |made| panel::made(p, size, made),
    );
}

// ---- the weather ----

/// The last answer: for which place and unit, when, and what it said.
struct Asked {
    place: String,
    fahrenheit: bool,
    when: i64,
    asking: bool,
    sky: Option<Sky>,
    said: String,
}

static mut ASKED: Asked = Asked { place: String::new(), fahrenheit: false, when: 0, asking: false, sky: None, said: String::new() };

/// Shows what is known, and asks again if the place changed or the answer is half an hour old. A failure is asked again after
/// five minutes.
fn sky(i: &mut Info) {
    watch_sky(prefs::num(S::WeatherEvery));
    show_sky(i);
}

/// Asks for the weather if what is known of it is older than this many minutes.
pub fn watch_sky(old: f32) {
    if !prefs::on(S::WeatherOn) || prefs::on(S::Offline) {
        return;
    }
    let (place, fahrenheit): (String, bool) = (prefs::text(S::Place).trim().into(), prefs::on(S::Fahrenheit));
    let a = unsafe { &mut *(&raw mut ASKED) };
    if (a.place.as_str(), a.fahrenheit) != (place.as_str(), fahrenheit) {
        (a.place, a.fahrenheit, a.when, a.sky, a.said) = (place.clone(), fahrenheit, 0, None, String::new());
    }
    let age = umbreon_win::clock::micros() - a.when;
    let wait = if a.sky.is_some() { old as i64 } else { 5 } * 60_000_000;
    if !place.is_empty() && !a.asking && (a.when == 0 || age > wait) {
        a.asking = true;
        later::run(
            move || weather::ask(&place, fahrenheit),
            move |r| {
                let a = unsafe { &mut *(&raw mut ASKED) };
                (a.asking, a.when) = (false, umbreon_win::clock::micros());
                match r {
                    Ok(s) => {
                        crate::day::told(&s);
                        (a.sky, a.said) = (Some(s), String::new());
                    }
                    Err(e) => {
                        note!("weather: {e}\r\n");
                        (a.sky, a.said) = (None, e);
                    }
                }
                change(show_sky);
                bar::more();
            },
        );
    }
}

/// The weather that was told last.
pub fn sky_now() -> Option<&'static Sky> {
    unsafe { (*(&raw const ASKED)).sky.as_ref() }.filter(|_| prefs::on(S::WeatherOn))
}

fn show_sky(i: &mut Info) {
    if !prefs::on(S::WeatherOn) {
        (i.sky, i.sky_said, i.weather) = (None, "It is switched off in the settings.".into(), (icons::WEATHER_CLOUD, String::new()));
        return;
    }
    let a = unsafe { &*(&raw const ASKED) };
    (i.sky, i.sky_said) = (a.sky.clone(), a.said.clone());
    i.weather = match &a.sky {
        Some(s) => (s.icon, format!("{}{} {}", umbreon_ui::num::round(s.now) as i32, s.units.0, s.said)),
        None if a.place.is_empty() => (icons::WEATHER_CLOUD, "No location set".into()),
        None if a.said.is_empty() => (icons::WEATHER_CLOUD, "Loading weather…".into()),
        None => (icons::WEATHER_CLOUD, "Weather unavailable".into()),
    };
}

// ---- what the pages show ----

fn from_bar(i: &mut Info) {
    let s = bar::state();
    (i.net, i.net_name) = (s.net.clone(), s.net_name.clone());
    i.bluetooth = s.blue.map(|b| b.0);
    i.batteries = levels();
    if let Some((at, mute)) = s.sound {
        let level = Level { at, mute };
        match &mut i.output {
            Some(o) => o.level = level,
            None => i.output = Some(Device { name: audio::name(), level }),
        }
    } else {
        i.output = None;
    }
    if let Some(l) = bar::link_now() {
        let mut d: Vec<String> = Vec::new();
        if !l.ip.is_empty() {
            d.push(l.ip.clone());
        }
        if let Net::Wifi(n) = l.kind {
            d.push(format!("{n}%"));
        }
        if !l.band.is_empty() {
            d.push(l.band.into());
        }
        i.link = (l.name.clone(), d.join("  •  "));
    }
}

fn play(i: &mut Info) {
    let n = media::now();
    (i.media, i.players, i.player) = (media::media(), n.players.clone(), media::wanted());
}

fn mix() {
    if MIXING.swap(true, AcqRel) {
        return;
    }
    later::run(mixer::read, |s| {
        MIXING.store(false, Release);
        change(|i| {
            i.output = s.out.names.get(s.out.used).zip(s.out.level).map(|(n, level)| Device { name: n.clone(), level });
            i.input = s.mic.names.get(s.mic.used).zip(s.mic.level).map(|(n, level)| Device { name: n.clone(), level });
            (i.outputs, i.inputs) = ((s.out.names.clone(), s.out.used), (s.mic.names.clone(), s.mic.used));
            i.apps = s.apps.clone();
        });
        state().sound = s;
    });
}

fn networks() {
    if LISTING.swap(true, AcqRel) {
        return;
    }
    later::run(
        || (wifi::on(), wifi::stations(), wifi::vpns()),
        |(on, all, vpns)| {
            LISTING.store(false, Release);
            change(|i| (i.wifi, i.stations, i.vpns) = (on, all, vpns));
        },
    );
}

fn wifi_news(done: bool) {
    if done {
        change(|i| i.scanning = false);
    }
    networks();
}

fn devices() {
    if !PAIRED.swap(true, AcqRel) {
        later::run(blue::gadgets, |v| {
            PAIRED.store(false, Release);
            change(|i| i.gadgets = v);
        });
    }
}

/// The mouse as Noctalia shows it, under a keyboard's picture.
fn levels() -> Vec<umbreon_ui::control::Battery> {
    bar::batteries().iter().map(|l| (umbreon_ui::icons::KEYBOARD, l.name.clone(), l.percent)).collect()
}

/// A level changed.
pub fn batteries() {
    if state().tab.is_some() {
        change(|i| i.batteries = levels());
    }
}

fn blue_news(n: blue::News) {
    match n {
        blue::News::Devices => devices(),
        blue::News::Found => change(|i| i.searching = false),
        blue::News::Ask(p) => change(|i| i.pairing = p),
    }
}

fn radio() {
    later::run(
        || (blue::on(), blue::discoverable()),
        |(on, seen)| {
            bar::blue(on);
            change(|i| (i.bluetooth, i.discoverable) = (on, seen));
        },
    );
}

/// About to be shown: what is known at once.
pub fn open(c: &mut Control) {
    let i = &mut c.info;
    if i.user.is_empty() {
        i.words = words();
        let (name, who) = who();
        i.user = name;
        let (os, build) = machine::windows();
        i.about = [who, String::new(), format!("{os} ({build})"), format!("Umbreon {}", env!("CARGO_PKG_VERSION"))];
    }
    sky(i);
    clock(i);
    from_bar(i);
    play(i);
    (i.caffeine, i.night, i.power) = (quick::awake(), quick::night(), quick::power());
    if i.wifi.is_none() && wifi::there() {
        i.wifi = wifi::on();
    }
}

/// This page is shown now.
pub fn tab(n: usize) {
    let s = state();
    let was = s.tab.replace(n);
    hear();
    if was == Some(n) {
        return;
    }
    if was == Some(NETWORK) {
        wifi::listen(None);
    }
    if was == Some(BLUETOOTH) {
        blue::watch(None, false);
    }
    if was.is_none() {
        // Slow, and shown on the first page too.
        change(|i| i.quiet = bar::is_quiet());
        radio();
        later::run(wifi::on, |on| change(|i| i.wifi = on));
    }
    match n {
        NOTES => inbox::seen(),
        HOME | MEDIA => change(play),
        AUDIO => mix(),
        MONITOR => {
            let v = lights::screens();
            change(|i| {
                // What is known of their light stays until they answer again.
                let light: Vec<Option<f32>> = i.screens.iter().map(|s| s.light).collect();
                i.screens = v;
                i.screens.iter_mut().zip(light).for_each(|(s, l)| s.light = l);
            });
            later::run(lights::read, |v| change(|i| i.screens.iter_mut().zip(v).for_each(|(s, l)| s.light = l)));
        }
        NETWORK => {
            wifi::listen(Some(wifi_news));
            networks();
            let looks = wifi::scan();
            change(|i| i.scanning = looks);
        }
        BLUETOOTH => {
            change(|i| i.searching = false);
            if bar::state().blue.is_some() {
                blue::watch(Some(blue_news), false);
            }
        }
        _ => {}
    }
    tick();
}

/// Closed: everything lets go.
pub fn closed() {
    let s = state();
    match s.tab.take() {
        Some(NETWORK) => wifi::listen(None),
        Some(BLUETOOTH) => blue::watch(None, false),
        _ => {}
    }
    s.ears = None;
    s.watch.rest();
    s.sound = mixer::Sound::default();
}

/// Once a second while open.
pub fn tick() {
    let s = state();
    let Some(tab) = s.tab else { return };
    let i = &mut panel::control().info;
    let was = i.clone();
    clock(i);
    s.watch.look(bar::link_now(), &mut i.machine, panel::time());
    if tab == SYSTEM {
        i.machine.procs = monitor::programs();
        i.machine.watched = prefs::text(S::MonProcess).into();
    }
    if matches!(tab, HOME | MEDIA) {
        i.media = media::media();
    }
    if tab == AUDIO {
        mix();
    }
    if tab == MEDIA {
        hear();
    }
    // The graphs move all the time; the rest is drawn again only if it is not the same.
    let system = tab == 4;
    if !system {
        let new = i.machine.clone();
        i.machine = was.machine.clone();
        let same = *i == was;
        i.machine = new;
        if same {
            return;
        }
    }
    panel::redraw();
}

pub fn moves() -> bool {
    state().moves && state().ears.is_some()
}

/// Between two pictures, while the bars of the music move.
pub fn frame() -> bool {
    let s = state();
    let Some(l) = s.ears.as_mut() else { return false };
    s.moves = l.follow(&mut panel::control().info.bars);
    s.moves
}

/// Listens to the sound only while the bars are on screen.
fn hear() {
    let s = state();
    let want = s.tab == Some(MEDIA) && !panel::control().plain;
    if want && s.ears.is_none() {
        s.ears = listen::Listener::new().ok();
    } else if !want {
        s.ears = None;
        panel::control().info.bars = [0.0; 32];
    }
    if frame() {
        panel::redraw();
    }
}

/// The notifications are being read.
pub fn reads_notes() -> bool {
    state().tab == Some(NOTES)
}

pub fn notes() {
    if reads_notes() {
        change(|i| i.notes = inbox::list());
    }
}

/// Something the bar shows changed: network, volume, music.
pub fn news() {
    change(|i| {
        from_bar(i);
        play(i);
    });
    // Another output may be the one that plays.
    if state().tab == Some(MEDIA) {
        state().ears = None;
        hear();
    }
}

// ---- what is asked for ----

pub fn act(a: Act) {
    let s = state();
    match a {
        Act::Tab(n) => tab(n),
        Act::Wifi(on) => {
            change(|i| i.wifi = Some(on));
            later::run(
                move || wifi::set(on),
                move |_| {
                    bar::note(Note::said(S::OsdWifi, if on { icons::WIFI } else { icons::WIFI_OFF }, if on { "Wi-Fi On" } else { "Wi-Fi Off" }, on));
                    networks();
                },
            );
        }
        Act::Bluetooth(on) => {
            change(|i| i.bluetooth = Some(on));
            later::run(
                move || blue::set(on),
                |on| {
                    bar::blue(on);
                    change(|i| i.bluetooth = on);
                },
            );
        }
        Act::Caffeine(on) => {
            quick::stay_awake(on);
            bar::more();
            change(|i| i.caffeine = on);
            bar::note(Note::said(S::OsdAwake, if on { icons::CAFFEINE_ON } else { icons::CAFFEINE_OFF }, if on { "Caffeine On" } else { "Caffeine Off" }, on));
        }
        Act::NightLight(on) => {
            quick::set_night(on);
            bar::more();
            change(|i| i.night = quick::night());
            bar::note(Note::said(S::OsdNight, if on { icons::NIGHTLIGHT_ON } else { icons::NIGHTLIGHT_OFF }, if on { "Running" } else { "Night Light Off" }, on));
        }
        Act::Watch(name) => {
            prefs::all().put(S::MonProcess, prefs::Value::Text(name.clone()));
            keep::changed(&[S::MonProcess], true);
            change(|i| i.machine.watched = name);
        }
        Act::Quiet(on) => {
            bar::quiet(on);
            change(|i| i.quiet = on);
            bar::note(Note::said(S::OsdQuiet, if on { icons::BELL_OFF } else { icons::BELL }, if on { "DND On" } else { "DND Off" }, on));
            if on {
                toasts::clear();
            }
            later::run(move || quick::wish(on), |_| {});
        }
        Act::Power(n) => {
            quick::set_power(n);
            bar::more();
            change(|i| i.power = quick::power());
            let (icon, name) = [(icons::POWERSAVER, "Power Saver"), (icons::BALANCED, "Balanced"), (icons::PERFORMANCE, "Performance")][(n as usize).min(2)];
            bar::note(Note::said(S::OsdPower, icon, name, true));
        }
        Act::Volume(Voice::Out, v) => audio::set_level(v),
        Act::Mute(Voice::Out, on) => {
            audio::set_mute(on);
            change(|i| i.output.iter_mut().for_each(|o| o.level.mute = on));
        }
        Act::Volume(Voice::In, v) => s.sound.set_mic(Some(v), None),
        Act::Mute(Voice::In, on) => {
            s.sound.set_mic(None, Some(on));
            change(|i| i.input.iter_mut().for_each(|o| o.level.mute = on));
        }
        Act::Volume(Voice::App(id), v) => s.sound.set_app(id, Some(v), None),
        Act::Mute(Voice::App(id), on) => {
            s.sound.set_app(id, None, Some(on));
            change(|i| i.apps.iter_mut().filter(|a| a.id == id).for_each(|a| a.level.mute = on));
        }
        Act::Output(n) | Act::Input(n) => {
            let w = if matches!(a, Act::Output(_)) { &s.sound.out } else { &s.sound.mic };
            if let Some(id) = w.ids.get(n as usize).cloned() {
                later::run(move || mixer::choose(&id), |_| mix());
            }
        }
        Act::Play(p) => media::play(p),
        Act::Player(n) => media::choose(n),
        Act::Light(n, v) => lights::set(n as usize, v),
        Act::Rescan => later::run(lights::read, |v| change(|i| i.screens.iter_mut().zip(v).for_each(|(s, l)| s.light = l))),
        Act::Leave => later::run(wifi::leave, |_| networks()),
        Act::Join(name, password) => later::run(move || wifi::join(&name, password.as_deref()), |_| networks()),
        Act::Forget(name) => later::run(move || wifi::forget(&name), |_| networks()),
        Act::Scan => {
            let looks = wifi::scan();
            change(|i| i.scanning = looks);
        }
        Act::Place(name, v) => later::run(move || wifi::place(&name, v), |_| networks()),
        Act::Vpn(n, on) => {
            if let Some(name) = panel::control().info.vpns.get(n as usize).map(|v| v.0.clone()) {
                change(|i| i.vpns[n as usize].1 = on);
                later::run(move || wifi::vpn(&name, on), |_| networks());
            }
        }
        Act::Discoverable(on) => {
            change(|i| i.discoverable = on);
            later::run(move || blue::be_discoverable(on), |_| {});
        }
        Act::Search => {
            change(|i| i.searching = true);
            blue::watch(Some(blue_news), true);
        }
        Act::Link(id, on) => blue::link(id, on),
        Act::Unpair(id) => blue::unpair(id),
        // Windows has no such choice.
        Act::Auto(..) => {}
        Act::Pair(yes) => {
            blue::answer(yes);
            change(|i| i.pairing = None);
        }
        Act::Drop(ids) => inbox::drop(ids),
        Act::Answer(id, key) => inbox::answer(id, key.parse().ok(), None),
    }
}
