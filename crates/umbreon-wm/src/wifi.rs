//! Wi-Fi networks around, those the PC knows, and private networks (VPN).
use crate::sys::late;
use crate::{later, net, sys};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::mem::{size_of, zeroed};
use core::ptr::{null, null_mut};
use umbreon_ui::control::{Known, Station};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::NetworkManagement::Rras::*;
use windows_sys::Win32::NetworkManagement::WiFi::*;
use windows_sys::Win32::System::Services::*;
use windows_sys::core::{GUID, PCWSTR};

type Nothing = *const c_void;

fn adapter() -> Option<(HANDLE, GUID)> {
    static mut FOUND: Option<Option<GUID>> = None;
    let h = net::service()?;
    let g = unsafe {
        *(*(&raw mut FOUND)).get_or_insert_with(|| {
            let f = late!("wlanapi.dll", "WlanEnumInterfaces", unsafe extern "system" fn(HANDLE, Nothing, *mut *mut WLAN_INTERFACE_INFO_LIST) -> u32)?;
            let mut l = null_mut();
            if f(h, null(), &mut l) != 0 {
                return None;
            }
            let g = ((*l).dwNumberOfItems > 0).then(|| (*l).InterfaceInfo[0].InterfaceGuid);
            free(l.cast());
            g
        })
    };
    g.map(|g| (h, g))
}

/// The PC has Wi-Fi.
pub fn there() -> bool {
    adapter().is_some()
}

fn free(p: *mut c_void) {
    if let Some(f) = late!("wlanapi.dll", "WlanFreeMemory", unsafe extern "system" fn(*const c_void)) {
        unsafe { f(p) };
    }
}

fn radios(h: HANDLE, g: &GUID) -> Option<Vec<WLAN_PHY_RADIO_STATE>> {
    let f = late!("wlanapi.dll", "WlanQueryInterface", unsafe extern "system" fn(HANDLE, *const GUID, i32, Nothing, *mut u32, *mut *mut c_void, *mut i32) -> u32)?;
    unsafe {
        let (mut n, mut p) = (0, null_mut());
        if f(h, g, wlan_intf_opcode_radio_state, null(), &mut n, &mut p, null_mut()) != 0 {
            return None;
        }
        let s = &*p.cast::<WLAN_RADIO_STATE>();
        let v = s.PhyRadioState[..(s.dwNumberOfPhys as usize).min(64)].to_vec();
        free(p);
        Some(v)
    }
}

/// None: no Wi-Fi in this PC.
pub fn on() -> Option<bool> {
    let (h, g) = adapter()?;
    let v = radios(h, &g)?;
    Some(v.iter().any(|r| r.dot11SoftwareRadioState == dot11_radio_state_on && r.dot11HardwareRadioState != dot11_radio_state_off))
}

pub fn set(on: bool) {
    let Some((h, g)) = adapter() else { return };
    let Some(f) = late!("wlanapi.dll", "WlanSetInterface", unsafe extern "system" fn(HANDLE, *const GUID, i32, u32, Nothing, Nothing) -> u32) else { return };
    for mut r in radios(h, &g).unwrap_or_default() {
        r.dot11SoftwareRadioState = if on { dot11_radio_state_on } else { dot11_radio_state_off };
        unsafe { f(h, &g, wlan_intf_opcode_radio_state, size_of::<WLAN_PHY_RADIO_STATE>() as u32, (&raw const r).cast(), null()) };
    }
}

static mut TOLD: Option<fn(bool)> = None;

unsafe extern "system" fn news(d: *mut L2_NOTIFICATION_DATA, _: *mut c_void) {
    // Looked around (7, 8), connected (10, 11), left (21), other networks (26), order changed (12…).
    let code = unsafe { (*d).NotificationCode };
    if matches!(code, 7 | 8 | 10 | 11 | 21 | 26) {
        later::here(move || unsafe {
            if let Some(f) = TOLD {
                f(matches!(code, 7 | 8));
            }
        });
    }
}

