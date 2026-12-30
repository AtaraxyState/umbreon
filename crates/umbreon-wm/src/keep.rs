//! What is chosen in the settings window: read from `noctalia.toml`, written there, and made true.
//!
//! The window manager reads the file too, for the height of the bar, and says when someone else changed it.
use crate::web::OFFLINE;
use crate::{bar, clip, day, inbox, install, options, panel, sys, toasts, wall};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::Ordering::Relaxed;
use umbreon_config::Flat;
use umbreon_ui::prefs::{self, ENTRIES, Kept, S, Value};
use umbreon_ui::settings::mirror as say;
use umbreon_ui::theme::{Mode, Source};
use umbreon_ui::when::{Moment, stamp};
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::Globalization::*;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::WindowsAndMessaging::SetTimer;

pub const FILE: &str = "noctalia.toml";
/// Of the bar's window, once nothing was changed for a moment.
pub const T_SAVE: usize = 11;

/// What was last read or written.
static mut KNOWN: Option<String> = None;
static mut WAITING: bool = false;

/// Reads the file. True when something is not as it was. What is wrong in it is left out; a file that cannot be read at all
/// changes nothing.
pub fn read() -> bool {
    let known = unsafe { &mut *(&raw mut KNOWN) };
    let text = sys::config(FILE).unwrap_or_default();
    // What was just chosen here is not in the file yet.
    if unsafe { WAITING } || known.as_ref() == Some(&text) {
        return false;
    }
    let Some(all) = umbreon_config::flat(&text) else {
        note!("{FILE} is unreadable, the present settings stay\r\n");
        return false;
    };
    *known = Some(text);
    let value = |v| match v {
        Flat::On(v) => Value::On(v),
        Flat::Num(v) => Value::Num(v as f32),
        Flat::Text(v) => Value::Text(v),
        Flat::List(v) => Value::List(v),
    };
    let was = prefs::all().save();
    prefs::all().take(all.into_iter().map(|(p, v)| (p, value(v))).collect());
    OFFLINE.store(prefs::on(S::Offline), Relaxed);
    prefs::all().save() != was
}

/// Writes what is chosen, if it waits to be.
pub fn save() {
    unsafe {
        if core::mem::take(&mut *(&raw mut WAITING)) {
            let text = prefs::all().save();
            sys::write(&sys::own_path(FILE), &text);
            KNOWN = Some(text);
        }
    }
}

/// How large panels, notes and notifications are on a monitor. The bar has its own.
pub fn scale(dpi: u32) -> f32 {
    dpi as f32 / 96.0 * prefs::num(S::UiScale)
}

// ---- for the settings window ----

/// The same while the window is open, when the look or the launcher was changed from somewhere else: a panel or a command.
pub fn follow() {
    if options::is_open() {
        mirror_look();
        options::touch();
    }
}

fn mirror_look() {
    let k = &panel::wall().kept;
    let t = &k.theme;
    say(S::Mode, Value::Pick(t.mode as usize));
    say(S::Source, Value::Pick(t.source as usize));
    for (s, n) in [(S::Builtin, 0), (S::Scheme, 1), (S::Community, 2)] {
        say(s, Value::Text(t.names[n].clone()));
    }
    say(S::Fill, Value::Pick(k.fill));
    let l = panel::launcher();
    say(S::Grid, Value::On(l.grid));
    say(S::SortByUsage, Value::On(l.by_use));
}

/// The settings that others keep are shown as they are now.
pub fn mirror() {
    mirror_look();
    let file = sys::config("windows.toml").and_then(|t| umbreon_config::flat(&t)).unwrap_or_default();
    for (s, key) in [(S::BarOn, "bar"), (S::Admin, "admin"), (S::NoTitles, "no_titles"), (S::Seamless, "seamless_mouse"), (S::OwnFiles, "explorer")] {
        let v = file.iter().find(|f| f.0 == key).map(|f| &f.1);
        say(s, if let Some(Flat::On(v)) = v { Value::On(*v) } else { s.first() });
    }
    say(S::MonitorSizes, Value::Text(file.iter().find_map(|f| if let ("monitor_sizes", Flat::Text(t)) = (f.0.as_str(), &f.1) { Some(t.clone()) } else { None }).unwrap_or_default()));
}

