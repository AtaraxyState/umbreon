//! Every device that plays or records, and how loud each application is. Looked at while the page is shown.
use crate::audio::{self, Obj, slot};
use crate::sys;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::transmute;
use core::ptr::null_mut;
use umbreon_ui::control::{Level, Noise};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::core::*;

#[derive(Default)]
pub struct Way {
    /// How Windows calls each, and how people do.
    pub ids: Vec<Vec<u16>>,
    pub names: Vec<String>,
    pub used: usize,
    pub level: Option<Level>,
    volume: Option<IAudioEndpointVolume>,
}

#[derive(Default)]
pub struct Sound {
    pub out: Way,
    pub mic: Way,
    pub apps: Vec<Noise>,
    volumes: Vec<(u32, ISimpleAudioVolume)>,
}

/// These objects may be used from any thread.
unsafe impl Send for Sound {}

unsafe fn text(p: PWSTR) -> Vec<u16> {
    unsafe {
        let mut v = p.as_wide().to_vec();
        CoTaskMemFree(Some(p.0.cast()));
        v.push(0);
        v
    }
}

fn way(all: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<Way> {
    unsafe {
        let mut w = Way::default();
        let used = all.GetDefaultAudioEndpoint(flow, eConsole).and_then(|d| Ok((text(d.GetId()?), d))).ok();
        let c = all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        for n in 0..c.GetCount()? {
            // One device that cannot be read (a virtual one going away) must not hide the others.
            let Ok(d) = c.Item(n) else { continue };
            let Ok(id) = d.GetId().map(|p| text(p)) else { continue };
            if used.as_ref().is_some_and(|u| u.0 == id) {
                w.used = w.ids.len();
            }
            w.names.push(audio::name_of(d.as_raw()));
            w.ids.push(id);
        }
        if let Some((_, d)) = used {
            match d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                Ok(v) => {
                    let at = v.GetMasterVolumeLevelScalar().unwrap_or(0.0);
                    w.level = Some(Level { at, mute: v.GetMute().is_ok_and(|m| m.as_bool()) });
                    w.volume = Some(v);
                }
                Err(e) => note!("son : volume de l'appareil par défaut illisible ({:#x})\r\n", e.code().0),
            }
        }
        Ok(w)
    }
}

/// Slow: away from the drawing thread.
pub fn read() -> Sound {
    let mut s = Sound::default();
    unsafe {
        let all = match CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) {
            Ok(a) => a,
            Err(e) => {
                note!("son : pas de liste des appareils ({:#x})\r\n", e.code().0);
                return s;
            }
        };
        // What fails is written down: the page then shows no device and nothing can be changed.
        let tell = |what: &str, r: Result<Way>| {
            r.unwrap_or_else(|e| {
                note!("son : {what} illisibles ({:#x})\r\n", e.code().0);
                Way::default()
            })
        };
        (s.out, s.mic) = (tell("sorties", way(&all, eRender)), tell("entrées", way(&all, eCapture)));
        if let Err(e) = apps(&all, &mut s) {
            note!("son : volumes des programmes illisibles ({:#x})\r\n", e.code().0);
        }
    }
    s
}

unsafe fn apps(all: &IMMDeviceEnumerator, s: &mut Sound) -> Result<()> {
    unsafe {
        let d = all.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let m: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
        let list = m.GetSessionEnumerator()?;
        // The bars of the Media page listen too, which makes us one of them.
        let us = windows_sys::Win32::System::Threading::GetCurrentProcessId();
        for n in 0..list.GetCount()? {
            let Ok(c) = list.GetSession(n).and_then(|c| c.cast::<IAudioSessionControl2>()) else { continue };
            let system = c.IsSystemSoundsSession().0 == 0;
            let state = c.GetState().unwrap_or(AudioSessionStateExpired);
            let pid = c.GetProcessId().unwrap_or(0);
            // Windows' own sounds are not an application, unless they are playing.
            if state == AudioSessionStateExpired || pid == us || system && state != AudioSessionStateActive || pid == 0 && !system || s.apps.iter().any(|a| a.id == pid) {
                continue;
            }
            let Ok(v) = c.cast::<ISimpleAudioVolume>() else { continue };
            let path = sys::path_of(pid);
            let name = if system { "System Sounds".into() } else { Some(crate::apps::described(&path, "")).filter(|d| !d.is_empty()).unwrap_or_else(|| stem(&path)) };
            let what = c.GetDisplayName().map_or(String::new(), |t| sys::narrow(&text(t)));
            s.apps.push(Noise {
                id: pid,
                name,
                // A name in a file, not words: "@%SystemRoot%\System32\AudioSrv.Dll,-202".
                what: if what.starts_with('@') { String::new() } else { what },
                level: Level { at: v.GetMasterVolume().unwrap_or(0.0), mute: v.GetMute().is_ok_and(|m| m.as_bool()) },
            });
            s.volumes.push((pid, v));
        }
        Ok(())
    }
}

fn stem(path: &str) -> String {
    let f = path.rsplit('\\').next().unwrap_or(path);
    let f = f.strip_suffix(".exe").unwrap_or(f);
    let mut c = f.chars();
    c.next().map_or(String::new(), |a| a.to_uppercase().chain(c).collect())
}

impl Sound {
    pub fn set_mic(&self, l: Option<f32>, mute: Option<bool>) {
        if let Some(v) = &self.mic.volume {
            unsafe {
                _ = l.map(|l| v.SetMasterVolumeLevelScalar(l, core::ptr::null()));
                _ = mute.map(|m| v.SetMute(m, core::ptr::null()));
            }
        }
    }

    pub fn set_app(&self, id: u32, l: Option<f32>, mute: Option<bool>) {
        if let Some((_, v)) = self.volumes.iter().find(|v| v.0 == id) {
            unsafe {
                _ = l.map(|l| v.SetMasterVolume(l, core::ptr::null()));
                _ = mute.map(|m| v.SetMute(m, core::ptr::null()));
            }
        }
    }
}

/// Makes a device the one used. Windows has no official way; this is what its own settings call.
pub fn choose(id: &[u16]) {
    const POLICY: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0x870AF99C_171D_4F9E_AF0D_E63DF40C2BC9);
    const IPOLICY: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0xF8679F50_850A_41CF_9C72_430F290290C8);
    unsafe {
        let mut p: Obj = null_mut();
        if windows_sys::Win32::System::Com::CoCreateInstance(&POLICY, null_mut(), windows_sys::Win32::System::Com::CLSCTX_ALL, &IPOLICY, &mut p) < 0 {
            return;
        }
        let set: unsafe extern "system" fn(Obj, *const u16, i32) -> i32 = transmute(slot(p, 13));
        // For everything, for music, for calls.
        for role in 0..3 {
            set(p, id.as_ptr(), role);
        }
        audio::release(p);
    }
}
