//! The volume of the default output. Windows calls us when it changes; nothing is polled.
//!
//! COM by hand: the few functions needed are taken from their place in each interface's table.
use crate::sys;
use alloc::string::String;
use core::ffi::c_void;
use core::mem::{transmute, zeroed};
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::GUID;

pub type Obj = *mut c_void;

const ENUMERATOR: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
const IENUMERATOR: GUID = GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
const IVOLUME: GUID = GUID::from_u128(0x5CDF2C82_841E_4546_9722_0CF74078229A);
const IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_C000_000000000046);
const ICHANGED: GUID = GUID::from_u128(0x657804FA_D6AD_4496_8A60_352752AF4F89);
const IDEVICES: GUID = GUID::from_u128(0x7991EEC9_7E89_4D85_8390_6C703CEC60C0);

pub unsafe fn slot(o: Obj, n: usize) -> *const c_void {
    unsafe { *(*(o as *const *const *const c_void)).add(n) }
}

pub unsafe fn release(o: Obj) {
    unsafe { transmute::<*const c_void, unsafe extern "system" fn(Obj) -> u32>(slot(o, 2))(o) };
}

/// Told (window, message): message = the level changed, message + 1 = another device is the default.
static mut TELL: (HWND, u32) = (null_mut(), 0);
static mut DEVICES: Obj = null_mut();
static mut VOLUME: Obj = null_mut();
/// The default microphone, when someone wants to see its level change, and its message. Listening to its level does not open it.
static mut MIC: (Obj, u32) = (null_mut(), 0);

/// One object answers both kinds of news. It lives as long as the program, so its count does not matter.
#[repr(C)]
struct Ear {
    table: *const [*const c_void; 8],
}
struct Table([*const c_void; 8]);
unsafe impl Sync for Table {}
unsafe impl Sync for Ear {}

unsafe extern "system" fn query(me: Obj, id: *const GUID, out: *mut Obj) -> i32 {
    let is = |g: &GUID| unsafe { (*id).data1 == g.data1 && (*id).data2 == g.data2 && (*id).data3 == g.data3 && (*id).data4 == g.data4 };
    let ours = if core::ptr::eq(me, (&raw const DEVICE_EAR).cast()) { is(&IDEVICES) } else { is(&ICHANGED) };
    let ok = ours || is(&IUNKNOWN);
    unsafe { *out = if ok { me } else { null_mut() } };
    if ok { 0 } else { E_NOINTERFACE }
}
unsafe extern "system" fn count(_: Obj) -> u32 {
    1
}
/// Data: GUID, BOOL muted, f32 level.
unsafe extern "system" fn level_changed(me: Obj, d: *const u8) -> i32 {
    unsafe {
        let what = if core::ptr::eq(me, (&raw const MIC_EAR).cast()) { MIC.1 } else { TELL.1 };
        let (muted, level) = (*(d.add(16) as *const i32), *(d.add(20) as *const u32));
        PostMessageW(TELL.0, what, muted as usize, level as isize);
    }
    0
}
unsafe extern "system" fn nothing2(_: Obj, _: *const u16, _: usize) -> i32 {
    0
}
unsafe extern "system" fn default_changed(_: Obj, flow: i32, role: i32, _: *const u16) -> i32 {
    let what = unsafe { if flow == 0 { TELL.1 } else { MIC.1 } };
    if flow < 2 && role == 0 && what != 0 {
        unsafe { PostMessageW(TELL.0, what + 1, 0, 0) };
    }
    0
}

static LEVEL: Table = Table([query as _, count as _, count as _, level_changed as _, null(), null(), null(), null()]);
static DEVICE: Table = Table([query as _, count as _, count as _, nothing2 as _, nothing2 as _, nothing2 as _, default_changed as _, nothing2 as _]);
static LEVEL_EAR: Ear = Ear { table: &LEVEL.0 };
static MIC_EAR: Ear = Ear { table: &LEVEL.0 };
static DEVICE_EAR: Ear = Ear { table: &DEVICE.0 };

/// Follows the default microphone and gives its level, or lets go of it: without a message.
pub fn mic(message: u32) -> Option<(f32, bool)> {
    unsafe {
        MIC.1 = message;
        if DEVICES.is_null() {
            return None;
        }
        attach(1, &raw mut MIC.0, &MIC_EAR, message != 0).map(|m| m.1)
    }
}