fn is_on(s: S) -> bool {
    prefs::on(s)
}

/// These are something else now, shown in the settings window already. `last`: the hand let go.
pub fn changed(all: &[S], last: bool) {
    let has = |any: &[S]| any.iter().any(|s| all.contains(s));
    if all.iter().any(|s| ENTRIES[*s as usize].kept == Kept::Here) {
        unsafe {
            WAITING = true;
            SetTimer(bar::me(), T_SAVE, 300, None);
        }
        apply(&has, last);
    }
    if !last {
        return;
    }
    // Those that others keep.
    if has(&[S::Mode, S::Source, S::Builtin, S::Scheme, S::Community]) {
        wall::retheme(has(&[S::Mode]), |t| {
            (t.mode, t.source) = (Mode::from(prefs::pick(S::Mode)), Source::from(prefs::pick(S::Source)));
            for (s, n) in [(S::Builtin, 0), (S::Scheme, 1), (S::Community, 2)] {
                if let Value::Text(v) = prefs::all().get(s) {
                    t.names[n] = v.clone();
                }
            }
        });
    }
    if has(&[S::Fill]) {
        wall::fill(prefs::pick(S::Fill));
    }
    if has(&[S::Grid, S::SortByUsage]) {
        let l = panel::launcher();
        (l.grid, l.by_use) = (is_on(S::Grid), is_on(S::SortByUsage));
        sys::write(&sys::local("launcher.txt"), &l.save());
    }
    for (s, key) in [(S::BarOn, "bar"), (S::Admin, "admin"), (S::NoTitles, "no_titles"), (S::Seamless, "seamless_mouse"), (S::OwnFiles, "explorer")] {
        if has(&[s]) {
            let old = sys::config("windows.toml").unwrap_or_else(|| crate::settings::OWN[1].1.into());
            sys::write(&sys::own_path("windows.toml"), &umbreon_config::with_key(&old, key, if is_on(s) { "true" } else { "false" }));
        }
    }
    if has(&[S::MonitorSizes])
        && let Value::Text(v) = prefs::all().get(S::MonitorSizes)
    {
        let old = sys::config("windows.toml").unwrap_or_else(|| crate::settings::OWN[1].1.into());
        let v: String = v.chars().filter(|c| c.is_ascii_digit() || " .,;".contains(*c)).collect();
        sys::write(&sys::own_path("windows.toml"), &umbreon_config::with_key(&old, "monitor_sizes", &alloc::format!("\"{v}\"")));
    }
    if has(&[S::AtStart]) {
        install::with_session(is_on(S::AtStart));
    }
}

/// Everything is as the file says: it was changed by hand.
pub fn again() {
    if read() {
        apply(&|_| true, true);
    }
    if options::is_open() {
        mirror();
        options::touch();
    }
}

/// Has the parts that do not look by themselves follow. `has`: whether one of these is another one.
fn apply(has: &dyn Fn(&[S]) -> bool, last: bool) {
    OFFLINE.store(is_on(S::Offline), Relaxed);
    if has(&[S::Thickness, S::BarEnds, S::BarRadius, S::BarConcave, S::BarShadow, S::ShadowAlpha, S::ShadowWay, S::BarSide, S::BarOff, S::BarFar, S::BarHide, S::BarRoom]) {
        bar::reshape(last);
    }
    if has(&[S::Rounds, S::RoundSize]) {
        bar::round();
    }
    if has(&[S::TuneWho, S::TuneFirst]) {
        bar::playing();
    }
    if last && has(&[S::DayOwn, S::Sunrise, S::Sunset, S::LightPlan, S::LightDay, S::LightNight, S::Place, S::WeatherOn]) {
        day::look(true);
    }
    if last && has(&[S::Start, S::Middle, S::End, S::WeatherOn, S::Place, S::Fahrenheit]) {
        bar::look_around();
    }
    if last && has(&[S::NoteHours]) {
        inbox::seen();
    }
    if has(&[S::OsdMic]) {
        bar::hear_mic();
    }
    if last && has(&[S::WallInk]) {
        wall::ground();
    }
    if has(&[S::TimeFormat, S::DateFormat, S::ClockLook]) {
        bar::minute();
    }
    if has(&[S::LightCable]) {
        bar::look_at_light();
    }
    if last && has(&[S::Avatar]) {
        panel::forget(umbreon_ui::ui::Pic::Avatar);
    }
    if has(&[S::Start, S::Middle, S::End, S::BarTips]) {
        bar::forget_told();
    }
    if has(&[S::Start, S::Middle, S::End, S::MonProcess]) {
        bar::watch_monitor();
    }
    if has(&[S::NotePlace, S::NoteX, S::NoteY, S::NoteScale, S::NoteApp, S::NoteButtons, S::NoteWide]) || last && has(&[S::UiScale, S::TypeScale, S::NoteFollow]) {
        toasts::screens();
    }
    if last && has(&[S::PureBlack, S::SyncApps, S::ShellMode, S::Contrast]) {
        wall::settled(has(&[S::SyncApps]) && is_on(S::SyncApps));
    }
    if last && has(&[S::Rotate, S::RotateEvery]) {
        wall::rotation();
    }
    if last && has(&[S::ClipOn, S::ClipMost]) {
        clip::settled();
    }
    bar::touch();
    toasts::touch();
    panel::redraw();
    options::touch();
}

