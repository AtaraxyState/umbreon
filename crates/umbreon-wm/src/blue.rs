//! Bluetooth: the radio, the devices the PC knows and those around, pairing. Windows tells what comes and goes while the page
//! is shown.
use crate::later::{self, Lock};
use crate::names::names;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::size_of;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, Ordering::*};
use umbreon_ui::control::{Gadget, Known, Pairing};
use umbreon_ui::icons;
use windows::Devices::Enumeration::*;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Foundation::{Deferral, IPropertyValue, TypedEventHandler};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::IKsControl;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::core::*;
use windows_sys::Win32::Devices::Bluetooth::*;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::IO::DeviceIoControl;

const ADDRESS: &str = "System.Devices.Aep.DeviceAddress";
const CONNECTED: &str = "System.Devices.Aep.IsConnected";
const PAIRED: &str = "System.Devices.Aep.IsPaired";
const SIGNAL: &str = "System.Devices.Aep.SignalStrength";
const CONTAINER: &str = "System.Devices.Aep.ContainerId";
const MAJOR: &str = "System.Devices.Aep.Bluetooth.Cod.Major";
const MINOR: &str = "System.Devices.Aep.Bluetooth.Cod.Minor";
const LOOKS: &str = "System.Devices.Aep.Bluetooth.Le.Appearance";
const BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";

/// Classic Bluetooth, and low energy.
const BOTH: &str = "System.Devices.Aep.ProtocolId:=\"{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}\" OR System.Devices.Aep.ProtocolId:=\"{bb7bb05e-5972-42b5-94fc-76eaa7084d49}\"";

/// Devices by Windows' name for them.
static FOUND: Lock<BTreeMap<String, DeviceInformation>> = Lock::new(BTreeMap::new());
/// The device that waits for a yes or a no.
static ASKED: Lock<Option<(DevicePairingRequestedEventArgs, Deferral)>> = Lock::new(None);
static BUSY: Lock<Vec<u64>> = Lock::new(Vec::new());
static TELLING: AtomicBool = AtomicBool::new(false);
static mut WATCHER: Option<DeviceWatcher> = None;
static mut TOLD: Option<fn(News)> = None;

pub enum News {
    /// The list is not the same any more.
    Devices,
    /// The search ended.
    Found,
    /// Someone must compare a code. None: no longer.
    Ask(Option<Pairing>),
}

fn tell(n: News) {
    later::here(move || unsafe {
        if let Some(f) = TOLD {
            f(n);
        }
    });
}

/// Many things change at once: one look is enough for all.
fn changed() {
    if !TELLING.swap(true, AcqRel) {
        later::here(|| unsafe {
            TELLING.store(false, Release);
            if let Some(f) = TOLD {
                f(News::Devices);
            }
        });
    }
}

// ---- the radio ----

fn radio() -> Option<Radio> {
    Radio::GetRadiosAsync().ok()?.join().ok()?.into_iter().find(|r| r.Kind() == Ok(RadioKind::Bluetooth))
}

/// None: no Bluetooth in this PC. Slow.
pub fn on() -> Option<bool> {
    radio()?.State().ok().map(|s| s == RadioState::On)
}

/// Slow.
pub fn set(on: bool) -> Option<bool> {
    let r = radio()?;
    _ = Radio::RequestAccessAsync().and_then(|a| a.join());
    _ = r.SetStateAsync(if on { RadioState::On } else { RadioState::Off }).and_then(|a| a.join());
    r.State().ok().map(|s| s == RadioState::On)
}

pub fn discoverable() -> bool {
    crate::sys::late!("bluetoothapis.dll", "BluetoothIsDiscoverable", unsafe extern "system" fn(HANDLE) -> i32).is_some_and(|f| unsafe { f(null_mut()) } != 0)
}

pub fn be_discoverable(on: bool) {
    unsafe {
        BluetoothEnableIncomingConnections(null_mut(), 1);
        BluetoothEnableDiscovery(null_mut(), on as i32);
    }
}

// ---- devices ----

fn property(d: &DeviceInformation, name: &str) -> Option<IPropertyValue> {
    d.Properties().ok()?.Lookup(&HSTRING::from(name)).ok()?.cast().ok()
}

fn flag(d: &DeviceInformation, name: &str) -> bool {
    property(d, name).and_then(|v| v.GetBoolean().ok()).unwrap_or(false)
}

fn number(d: &DeviceInformation, name: &str) -> Option<u32> {
    property(d, name)?.GetUInt32().ok()
}