/// `f` hears about changes, with true when a search ended. None: silence.
pub fn listen(f: Option<fn(bool)>) {
    let Some((h, _)) = adapter() else { return };
    let was = unsafe { core::mem::replace(&mut TOLD, f) };
    if was.is_some() == f.is_some() {
        return;
    }
    let source = if f.is_some() { WLAN_NOTIFICATION_SOURCE_ACM } else { WLAN_NOTIFICATION_SOURCE_NONE };
    type Hear = unsafe extern "system" fn(HANDLE, u32, i32, WLAN_NOTIFICATION_CALLBACK, Nothing, Nothing, *mut u32) -> u32;
    if let Some(r) = late!("wlanapi.dll", "WlanRegisterNotification", Hear) {
        unsafe { r(h, source, 1, f.map(|_| news as _), null(), null(), null_mut()) };
    }
}

/// Looks around. True: a search began.
pub fn scan() -> bool {
    let Some((h, g)) = adapter() else { return false };
    late!("wlanapi.dll", "WlanScan", unsafe extern "system" fn(HANDLE, *const GUID, Nothing, Nothing, Nothing) -> u32).is_some_and(|f| unsafe { f(h, &g, null(), null(), null()) == 0 })
}

/// Networks the PC knows, first to be tried first.
fn profiles(h: HANDLE, g: &GUID) -> Vec<String> {
    let Some(f) = late!("wlanapi.dll", "WlanGetProfileList", unsafe extern "system" fn(HANDLE, *const GUID, Nothing, *mut *mut WLAN_PROFILE_INFO_LIST) -> u32) else { return Vec::new() };
    unsafe {
        let mut l = null_mut();
        if f(h, g, null(), &mut l) != 0 {
            return Vec::new();
        }
        let v = core::slice::from_raw_parts((*l).ProfileInfo.as_ptr(), (*l).dwNumberOfItems as usize).iter().map(|p| sys::narrow(&p.strProfileName)).collect();
        free(l.cast());
        v
    }
}

/// Networks around, with how each is protected.
fn around(h: HANDLE, g: &GUID) -> Vec<(Station, i32)> {
    type List = unsafe extern "system" fn(HANDLE, *const GUID, u32, Nothing, *mut *mut WLAN_AVAILABLE_NETWORK_LIST) -> u32;
    let Some(f) = late!("wlanapi.dll", "WlanGetAvailableNetworkList", List) else { return Vec::new() };
    let known = profiles(h, g);
    let mut v: Vec<(Station, i32)> = Vec::new();
    unsafe {
        let mut l = null_mut();
        let e = f(h, g, 0, null(), &mut l);
        if e != 0 {
            // 5: Windows wants to be allowed to tell where the PC is.
            note!("liste des réseaux Wi-Fi refusée, code {e}\r\n");
            return v;
        }
        for n in core::slice::from_raw_parts((*l).Network.as_ptr(), (*l).dwNumberOfItems as usize) {
            let name = String::from_utf8_lossy(&n.dot11Ssid.ucSSID[..(n.dot11Ssid.uSSIDLength as usize).min(32)]).into_owned();
            if name.is_empty() {
                continue;
            }
            let profile = sys::narrow(&n.strProfileName);
            let place = known.iter().position(|k| *k == profile || *k == name).map(|p| (known.len() - 1 - p) as i32);
            let s = Station {
                strength: n.wlanSignalQuality.min(100) as u8,
                locked: n.bSecurityEnabled != 0,
                known: if n.dwFlags & 1 != 0 { Known::Used } else if place.is_some() { Known::Saved } else { Known::New },
                place,
                name,
            };
            match v.iter_mut().find(|o| o.0.name == s.name) {
                // The same network comes once for each way to join it.
                Some(o) => {
                    o.0.strength = o.0.strength.max(s.strength);
                    if s.known == Known::Used {
                        o.0.known = Known::Used;
                    }
                }
                None => v.push((s, n.dot11DefaultAuthAlgorithm)),
            }
        }
        free(l.cast());
    }
    v
}

/// The one used, those known, then the others, strongest first.
pub fn stations() -> Vec<Station> {
    let Some((h, g)) = adapter() else { return Vec::new() };
    let mut v: Vec<Station> = around(h, &g).into_iter().map(|s| s.0).collect();
    let rank = |s: &Station| (match s.known { Known::Used => 0, Known::Saved => 1, Known::New => 2 }, 100 - s.strength.min(100));
    v.sort_by_key(rank);
    v
}

