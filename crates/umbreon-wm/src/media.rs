//! What plays: Windows knows, whatever the program is. It tells when something changes; nothing is polled.
use crate::later;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering::*};
use umbreon_ui::control::{Media, Play};
use umbreon_win::clock::micros;
use windows::ApplicationModel::AppInfo;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackAutoRepeatMode as Repeat;
use windows::Storage::Streams::DataReader;
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::core::*;

#[derive(Clone, Default, PartialEq)]
pub struct Playing {
    pub media: Option<Media>,
    /// Of whom, as Windows names it.
    pub who: String,
    pub players: Vec<String>,
    /// The cover as its file, and a number that changes with it.
    pub cover: Vec<u8>,
    /// When `media.at` was true, and how fast it goes.
    since: i64,
    rate: f64,
}

static mut MANAGER: Option<Manager> = None;
static mut NOW: Playing = Playing { media: None, who: String::new(), players: Vec::new(), cover: Vec::new(), since: 0, rate: 1.0 };
/// Which player is wanted, from 1. 0: whichever plays.
static mut WANTED: u32 = 0;
/// The players listened to, each with the numbers Windows gave for that.
static mut HEARD: Vec<(Session, [i64; 3])> = Vec::new();
static mut CHANGED: Option<fn()> = None;
/// A look is on its way: many things change at once when a song does.
static LOOKING: AtomicBool = AtomicBool::new(false);

struct Sent<T>(T);
unsafe impl<T> Send for Sent<T> {}

/// `changed` is called on the drawing thread each time.
pub fn start(changed: fn()) {
    unsafe { CHANGED = Some(changed) };
    later::run(
        || {
            let m = Manager::RequestAsync().and_then(|a| a.join()).ok()?;
            _ = m.SessionsChanged(&TypedEventHandler::new(|_, _| Ok(look())));
            _ = m.CurrentSessionChanged(&TypedEventHandler::new(|_, _| Ok(look())));
            Some(Sent(m))
        },
        |m| {
            unsafe { MANAGER = m.map(|m| m.0) };
            look();
        },
    );
}

pub fn now() -> &'static Playing {
    unsafe { &*(&raw const NOW) }
}

/// What plays, with how far it is by now.
pub fn media() -> Option<Media> {
    let n = now();
    let mut m = n.media.clone()?;
    if m.playing {
        m.at = (m.at + ((micros() - n.since) as f64 * n.rate) as i64).min(m.long);
    }
    Some(m)
}

pub fn wanted() -> u32 {
    unsafe { WANTED }
}

pub fn choose(n: u32) {
    unsafe { WANTED = n };
    look();
}

fn chosen(m: &Manager) -> Option<Session> {
    let all = m.GetSessions().ok()?;
    match unsafe { WANTED } {
        0 => m.GetCurrentSession().ok(),
        n => all.GetAt(n - 1).ok().or_else(|| m.GetCurrentSession().ok()),
    }
}

/// Something changed: from any thread.
fn look() {
    if LOOKING.swap(true, AcqRel) {
        return;
    }
    later::here(|| {
        let Some(m) = (unsafe { (*(&raw const MANAGER)).clone() }) else { return LOOKING.store(false, Release) };
        listen(&m);
        let m = Sent(m);
        later::run(
            move || {
                let m = m;
                LOOKING.store(false, Release);
                read(&m.0)
            },
            |p| unsafe {
                if *(&raw const NOW) != p {
                    NOW = p;
                    if let Some(f) = CHANGED {
                        f();
                    }
                }
            },
        );
    });
}

/// Hears every player, those that came since too.
fn listen(m: &Manager) {
    let heard = unsafe { &mut *(&raw mut HEARD) };
    let Ok(all) = m.GetSessions() else { return };
    let all: Vec<Session> = all.into_iter().collect();
    heard.retain(|(s, t)| {
        let stays = all.contains(s);
        if !stays {
            _ = s.RemoveMediaPropertiesChanged(t[0]);
            _ = s.RemovePlaybackInfoChanged(t[1]);
            _ = s.RemoveTimelinePropertiesChanged(t[2]);
        }
        stays
    });
    for s in all {
        if heard.iter().any(|h| h.0 == s) {
            continue;
        }
        let t = [
            s.MediaPropertiesChanged(&TypedEventHandler::new(|_, _| Ok(look()))).unwrap_or(0),
            s.PlaybackInfoChanged(&TypedEventHandler::new(|_, _| Ok(look()))).unwrap_or(0),
            s.TimelinePropertiesChanged(&TypedEventHandler::new(|_, _| Ok(look()))).unwrap_or(0),
        ];
        heard.push((s, t));
    }
}