fn address(d: &DeviceInformation) -> String {
    property(d, ADDRESS).and_then(|v| v.GetString().ok()).map_or(String::new(), |s| s.to_string_lossy().to_ascii_uppercase())
}

fn number_of(address: &str) -> u64 {
    address.split(':').fold(0, |n, p| n << 8 | u64::from_str_radix(p, 16).unwrap_or(0))
}

/// What it looks like, from what it says it is.
fn picture(d: &DeviceInformation) -> char {
    let (major, minor) = (number(d, MAJOR).unwrap_or(0), number(d, MINOR).unwrap_or(0));
    // Low energy devices have another table: kind << 6 | which.
    match number(d, LOOKS).map(|v| (v >> 6, v & 63)) {
        Some((15, 1)) => return icons::BLUETOOTH_DEVICE_KEYBOARD,
        Some((15, 2)) => return icons::BLUETOOTH_DEVICE_MOUSE,
        Some((15, 3 | 4)) => return icons::BLUETOOTH_DEVICE_GAMEPAD,
        Some((1, _)) => return icons::BLUETOOTH_DEVICE_PHONE,
        Some((3, _)) => return icons::BLUETOOTH_DEVICE_WATCH,
        Some((37, 1)) => return icons::BLUETOOTH_DEVICE_EARBUDS,
        Some((37, _)) => return icons::BLUETOOTH_DEVICE_HEADPHONES,
        _ => {}
    }
    match (major, minor) {
        (2, _) => icons::BLUETOOTH_DEVICE_PHONE,
        (4, 1 | 2) => icons::BLUETOOTH_DEVICE_HEADSET,
        (4, 4) => icons::BLUETOOTH_DEVICE_MICROPHONE,
        (4, 5 | 7) => icons::BLUETOOTH_DEVICE_SPEAKER,
        (4, 6) => icons::BLUETOOTH_DEVICE_HEADPHONES,
        (4, 11..=16) => icons::BLUETOOTH_DEVICE_TV,
        (5, 1 | 2) => icons::BLUETOOTH_DEVICE_GAMEPAD,
        (5, m) if m & 0x10 != 0 => icons::BLUETOOTH_DEVICE_KEYBOARD,
        (5, m) if m & 0x20 != 0 => icons::BLUETOOTH_DEVICE_MOUSE,
        (7, 1) => icons::BLUETOOTH_DEVICE_WATCH,
        _ => icons::BLUETOOTH_DEVICE_GENERIC,
    }
}

/// How full its battery is. Windows keeps that on another object of the same device.
fn battery(d: &DeviceInformation) -> Option<u8> {
    let c = property(d, CONTAINER)?.GetGuid().ok()?;
    let filter = HSTRING::from(format!("System.Devices.ContainerId:=\"{{{c:?}}}\""));
    let what = names(&[BATTERY]);
    let all = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&filter, &what, DeviceInformationKind::Device).ok()?.join().ok()?;
    all.into_iter().find_map(|d| property(&d, BATTERY)?.GetUInt8().ok()).filter(|v| *v <= 100)
}

/// Connected, known, then the others. Slow: asks for batteries.
pub fn gadgets() -> Vec<Gadget> {
    let all: Vec<DeviceInformation> = FOUND.with(|f| f.values().cloned().collect());
    let busy = BUSY.with(|b| b.clone());
    let mut v: Vec<Gadget> = Vec::new();
    for d in all {
        let (address, paired, used) = (address(&d), flag(&d, PAIRED), flag(&d, CONNECTED));
        let name = d.Name().map_or(String::new(), |n| n.to_string_lossy());
        let id = number_of(&address);
        // Nameless ones are everywhere, and nobody can tell them apart. Some have two radios, and come twice.
        if name.is_empty() || v.iter().any(|g| g.id == id) {
            continue;
        }
        v.push(Gadget {
            id,
            icon: picture(&d),
            name,
            known: if used && paired { Known::Used } else if paired { Known::Saved } else { Known::New },
            battery: if used { battery(&d) } else { None },
            signal: property(&d, SIGNAL).and_then(|s| s.GetInt32().ok()).filter(|s| *s < 0).map(|s| ((s + 100) * 2).clamp(0, 100) as u8),
            busy: busy.contains(&id),
            address,
            // Windows lets every device it knows connect by itself.
            auto: true,
        });
    }
    v.sort_by_key(|g| (match g.known { Known::Used => 0, Known::Saved => 1, Known::New => 2 }, 100 - g.signal.unwrap_or(0)));
    v
}