pub fn leave() {
    if let (Some((h, g)), Some(f)) = (adapter(), late!("wlanapi.dll", "WlanDisconnect", unsafe extern "system" fn(HANDLE, *const GUID, Nothing) -> u32)) {
        unsafe { f(h, &g, null()) };
    }
}

pub fn forget(name: &str) {
    if let (Some((h, g)), Some(f)) = (adapter(), late!("wlanapi.dll", "WlanDeleteProfile", unsafe extern "system" fn(HANDLE, *const GUID, PCWSTR, Nothing) -> u32)) {
        unsafe { f(h, &g, sys::wide(name).as_ptr(), null()) };
    }
}

/// Tried before the others the higher it is.
pub fn place(name: &str, v: i32) {
    let Some((h, g)) = adapter() else { return };
    let last = profiles(h, &g).len() as i32 - 1;
    if let Some(f) = late!("wlanapi.dll", "WlanSetProfilePosition", unsafe extern "system" fn(HANDLE, *const GUID, PCWSTR, u32, Nothing) -> u32) {
        unsafe { f(h, &g, sys::wide(name).as_ptr(), (last - v).clamp(0, last.max(0)) as u32, null()) };
    }
}

fn escaped(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// Connects. With a password: it is a new network, or the old one was wrong.
pub fn join(name: &str, password: Option<&str>) {
    let Some((h, g)) = adapter() else { return };
    let known = profiles(h, &g).iter().any(|p| p == name);
    if password.is_some() || !known {
        let auth = around(h, &g).into_iter().find(|s| s.0.name == name).map_or(DOT11_AUTH_ALGO_RSNA_PSK, |s| s.1);
        let how = match (password, auth) {
            (None, DOT11_AUTH_ALGO_OWE) => "<authEncryption><authentication>OWE</authentication><encryption>AES</encryption><useOneX>false</useOneX></authEncryption>".into(),
            (None, _) => "<authEncryption><authentication>open</authentication><encryption>none</encryption><useOneX>false</useOneX></authEncryption>".into(),
            (Some(p), a) => {
                let a = match a {
                    DOT11_AUTH_ALGO_WPA3_SAE => "WPA3SAE",
                    DOT11_AUTH_ALGO_WPA_PSK => "WPAPSK",
                    _ => "WPA2PSK",
                };
                format!(
                    "<authEncryption><authentication>{a}</authentication><encryption>AES</encryption><useOneX>false</useOneX></authEncryption>\
                     <sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>",
                    escaped(p)
                )
            }
        };
        let n = escaped(name);
        let xml = format!(
            "<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{n}</name>\
             <SSIDConfig><SSID><name>{n}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>auto</connectionMode>\
             <MSM><security>{how}</security></MSM></WLANProfile>"
        );
        type Save = unsafe extern "system" fn(HANDLE, *const GUID, u32, PCWSTR, PCWSTR, i32, Nothing, *mut u32) -> u32;
        let Some(f) = late!("wlanapi.dll", "WlanSetProfile", Save) else { return };
        let mut why = 0;
        let e = unsafe { f(h, &g, 0, sys::wide(&xml).as_ptr(), null(), 1, null(), &mut why) };
        if e != 0 {
            note!("réseau Wi-Fi refusé par Windows, code {e}, raison {why:#x}\r\n");
            return;
        }
    }
    let p = sys::wide(name);
    let mut c: WLAN_CONNECTION_PARAMETERS = unsafe { zeroed() };
    (c.wlanConnectionMode, c.strProfile, c.dot11BssType) = (wlan_connection_mode_profile, p.as_ptr(), dot11_BSS_type_infrastructure);
    if let Some(f) = late!("wlanapi.dll", "WlanConnect", unsafe extern "system" fn(HANDLE, *const GUID, *const WLAN_CONNECTION_PARAMETERS, Nothing) -> u32) {
        unsafe { f(h, &g, &c, null()) };
    }
}

// ---- private networks ----

/// WireGuard keeps each tunnel in a file, and runs it as a service of this name.
const TUNNEL: &str = "WireGuardTunnel$";
const FOLDER: &str = "C:\\Program Files\\WireGuard";

fn tunnels() -> Vec<String> {
    use windows_sys::Win32::Storage::FileSystem::*;
    let mut v = Vec::new();
    unsafe {
        let mut d: WIN32_FIND_DATAW = zeroed();
        let f = FindFirstFileW(sys::wide(&format!("{FOLDER}\\Data\\Configurations\\*.conf.dpapi")).as_ptr(), &mut d);
        if f == INVALID_HANDLE_VALUE {
            return v;
        }
        loop {
            v.push(sys::narrow(&d.cFileName).trim_end_matches(".conf.dpapi").into());
            if FindNextFileW(f, &mut d) == 0 {
                break;
            }
        }
        FindClose(f);
    }
    v
}

/// One of WireGuard's.
pub fn is_tunnel(name: &str) -> bool {
    tunnels().iter().any(|t| t == name)
}

fn runs(service: &str) -> bool {
    unsafe {
        let m = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        let s = OpenServiceW(m, sys::wide(service).as_ptr(), SERVICE_QUERY_STATUS);
        let mut t: SERVICE_STATUS = zeroed();
        let ok = !s.is_null() && QueryServiceStatus(s, &mut t) != 0 && matches!(t.dwCurrentState, SERVICE_RUNNING | SERVICE_START_PENDING);
        CloseServiceHandle(s);
        CloseServiceHandle(m);
        ok
    }
}

/// Those of Windows' settings, connected ones with their handle.
fn dialed() -> Vec<(String, HRASCONN)> {
    let Some(f) = late!("rasapi32.dll", "RasEnumConnectionsW", unsafe extern "system" fn(*mut RASCONNW, *mut u32, *mut u32) -> u32) else { return Vec::new() };
    unsafe {
        let mut b: Vec<RASCONNW> = alloc::vec![zeroed(); 16];
        b[0].dwSize = size_of::<RASCONNW>() as u32;
        let (mut size, mut n) = ((16 * size_of::<RASCONNW>()) as u32, 0);
        if f(b.as_mut_ptr(), &mut size, &mut n) != 0 {
            return Vec::new();
        }
        b[..(n as usize).min(16)].iter().map(|c| (sys::narrow(&{ c.szEntryName }), c.hrasconn)).collect()
    }
}

fn entries() -> Vec<String> {
    let Some(f) = late!("rasapi32.dll", "RasEnumEntriesW", unsafe extern "system" fn(PCWSTR, PCWSTR, *mut RASENTRYNAMEW, *mut u32, *mut u32) -> u32) else { return Vec::new() };
    unsafe {
        let mut b: Vec<RASENTRYNAMEW> = alloc::vec![zeroed(); 32];
        b[0].dwSize = size_of::<RASENTRYNAMEW>() as u32;
        let (mut size, mut n) = ((32 * size_of::<RASENTRYNAMEW>()) as u32, 0);
        if f(null(), null(), b.as_mut_ptr(), &mut size, &mut n) != 0 {
            return Vec::new();
        }
        b[..(n as usize).min(32)].iter().map(|e| sys::narrow(&e.szEntryName)).collect()
    }
}

/// Names, and whether each is on. Slow.
pub fn vpns() -> Vec<(String, bool)> {
    let on = dialed();
    let mut v: Vec<(String, bool)> = entries().into_iter().map(|n| (on.iter().any(|o| o.0 == n), n)).map(|(o, n)| (n, o)).collect();
    v.extend(tunnels().into_iter().map(|n| {
        let on = runs(&format!("{TUNNEL}{n}"));
        (n, on)
    }));
    v
}

/// Slow.
pub fn vpn(name: &str, on: bool) {
    if is_tunnel(name) {
        sys::wait_for(&if on {
            format!("\"{FOLDER}\\wireguard.exe\" /installtunnelservice \"{FOLDER}\\Data\\Configurations\\{name}.conf.dpapi\"")
        } else {
            format!("\"{FOLDER}\\wireguard.exe\" /uninstalltunnelservice \"{name}\"")
        });
    } else if on {
        // With the name and password that Windows keeps for it.
        sys::wait_for(&format!("rasdial.exe \"{name}\""));
    } else if let Some((_, c)) = dialed().into_iter().find(|c| c.0 == name)
        && let Some(f) = late!("rasapi32.dll", "RasHangUpW", unsafe extern "system" fn(HRASCONN) -> u32)
    {
        unsafe { f(c) };
    }
}