/// Lets go of the device in `held`, then holds the default one of this flow. Gives its name, its level, whether it is muted.
unsafe fn attach(flow: i32, held: *mut Obj, ear: &'static Ear, wanted: bool) -> Option<(String, (f32, bool))> {
    unsafe {
        if !(*held).is_null() {
            let deaf: unsafe extern "system" fn(Obj, *const Ear) -> i32 = transmute(slot(*held, 4));
            deaf(*held, ear);
            release(*held);
            *held = null_mut();
        }
        let mut dev = null_mut();
        let find: unsafe extern "system" fn(Obj, i32, i32, *mut Obj) -> i32 = transmute(slot(DEVICES, 4));
        if !wanted || find(DEVICES, flow, 0, &mut dev) < 0 {
            return None;
        }
        let activate: unsafe extern "system" fn(Obj, *const GUID, u32, *const c_void, *mut Obj) -> i32 = transmute(slot(dev, 3));
        let name = name_of(dev);
        let ok = activate(dev, &IVOLUME, CLSCTX_ALL, null(), held) >= 0;
        release(dev);
        if !ok {
            *held = null_mut();
            return None;
        }
        let hear: unsafe extern "system" fn(Obj, *const Ear) -> i32 = transmute(slot(*held, 3));
        hear(*held, ear);
        let level: unsafe extern "system" fn(Obj, *mut f32) -> i32 = transmute(slot(*held, 9));
        let muted: unsafe extern "system" fn(Obj, *mut i32) -> i32 = transmute(slot(*held, 15));
        let (mut l, mut m): (f32, i32) = zeroed();
        (level(*held, &mut l) >= 0 && muted(*held, &mut m) >= 0).then_some((name, (l, m != 0)))
    }
}

/// Finds the default output. Returns its level and whether it is muted, None without one.
pub fn open(tell: HWND, message: u32) -> Option<(f32, bool)> {
    unsafe {
        TELL = (tell, message);
        if DEVICES.is_null() {
            CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
            if CoCreateInstance(&ENUMERATOR, null_mut(), CLSCTX_ALL, &IENUMERATOR, &raw mut DEVICES) < 0 {
                return None;
            }
            let hear: unsafe extern "system" fn(Obj, *const Ear) -> i32 = transmute(slot(DEVICES, 6));
            hear(DEVICES, &DEVICE_EAR);
        }
        let (name, now) = attach(0, &raw mut VOLUME, &LEVEL_EAR, true)?;
        NAME = name;
        Some(now)
    }
}

static mut NAME: String = String::new();

/// The default output's name.
pub fn name() -> String {
    unsafe { (*(&raw const NAME)).clone() }
}

/// The box this output or input belongs to: the same for everything one headset offers.
pub unsafe fn container_of(dev: Obj) -> Option<u128> {
    unsafe {
        let mut store = null_mut();
        let open: unsafe extern "system" fn(Obj, u32, *mut Obj) -> i32 = transmute(slot(dev, 4));
        if open(dev, 0, &mut store) < 0 {
            return None;
        }
        let get: unsafe extern "system" fn(Obj, *const (GUID, u32), *mut (u64, *mut GUID, u64)) -> i32 = transmute(slot(store, 5));
        let mut v = (0, null_mut(), 0);
        let mut r = None;
        // 72: a GUID.
        if get(store, &(GUID::from_u128(0x8C7ED206_3F8A_4827_B3AB_AE9E1FAEFC6C), 2), &mut v) >= 0 && v.0 & 0xFFFF == 72 && !v.1.is_null() {
            let g = &*v.1;
            r = Some((g.data1 as u128) << 96 | (g.data2 as u128) << 80 | (g.data3 as u128) << 64 | u64::from_be_bytes(g.data4) as u128);
            CoTaskMemFree(v.1.cast());
        }
        release(store);
        r
    }
}

/// "Speakers (Realtek Audio)"
pub unsafe fn name_of(dev: Obj) -> String {
    unsafe {
        let mut store = null_mut();
        let open: unsafe extern "system" fn(Obj, u32, *mut Obj) -> i32 = transmute(slot(dev, 4));
        if open(dev, 0, &mut store) < 0 {
            return String::new();
        }
        let get: unsafe extern "system" fn(Obj, *const (GUID, u32), *mut (u64, *mut u16, u64)) -> i32 = transmute(slot(store, 5));
        let mut v = (0, null_mut(), 0);
        let mut name = String::new();
        // A PROPVARIANT: its type, then the pointer. 31: a string.
        if get(store, &(GUID::from_u128(0xA45C254E_DF1C_4EFD_8020_67D146A850E0), 14), &mut v) >= 0 && v.0 & 0xFFFF == 31 && !v.1.is_null() {
            let n = (0..500).take_while(|i| *v.1.add(*i) != 0).count();
            name = sys::narrow(core::slice::from_raw_parts(v.1, n));
            CoTaskMemFree(v.1.cast());
        }
        release(store);
        name
    }
}

pub fn set_level(l: f32) {
    unsafe {
        if !VOLUME.is_null() {
            let set: unsafe extern "system" fn(Obj, f32, *const GUID) -> i32 = transmute(slot(VOLUME, 7));
            set(VOLUME, l.clamp(0.0, 1.0), null());
        }
    }
}

pub fn set_mute(on: bool) {
    unsafe {
        if !VOLUME.is_null() {
            let set: unsafe extern "system" fn(Obj, i32, *const GUID) -> i32 = transmute(slot(VOLUME, 14));
            set(VOLUME, on as i32, null());
        }
    }
}