fn by_id(id: u64) -> Option<DeviceInformation> {
    FOUND.with(|f| f.values().find(|d| number_of(&address(d)) == id).cloned())
}

/// Finds the radio. From then on `h` gets a WM_DEVICECHANGE when a device connects or leaves. False without one.
pub fn follow(h: windows_sys::Win32::Foundation::HWND) -> bool {
    /// DEV_BROADCAST_HANDLE.
    #[repr(C)]
    struct Told(u32, u32, u32, HANDLE, usize, windows_sys::core::GUID, i32, u8);
    // Kept open: closed, nothing would come.
    static mut RADIO: HANDLE = null_mut();
    unsafe {
        let p = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let mut radio = null_mut();
        let f = BluetoothFindFirstRadio(&p, &mut radio);
        if f.is_null() {
            return false;
        }
        BluetoothFindRadioClose(f);
        let none = windows_sys::core::GUID::from_u128(0);
        let t = Told(size_of::<Told>() as u32, 6, 0, radio, 0, none, 0, 0);
        windows_sys::Win32::UI::WindowsAndMessaging::RegisterDeviceNotificationW(h, (&raw const t).cast(), 0);
        let old = core::mem::replace(&mut *(&raw mut RADIO), radio);
        if !old.is_null() {
            CloseHandle(old);
        }
        true
    }
}

/// How many devices are connected. Slow.
pub fn connected() -> u32 {
    // Only among those the PC knows: Windows knows them at once, while asking about all of them makes it search the air for
    // half a minute, and everything else that waits in `later` with it.
    let filter = format!(
        "({BOTH}) AND {PAIRED}:=System.StructuredQueryType.Boolean#True AND {CONNECTED}:=System.StructuredQueryType.Boolean#True AND System.Devices.Aep.Bluetooth.IssueInquiry:=System.StructuredQueryType.Boolean#False"
    );
    let all = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&HSTRING::from(filter), &names(&[ADDRESS]), DeviceInformationKind::AssociationEndpoint);
    let Some(all) = all.ok().and_then(|a| a.join().ok()) else { return 0 };
    let mut v: Vec<u64> = all.into_iter().map(|d| number_of(&address(&d))).collect();
    v.sort_unstable();
    v.dedup();
    v.len() as u32
}

/// Follows the devices: those the PC knows, and those around too if `all`. None: stops.
pub fn watch(told: Option<fn(News)>, all: bool) {
    unsafe {
        TOLD = told;
        if let Some(w) = (*(&raw mut WATCHER)).take() {
            _ = w.Stop();
        }
        if told.is_none() {
            FOUND.with(|f| f.clear());
            return;
        }
        let mut filter = format!("({BOTH})");
        if !all {
            filter.push_str(" AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True");
        }
        let names = names(&[ADDRESS, CONNECTED, PAIRED, SIGNAL, CONTAINER, MAJOR, MINOR, LOOKS]);
        let Ok(w) = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(&HSTRING::from(filter), &names, DeviceInformationKind::AssociationEndpoint) else { return };
        _ = w.Added(&TypedEventHandler::new(|_, d: Ref<DeviceInformation>| {
            if let Some(d) = &*d {
                FOUND.with(|f| f.insert(d.Id().unwrap_or_default().to_string_lossy(), d.clone()));
                changed();
            }
            Ok(())
        }));
        _ = w.Updated(&TypedEventHandler::new(|_, u: Ref<DeviceInformationUpdate>| {
            if let Some(u) = &*u {
                FOUND.with(|f| f.get(&u.Id().unwrap_or_default().to_string_lossy()).map(|d| d.Update(u)));
                changed();
            }
            Ok(())
        }));
        _ = w.Removed(&TypedEventHandler::new(|_, u: Ref<DeviceInformationUpdate>| {
            if let Some(u) = &*u {
                FOUND.with(|f| f.remove(&u.Id().unwrap_or_default().to_string_lossy()));
                changed();
            }
            Ok(())
        }));
        _ = w.EnumerationCompleted(&TypedEventHandler::new(|_, _| Ok(tell(News::Found))));
        _ = w.Start();
        WATCHER = Some(w);
    }
}

fn busy(id: u64, on: bool) {
    BUSY.with(|b| {
        b.retain(|x| *x != id);
        if on {
            b.push(id);
        }
    });
    changed();
}

/// Connects, pairing first if the PC does not know it, or disconnects.
pub fn link(id: u64, on: bool) {
    busy(id, true);
    later::run(
        move || {
            if let Some(d) = by_id(id) {
                if !on {
                    disconnect(id);
                } else if flag(&d, PAIRED) || pair(&d) {
                    _ = connect(&d);
                }
            }
        },
        move |_| busy(id, false),
    );
}

