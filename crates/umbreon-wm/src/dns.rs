//! Names asked to Cloudflare instead of the box, for the sites it hides. As the user's own switch on Linux: every Wi-Fi and
//! cable connection, IPv4 and IPv6, until the next restart of the PC.
//!
//! Windows would keep the change for ever. What was there before is kept in the registry, where only an administrator writes,
//! with a mark that Windows itself forgets when it restarts: without that mark, the first Umbreon puts everything back.
use crate::sys::{self, narrow, wide};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::zeroed;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::core::GUID;
use windows_sys::w;

const SERVERS: [&str; 2] = ["1.1.1.1,1.0.0.1", "2606:4700:4700::1111,2606:4700:4700::1001"];
const KEPT: *const u16 = w!("Software\\Umbreon\\DNS");
const MARK: *const u16 = w!("Software\\Umbreon\\DNS\\Until restart");

struct Card {
    guid: GUID,
    /// Asks 1.1.1.1 already.
    there: bool,
}

/// Wi-Fi and cable connections that work. Not the made-up ones of virtual machines and private networks.
fn cards() -> Vec<Card> {
    let mut out = Vec::new();
    unsafe {
        let mut size = 16 << 10;
        let mut b: Vec<u64> = Vec::new();
        let mut e = ERROR_BUFFER_OVERFLOW;
        for _ in 0..3 {
            b.resize(size as usize / 8 + 1, 0);
            e = GetAdaptersAddresses(AF_UNSPEC as u32, GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST, null(), b.as_mut_ptr().cast(), &mut size);
            if e != ERROR_BUFFER_OVERFLOW {
                break;
            }
        }
        if e != NO_ERROR {
            return out;
        }
        let mut a = b.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while !a.is_null() {
            let c = &*a;
            a = c.Next;
            let mut row: MIB_IF_ROW2 = zeroed();
            row.InterfaceLuid = c.Luid;
            // The first of these marks says that it is a real one.
            let real = GetIfEntry2(&mut row) == NO_ERROR && row.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
            if c.OperStatus != IfOperStatusUp || !matches!(c.IfType, IF_TYPE_ETHERNET_CSMACD | IF_TYPE_IEEE80211) || !real {
                continue;
            }
            let (mut there, mut d) = (false, c.FirstDnsServerAddress);
            while !d.is_null() {
                let s = (*d).Address.lpSockaddr;
                if (*s).sa_family == AF_INET {
                    there |= (*s.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr.to_ne_bytes() == [1, 1, 1, 1];
                }
                d = (*d).Next;
            }
            out.push(Card { guid: row.InterfaceGuid, there });
        }
    }
    out
}

/// Slow: a few milliseconds.
pub fn state() -> bool {
    let c = cards();
    !c.is_empty() && c.iter().all(|c| c.there)
}

fn flags(six: usize) -> u64 {
    (DNS_SETTING_NAMESERVER | if six == 1 { DNS_SETTING_IPV6 } else { 0 }) as u64
}

/// What the user wrote there by hand, else nothing: the box says it.
fn before(g: GUID, six: usize) -> String {
    unsafe {
        let mut s = DNS_INTERFACE_SETTINGS { Version: DNS_INTERFACE_SETTINGS_VERSION1, Flags: flags(six), ..zeroed() };
        if GetInterfaceDnsSettings(g, &mut s) != NO_ERROR || s.NameServer.is_null() {
            return String::new();
        }
        let n = (0..1000).take_while(|i| *s.NameServer.add(*i) != 0).count();
        let t = narrow(core::slice::from_raw_parts(s.NameServer, n));
        FreeInterfaceDnsSettings(&mut s);
        t
    }
}

fn set(g: GUID, six: usize, servers: &str) -> u32 {
    let mut t = wide(servers);
    let s = DNS_INTERFACE_SETTINGS { Version: DNS_INTERFACE_SETTINGS_VERSION1, Flags: flags(six), NameServer: t.as_mut_ptr(), ..unsafe { zeroed() } };
    unsafe { SetInterfaceDnsSettings(g, &s) }
}

/// "4 " or "6 ", then the 32 digits of the connection.
fn name(g: &GUID, six: usize) -> String {
    let d = g.data4.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!("{} {:08x}{:04x}{:04x}{d}", [4, 6][six], g.data1, g.data2, g.data3)
}

fn named(s: &str) -> Option<(GUID, usize)> {
    let (v, d) = s.split_once(' ')?;
    let n = |a: usize, b: usize| u64::from_str_radix(d.get(a..b)?, 16).ok();
    let mut data4 = [0; 8];
    for (i, b) in data4.iter_mut().enumerate() {
        *b = n(16 + 2 * i, 18 + 2 * i)? as u8;
    }
    Some((GUID { data1: n(0, 8)? as u32, data2: n(8, 12)? as u16, data3: n(12, 16)? as u16, data4 }, (v == "6") as usize))
}

/// To or from Cloudflare. What to tell the user. Slow.
pub fn switch(on: bool) -> Result<&'static str, String> {
    if !on {
        restore();
        // Set by hand, or by something else: back to what the box says.
        for c in cards().iter().filter(|c| c.there) {
            (0..2).for_each(|six| _ = set(c.guid, six, ""));
        }
        forget_names();
        return if state() { Err("Impossible de rétablir le DNS de la box.".into()) } else { Ok("DNS de la box rétabli.") };
    }
    let all = cards();
    if all.is_empty() {
        return Err("Aucune connexion réseau active.".into());
    }
    for c in all.iter().filter(|c| !c.there) {
        for (six, servers) in SERVERS.iter().enumerate() {
            keep(&name(&c.guid, six), &before(c.guid, six));
            let e = set(c.guid, six, servers);
            // A connection may do without IPv6.
            if e != NO_ERROR && six == 0 {
                restore();
                return Err(if e == ERROR_ACCESS_DENIED { "Umbreon doit être administrateur pour changer le DNS.".into() } else { format!("Windows refuse de changer le DNS (code {e}).") });
            }
        }
    }
    forget_names();
    Ok("DNS Cloudflare actif : les sites bloqués par la box passent. Recharge la page (jusqu'à 1 min). Jusqu'au prochain redémarrage.")
}

