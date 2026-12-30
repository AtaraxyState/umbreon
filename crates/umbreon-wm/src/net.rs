//! The connection that leads to the Internet: which it is, its name, how strong, how fast. Asked when Windows says that
//! something changed or when it is on screen, never in between.
use crate::audio::{Obj, release, slot};
use crate::sys;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::mem::{transmute, zeroed};
use core::ptr::{null, null_mut};
use umbreon_ui::bar::Net;
use umbreon_win::clock::micros;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::Networking::WinSock::*;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::core::GUID;
use windows_sys::{s, w};

#[derive(Clone, PartialEq, Debug)]
pub struct Link {
    pub kind: Net,
    /// The Wi-Fi network's, else the adapter's.
    pub name: String,
    pub adapter: String,
    pub ip: String,
    pub band: &'static str,
    pub(crate) index: u32,
}

/// Which connection leads out. No packet is sent, Windows only looks at its routes.
pub fn read() -> Link {
    let mut l = Link { kind: Net::Off, name: String::new(), adapter: String::new(), ip: String::new(), band: "", index: 0 };
    unsafe {
        let mut row: MIB_IF_ROW2 = zeroed();
        if GetBestInterface(0x0101_0101, &mut row.InterfaceIndex) != 0 || GetIfEntry2(&mut row) != NO_ERROR {
            return l;
        }
        (l.index, l.adapter, l.ip) = (row.InterfaceIndex, sys::narrow(&row.Alias), address(row.InterfaceIndex));
        if row.Type != IF_TYPE_IEEE80211 {
            (l.kind, l.name) = (Net::Cable, l.adapter.clone());
            return l;
        }
        let w = wifi(&row.InterfaceGuid);
        l.kind = Net::Wifi(w.signal);
        l.band = w.band;
        // Windows tells the name only to programs that may know where the PC is. What it calls the network is the same.
        l.name = if w.name.is_empty() { known_as(&row.InterfaceGuid).unwrap_or(l.adapter.clone()) } else { w.name };
    }
    l
}

fn address(index: u32) -> String {
    unsafe {
        let mut t: *mut MIB_UNICASTIPADDRESS_TABLE = null_mut();
        if GetUnicastIpAddressTable(AF_INET, &mut t) != NO_ERROR {
            return String::new();
        }
        let rows = core::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        let a = rows.iter().find(|r| r.InterfaceIndex == index).map(|r| r.Address.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes());
        FreeMibTable(t.cast());
        a.map_or(String::new(), |b| format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]))
    }
}

struct Wifi {
    name: String,
    signal: u8,
    band: &'static str,
}

/// The Wi-Fi service. Loaded only where there is Wi-Fi.
struct Wlan {
    handle: HANDLE,
    query: unsafe extern "system" fn(HANDLE, *const GUID, u32, *const c_void, *mut u32, *mut *mut u8, *mut u32) -> u32,
    free: unsafe extern "system" fn(*mut u8),
}

static mut WLAN: Option<Option<Wlan>> = None;

/// The connection to that service, None without it.
pub fn service() -> Option<HANDLE> {
    wlan().map(|w| w.handle)
}

