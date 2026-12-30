//! Win+N: the private network on or off, as the user's own script on Linux. One: it is switched. Several: the launcher asks which.
//! Turning one on turns the others off.
use crate::{inbox, later, panel, wifi};
use alloc::format;
use alloc::string::String;
use core::ptr::{null, null_mut};
use umbreon_ui::icons;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::Networking::WinSock::AF_INET;
use windows_sys::Win32::System::Threading::Sleep;

pub fn switch(out: usize) {
    later::run(wifi::vpns, move |all| match all.as_slice() {
        [] => inbox::own("VPN", "No VPN profile", icons::SHIELD_LOCK, &[], None, |_| {}),
        [(name, on)] => set(name.clone(), !on),
        _ => panel::command(&format!("{out} panel-open launcher /vpn")),
    });
}

enum Done {
    Off,
    On,
    /// It is on, but nobody answers.
    Mute,
    Failed,
}

pub fn set(name: String, on: bool) {
    let (n, wireguard) = (name.clone(), wifi::is_tunnel(&name));
    later::run(
        move || {
            if on {
                wifi::vpns().iter().filter(|v| v.1 && v.0 != n).for_each(|v| wifi::vpn(&v.0, false));
            }
            wifi::vpn(&n, on);
            // A service takes a moment to say what it does.
            let is = || (0..20).any(|_| wifi::vpns().iter().any(|v| v.0 == n && v.1 == on) || { unsafe { Sleep(150) }; false });
            match (is(), on) {
                (false, _) => Done::Failed,
                (true, false) => Done::Off,
                (true, true) if wireguard && !answers(&n) => Done::Mute,
                (true, true) => Done::On,
            }
        },
        move |d| match d {
            Done::Off => inbox::own("VPN disconnected", &name, icons::SHIELD_LOCK, &[], None, |_| {}),
            Done::On => inbox::own("VPN connected", &name, icons::SHIELD_LOCK, &[], None, |_| {}),
            Done::Mute => inbox::own_urgent("VPN on, but the server does not answer", &name),
            Done::Failed => inbox::own_urgent("VPN failed", &name),
        },
    );
}

/// WireGuard is on even when nobody is at the other end: something is sent there, and anything that comes back will do.
fn answers(name: &str) -> bool {
    unsafe {
        let ping = IcmpCreateFile();
        let mut heard = false;
        for _ in 0..4 {
            if let Some(row) = adapter(name) {
                heard = row.InOctets > 0;
                if heard {
                    break;
                }
                if let Some(mut a) = address(row.InterfaceIndex) {
                    // Its server, by habit, is the first of the network.
                    a[3] = 1;
                    let (ask, mut back) = ([0u8; 8], [0u64; 16]);
                    IcmpSendEcho(ping, u32::from_ne_bytes(a), ask.as_ptr().cast(), 8, null(), back.as_mut_ptr().cast(), 128, 1000);
                    continue;
                }
            }
            Sleep(500);
        }
        IcmpCloseHandle(ping);
        heard || adapter(name).is_some_and(|r| r.InOctets > 0)
    }
}

/// The connection WireGuard makes has the name of the tunnel.
unsafe fn adapter(name: &str) -> Option<MIB_IF_ROW2> {
    unsafe {
        let mut t: *mut MIB_IF_TABLE2 = null_mut();
        if GetIfTable2(&mut t) != NO_ERROR {
            return None;
        }
        let rows = core::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        let r = rows.iter().find(|r| crate::sys::narrow(&r.Alias) == name).copied();
        FreeMibTable(t.cast());
        r
    }
}

unsafe fn address(index: u32) -> Option<[u8; 4]> {
    unsafe {
        let mut t: *mut MIB_UNICASTIPADDRESS_TABLE = null_mut();
        if GetUnicastIpAddressTable(AF_INET, &mut t) != NO_ERROR {
            return None;
        }
        let rows = core::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        let a = rows.iter().find(|r| r.InterfaceIndex == index).map(|r| r.Address.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes());
        FreeMibTable(t.cast());
        a
    }
}
