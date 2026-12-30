//! Day or night: from the times someone chose, else from the sun of the place in the settings, as the weather told it last.
//! Looked at with the clock, once a minute, and only when the colours or the brightness follow it.
use crate::{center, keep, lights, panel, sys, wall};
use alloc::format;
use umbreon_ui::control::Sky;
use umbreon_ui::prefs::{self, S};
use umbreon_ui::theme::Mode;

/// "08:42 16:51": what the weather told last.
const FILE: &str = "sun.txt";
/// In minutes: the sun is asked for twice a day, when nobody looks at the weather.
const OLD: f32 = 720.0;

/// What it was at the last look, while something follows it.
static mut WAS: Option<bool> = None;
/// Rise and set, once the file was read.
static mut SUN: Option<Option<(u32, u32)>> = None;

/// "08:42" in minutes.
fn minutes(t: &str) -> Option<u32> {
    let (h, m) = t.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn both(rise: &str, set: &str) -> Option<(u32, u32)> {
    Some((minutes(rise)?, minutes(set)?))
}

fn sun() -> Option<(u32, u32)> {
    if prefs::on(S::DayOwn) {
        return both(prefs::text(S::Sunrise), prefs::text(S::Sunset));
    }
    if prefs::text(S::Place).trim().is_empty() || !prefs::on(S::WeatherOn) {
        return None;
    }
    let known = unsafe { &mut *(&raw mut SUN) };
    *known.get_or_insert_with(|| sys::read(&sys::local(FILE)).and_then(|t| t.split_once(' ').and_then(|(a, b)| both(a, b))))
}

/// Without a place on Earth and without times it is always day, as in Noctalia.
pub fn is() -> bool {
    let Some((rise, set)) = sun() else { return true };
    let t = keep::now();
    let now = t.wHour as u32 * 60 + t.wMinute as u32;
    if rise <= set { (rise..set).contains(&now) } else { now >= rise || now < set }
}

/// The weather came.
pub fn told(s: &Sky) {
    let v = both(&s.sunrise, &s.sunset);
    if v.is_some() && unsafe { *(&raw const SUN) } != Some(v) {
        unsafe { SUN = Some(v) };
        sys::write(&sys::local(FILE), &format!("{} {}", s.sunrise, s.sunset));
        look(false);
    }
}

/// Has the colours and the screens follow. `changed`: what is chosen about it did.
pub fn look(changed: bool) {
    let (auto, plan) = (panel::wall().kept.now().mode == Mode::Auto, prefs::on(S::LightPlan));
    if !auto && !plan {
        unsafe { WAS = None };
        return;
    }
    if !prefs::on(S::DayOwn) {
        center::watch_sky(OLD);
    }
    let day = is();
    let was = unsafe { core::mem::replace(&mut *(&raw mut WAS), Some(day)) };
    if was == Some(day) && !changed {
        return;
    }
    if auto && panel::wall().day != day {
        wall::turned();
    }
    if plan {
        lights::every(prefs::num(if day { S::LightDay } else { S::LightNight }));
    }
}