fn wlan() -> Option<&'static Wlan> {
    unsafe {
        (*(&raw mut WLAN))
            .get_or_insert_with(|| {
                let d = LoadLibraryExW(w!("wlanapi.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                let open: unsafe extern "system" fn(u32, *const c_void, *mut u32, *mut HANDLE) -> u32 = transmute(GetProcAddress(d, s!("WlanOpenHandle"))?);
                let (mut version, mut handle) = (0, null_mut());
                if open(2, null(), &mut version, &mut handle) != 0 {
                    return None;
                }
                Some(Wlan { handle, query: transmute(GetProcAddress(d, s!("WlanQueryInterface"))?), free: transmute(GetProcAddress(d, s!("WlanFreeMemory"))?) })
            })
            .as_ref()
    }
}

fn wifi(adapter: &GUID) -> Wifi {
    let mut r = Wifi { name: String::new(), signal: 100, band: "" };
    let Some(w) = wlan() else { return r };
    let ask = |what: u32, at_least: u32| unsafe {
        let (mut n, mut p) = (0, null_mut());
        let e = (w.query)(w.handle, adapter, what, null(), &mut n, &mut p, null_mut());
        if e != 0 || p.is_null() || n < at_least {
            return Err(e);
        }
        let v = core::slice::from_raw_parts(p, n as usize).to_vec();
        (w.free)(p);
        Ok(v)
    };
    let int = |v: &[u8], o: usize| u32::from_le_bytes([v[o], v[o + 1], v[o + 2], v[o + 3]]);
    // WLAN_CONNECTION_ATTRIBUTES: the name's length at 520, the name after it, the quality at 576.
    match ask(7, 580) {
        Ok(v) => {
            r.name = String::from_utf8_lossy(&v[524..524 + (int(&v, 520) as usize).min(32)]).into_owned();
            r.signal = int(&v, 576).min(100) as u8;
        }
        // Not allowed. The strength in dBm still comes: -50 and above is full, -100 nothing.
        Err(_) => {
            if let Ok(v) = ask(0x1000_0102, 4) {
                r.signal = ((int(&v, 0) as i32 + 100) * 2).clamp(0, 100) as u8;
            }
        }
    }
    if let Ok(v) = ask(8, 4) {
        r.band = if int(&v, 0) <= 14 { "2.4 GHz" } else { "5 GHz" };
    }
    r
}

const LISTS: GUID = GUID::from_u128(0xDCB00C01_570F_4A9B_8D69_199FDBA5723B);
const ILISTS: GUID = GUID::from_u128(0xDCB00000_570F_4A9B_8D69_199FDBA5723B);

/// What Windows calls the network this adapter is on.
fn known_as(adapter: &GUID) -> Option<String> {
    type Get = unsafe extern "system" fn(Obj, *mut Obj) -> i32;
    unsafe {
        let (mut list, mut each) = (null_mut(), null_mut());
        CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
        if CoCreateInstance(&LISTS, null_mut(), CLSCTX_ALL, &ILISTS, &mut list) < 0 {
            return None;
        }
        let ok = transmute::<_, Get>(slot(list, 9))(list, &mut each) >= 0;
        release(list);
        if !ok || each.is_null() {
            return None;
        }
        let next: unsafe extern "system" fn(Obj, u32, *mut Obj, *mut u32) -> i32 = transmute(slot(each, 8));
        let (mut c, mut n, mut name) = (null_mut(), 0, None);
        while next(each, 1, &mut c, &mut n) == 0 && n == 1 {
            let mut g: GUID = zeroed();
            transmute::<_, unsafe extern "system" fn(Obj, *mut GUID) -> i32>(slot(c, 12))(c, &mut g);
            let mut net = null_mut();
            if (g.data1, g.data2, g.data3, g.data4) == (adapter.data1, adapter.data2, adapter.data3, adapter.data4)
                && transmute::<_, Get>(slot(c, 7))(c, &mut net) >= 0
                && !net.is_null()
            {
                let mut s: *mut u16 = null_mut();
                if transmute::<_, unsafe extern "system" fn(Obj, *mut *mut u16) -> i32>(slot(net, 7))(net, &mut s) >= 0 && !s.is_null() {
                    let n = *s.cast::<u32>().sub(1) as usize / 2;
                    name = Some(sys::narrow(core::slice::from_raw_parts(s, n)));
                    SysFreeString(s);
                }
                release(net);
            }
            release(c);
        }
        release(each);
        name.filter(|n| !n.is_empty())
    }
}

/// Bytes in and out so far, and when that was.
static mut COUNTED: (u32, u64, u64, i64) = (0, 0, 0, 0);

/// Bytes a second in and out since the last call, None the first time.
pub fn speed(l: &Link) -> Option<(f64, f64)> {
    unsafe {
        let mut row: MIB_IF_ROW2 = zeroed();
        row.InterfaceIndex = l.index;
        if l.index == 0 || GetIfEntry2(&mut row) != NO_ERROR {
            return None;
        }
        let (was, now) = (COUNTED, (l.index, row.InOctets, row.OutOctets, micros()));
        COUNTED = now;
        let s = (now.3 - was.3) as f64 / 1e6;
        // Older than that, it says nothing about now.
        if was.0 != now.0 || !(0.2..5.0).contains(&s) {
            return None;
        }
        Some((now.1.saturating_sub(was.1) as f64 / s, now.2.saturating_sub(was.2) as f64 / s))
    }
}

/// "202.9 kB/s"
pub fn per_second(v: f64) -> String {
    let (mut v, mut unit) = (v, 0);
    while v >= 1000.0 && unit < 3 {
        (v, unit) = (v / 1000.0, unit + 1);
    }
    let name = ["B/s", "kB/s", "MB/s", "GB/s"][unit];
    if unit == 0 { format!("{v:.0} {name}") } else { format!("{v:.1} {name}") }
}

pub fn rows(l: &Link) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    let mut add = |k: &str, t: String| {
        if !t.is_empty() {
            v.push((k.into(), t));
        }
    };
    match l.kind {
        Net::Off => {
            add("Network", "Not connected".into());
            return v;
        }
        Net::Cable => add("Network", "Wired".into()),
        Net::Wifi(n) => {
            add("Network", l.name.clone());
            add("Signal", format!("{n}%"));
            add("Band", l.band.into());
        }
    }
    add("Interface", l.adapter.clone());
    add("IP", l.ip.clone());
    let (down, up) = speed(l).unwrap_or((0.0, 0.0));
    add("Download", per_second(down));
    add("Upload", per_second(up));
    v
}