// ---- dates and times ----

pub fn now() -> SYSTEMTIME {
    unsafe {
        let mut t = core::mem::zeroed();
        GetLocalTime(&mut t);
        t
    }
}

/// `t` as this pattern says, in the user's language. Any thread may ask.
pub fn written(pattern: &str, t: &SYSTEMTIME) -> String {
    let m = Moment { year: t.wYear as u32, month: t.wMonth as u32, day: t.wDay as u32, weekday: t.wDayOfWeek as u32, hour: t.wHour as u32, minute: t.wMinute as u32, second: t.wSecond as u32 };
    let mut b = [0u16; 100];
    let null = core::ptr::null();
    stamp(pattern, &m, &mut |c| unsafe {
        // Windows begins with Monday and with January.
        let (day, month) = ((m.weekday + 6) % 7, m.month.max(1) - 1);
        match c {
            'A' => return crate::center::locale(LOCALE_SDAYNAME1 + day),
            'a' => return crate::center::locale(LOCALE_SABBREVDAYNAME1 + day),
            'B' => return crate::center::locale(LOCALE_SMONTHNAME1 + month),
            'b' => return crate::center::locale(LOCALE_SABBREVMONTHNAME1 + month),
            'x' => _ = GetDateFormatEx(null, DATE_SHORTDATE, t, null, b.as_mut_ptr(), 100, null),
            'X' => _ = GetTimeFormatEx(null, 0, t, null, b.as_mut_ptr(), 100),
            _ => return crate::center::locale(if m.hour < 12 { LOCALE_S1159 } else { LOCALE_S2359 }),
        }
        sys::narrow(&b)
    })
}

/// A language of the keyboard, in the user's own.
pub fn language(id: u32) -> String {
    let (mut name, mut b) = ([0u16; 85], [0u16; 120]);
    unsafe {
        LCIDToLocaleName(id, name.as_mut_ptr(), 85, 0);
        GetLocaleInfoEx(name.as_ptr(), LOCALE_SLOCALIZEDDISPLAYNAME, b.as_mut_ptr(), 120);
    }
    sys::narrow(&b)
}

/// The files the settings window opens, by the setting that does.
pub fn push(s: S) {
    let path = match s {
        S::OpenConfig => ready("config.toml"),
        S::OpenWindows => ready("windows.toml"),
        S::OpenPrefs => {
            unsafe { WAITING |= sys::config(FILE).is_none() };
            save();
            sys::config_path(FILE)
        }
        _ => sys::log(),
    };
    sys::spawn(&format!("notepad.exe {}", sys::narrow(&path)));
}

/// The file in use. The one that comes with the program is only there once it is written.
fn ready(name: &str) -> Vec<u16> {
    if sys::config(name).is_none()
        && let Some((_, text)) = crate::settings::OWN.iter().find(|o| o.0 == name)
    {
        sys::write(&sys::own_path(name), text);
    }
    sys::config_path(name)
}