/// The program's name: "Spotify" rather than "Spotify.exe" or "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".
pub fn name(id: &HSTRING) -> String {
    if let Ok(n) = AppInfo::GetFromAppUserModelId(id).and_then(|a| a.DisplayInfo()).and_then(|d| d.DisplayName())
        && !n.is_empty()
    {
        return n.to_string_lossy();
    }
    let id = id.to_string_lossy();
    let id = id.rsplit('!').next().unwrap_or(&id);
    let id = id.strip_suffix(".exe").unwrap_or(id);
    let mut c = id.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

fn read(m: &Manager) -> Playing {
    let mut p = Playing { rate: 1.0, ..Playing::default() };
    if let Ok(all) = m.GetSessions() {
        p.players = all.into_iter().map(|s| s.SourceAppUserModelId().map_or(String::new(), |i| name(&i))).collect();
    }
    let Some(s) = chosen(m) else { return p };
    p.who = s.SourceAppUserModelId().map_or(String::new(), |i| i.to_string_lossy());
    (p.media, p.cover) = about(&s, &mut p.since, &mut p.rate).unwrap_or((None, Vec::new()));
    p
}

fn about(s: &Session, since: &mut i64, rate: &mut f64) -> Result<(Option<Media>, Vec<u8>)> {
    let i = s.TryGetMediaPropertiesAsync()?.join()?;
    let t = |h: Result<HSTRING>| h.map_or(String::new(), |h| h.to_string_lossy());
    let mut m = Media { title: t(i.Title()), artist: t(i.Artist()), album: t(i.AlbumTitle()), ..Media::default() };
    if m.artist.is_empty() {
        m.artist = t(i.AlbumArtist());
    }
    if let Ok(b) = s.GetPlaybackInfo() {
        m.playing = b.PlaybackStatus().is_ok_and(|s| s == Status::Playing);
        m.shuffle = b.IsShuffleActive().and_then(|v| v.Value()).unwrap_or(false);
        m.repeat = match b.AutoRepeatMode().and_then(|v| v.Value()) {
            Ok(Repeat::Track) => 2,
            Ok(Repeat::List) => 1,
            _ => 0,
        };
        *rate = b.PlaybackRate().and_then(|v| v.Value()).unwrap_or(1.0);
        if let Ok(c) = b.Controls() {
            (m.next, m.previous) = (c.IsNextEnabled().unwrap_or(false), c.IsPreviousEnabled().unwrap_or(false));
        }
    }
    if let Ok(l) = s.GetTimelineProperties() {
        // In tenths of a microsecond.
        let v = |t: Result<windows::Foundation::TimeSpan>| t.map_or(0, |t| t.duration / 10);
        let start = v(l.StartTime());
        (m.at, m.long) = (v(l.Position()) - start, v(l.EndTime()) - start);
        let f = unsafe { GetSystemTimePreciseAsFileTime() };
        let now = (f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64;
        let ago = l.LastUpdatedTime().map_or(0, |t| (now - t.universal_time) / 10);
        // Some never say when; a day is no answer either.
        *since = micros() - if (0..86_400_000_000).contains(&ago) { ago } else { 0 };
    }
    let cover = i.Thumbnail().and_then(|r| bytes(&r));
    Ok(((!m.title.is_empty() || !m.artist.is_empty()).then_some(m), cover.unwrap_or_default()))
}

/// What is in a picture Windows hands over.
pub fn bytes(r: &windows::Storage::Streams::IRandomAccessStreamReference) -> Result<Vec<u8>> {
    let s = r.OpenReadAsync()?.join()?;
    let n = s.Size()?.min(20 << 20) as u32;
    let d = DataReader::CreateDataReader(&s.GetInputStreamAt(0)?)?;
    let n = d.LoadAsync(n)?.join()?;
    let mut b = alloc::vec![0; n as usize];
    d.ReadBytes(&mut b)?;
    Ok(b)
}

pub fn play(p: Play) {
    let Some(s) = (unsafe { (*(&raw const MANAGER)).as_ref() }).and_then(chosen) else { return };
    // Not waited for: the player says when it is done.
    _ = match p {
        Play::Toggle => s.TryTogglePlayPauseAsync(),
        Play::Next => s.TrySkipNextAsync(),
        Play::Previous => s.TrySkipPreviousAsync(),
        Play::Repeat(n) => s.TryChangeAutoRepeatModeAsync([Repeat::None, Repeat::List, Repeat::Track][n.min(2) as usize]),
        Play::Shuffle(on) => s.TryChangeShuffleActiveAsync(on),
        Play::Seek(t) => {
            let start = s.GetTimelineProperties().and_then(|l| l.StartTime()).map_or(0, |t| t.duration);
            s.TryChangePlaybackPositionAsync(t * 10 + start)
        }
    };
}