pub fn unpair(id: u64) {
    busy(id, true);
    later::run(
        move || {
            _ = by_id(id).ok_or(Error::empty()).and_then(|d| d.Pairing()?.UnpairAsync()?.join());
        },
        move |_| busy(id, false),
    );
}

fn pair(d: &DeviceInformation) -> bool {
    let go = || -> Result<bool> {
        let c = d.Pairing()?.Custom()?;
        let name = d.Name()?.to_string_lossy();
        _ = c.PairingRequested(&TypedEventHandler::new(move |_, a: Ref<DevicePairingRequestedEventArgs>| {
            let Some(a) = &*a else { return Ok(()) };
            let kind = a.PairingKind()?;
            if kind == DevicePairingKinds::ConfirmOnly {
                return a.Accept();
            }
            if kind == DevicePairingKinds::ProvidePin {
                // Old headsets and mice all have this one.
                return a.AcceptWithPin(&HSTRING::from("0000"));
            }
            let code = a.Pin()?.to_string_lossy();
            if kind == DevicePairingKinds::DisplayPin {
                a.Accept()?;
            } else {
                let d = a.GetDeferral()?;
                ASKED.with(|w| *w = Some((a.clone(), d)));
            }
            tell(News::Ask(Some(Pairing { name: name.clone(), code })));
            Ok(())
        }));
        let kinds = DevicePairingKinds::ConfirmOnly | DevicePairingKinds::ConfirmPinMatch | DevicePairingKinds::DisplayPin | DevicePairingKinds::ProvidePin;
        let r = c.PairAsync(kinds)?.join()?.Status()?;
        tell(News::Ask(None));
        if r != DevicePairingResultStatus::Paired && r != DevicePairingResultStatus::AlreadyPaired {
            note!("pairing refused, code {}\r\n", r.0);
        }
        Ok(r == DevicePairingResultStatus::Paired || r == DevicePairingResultStatus::AlreadyPaired)
    };
    go().unwrap_or(false)
}

/// The user compared the codes.
pub fn answer(yes: bool) {
    if let Some((a, d)) = ASKED.with(|w| w.take()) {
        if yes {
            _ = a.Accept();
        }
        _ = d.Complete();
    }
}

fn disconnect(id: u64) {
    /// IOCTL_BTH_DISCONNECT_DEVICE
    const DISCONNECT: u32 = 0x0041_000C;
    unsafe {
        let p = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let mut r = null_mut();
        let f = BluetoothFindFirstRadio(&p, &mut r);
        if f.is_null() {
            return;
        }
        let mut n = 0;
        if DeviceIoControl(r, DISCONNECT, (&raw const id).cast(), 8, null_mut(), 0, &mut n, null_mut()) == 0 {
            note!("Bluetooth disconnection refused, code {}\r\n", windows_sys::Win32::Foundation::GetLastError());
        }
        CloseHandle(r);
        BluetoothFindRadioClose(f);
    }
}

/// Headphones and speakers are called by the sound driver. Mice, keyboards and gamepads come by themselves.
fn connect(d: &DeviceInformation) -> Result<()> {
    /// KSPROPSETID_BtAudio, KSPROPERTY_ONESHOT_RECONNECT, KSPROPERTY_TYPE_GET.
    #[repr(C)]
    struct Property(GUID, u32, u32);
    let ask = Property(GUID::from_u128(0x7FA06C40_B8F6_4C7E_8556_E8C33A12E54D), 0, 1);
    unsafe {
        let same = property(d, CONTAINER).ok_or(Error::empty())?.GetGuid()?;
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let c = all.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0))?;
        for n in 0..c.GetCount()? {
            let e = c.Item(n)?;
            if crate::audio::container_of(e.as_raw()).is_none_or(|g| g != same.to_u128()) {
                continue;
            }
            let t: IDeviceTopology = e.Activate(CLSCTX_ALL, None)?;
            let id = t.GetConnector(0)?.GetDeviceIdConnectedTo()?;
            let filter = all.GetDevice(id);
            CoTaskMemFree(Some(id.0.cast()));
            let k: IKsControl = filter?.Activate(CLSCTX_ALL, None)?;
            let mut n = 0;
            _ = k.KsProperty((&raw const ask).cast(), size_of::<Property>() as u32, null_mut(), 0, &mut n);
        }
    }
    Ok(())
}