/// Answers already received are asked again.
fn forget_names() {
    if let Some(f) = sys::late!("dnsapi.dll", "DnsFlushResolverCache", unsafe extern "system" fn() -> i32) {
        unsafe { f() };
    }
}

fn keep(name: &str, value: &str) {
    unsafe {
        let (mut k, mut m) = (null_mut(), null_mut());
        if RegCreateKeyExW(HKEY_LOCAL_MACHINE, KEPT, 0, null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, null(), &mut k, null_mut()) != 0 {
            return;
        }
        let v = wide(value);
        RegSetValueExW(k, wide(name).as_ptr(), 0, REG_SZ, v.as_ptr().cast(), v.len() as u32 * 2);
        RegCloseKey(k);
        if RegCreateKeyExW(HKEY_LOCAL_MACHINE, MARK, 0, null(), REG_OPTION_VOLATILE, KEY_SET_VALUE, null(), &mut m, null_mut()) == 0 {
            RegCloseKey(m);
        }
    }
}

/// Puts back what was kept, if anything.
pub fn restore() {
    unsafe {
        let mut k = null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, KEPT, 0, KEY_READ, &mut k) != 0 {
            return;
        }
        for i in 0.. {
            let (mut n, mut v) = ([0u16; 80], [0u16; 1000]);
            let (mut a, mut b) = (80, 2000);
            if RegEnumValueW(k, i, n.as_mut_ptr(), &mut a, null(), null_mut(), v.as_mut_ptr().cast(), &mut b) != 0 {
                break;
            }
            if let Some((g, six)) = named(&narrow(&n[..a as usize])) {
                set(g, six, narrow(&v[..b as usize / 2]).trim_end_matches('\0'));
            }
        }
        RegCloseKey(k);
        RegDeleteTreeW(HKEY_LOCAL_MACHINE, KEPT);
    }
}

/// The PC was restarted since: the switch is off again.
pub fn after_restart() {
    unsafe {
        let mut k = null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, KEPT, 0, KEY_READ, &mut k) != 0 {
            return;
        }
        RegCloseKey(k);
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, MARK, 0, KEY_READ, &mut k) == 0 {
            RegCloseKey(k);
            return;
        }
    }
    restore();
    note!("DNS : celui de la box est revenu avec le redémarrage\r\n");
}
