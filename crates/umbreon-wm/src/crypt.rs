//! What is kept on the disk and is nobody else's business: AES-256-GCM, with a key that Windows only gives back to this
//! user. Slow the first time: never on the thread that draws.
use crate::later::Lock;
use crate::sys;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::LocalFree;

type H = *mut c_void;
type Key = [u8; 32];

const NONCE: usize = 12;
const TAG: usize = 16;

/// BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO.
#[repr(C)]
struct Mode {
    size: u32,
    version: u32,
    nonce: *const u8,
    nonce_len: u32,
    with: *const u8,
    with_len: u32,
    tag: *mut u8,
    tag_len: u32,
    more: *mut u8,
    more_len: u32,
    with_sum: u32,
    data_sum: u64,
    flags: u32,
}

/// DATA_BLOB.
#[repr(C)]
struct Blob(u32, *mut u8);

type Protect = unsafe extern "system" fn(*const Blob, *const u16, *const Blob, *const c_void, *const c_void, u32, *mut Blob) -> i32;

static KEY: Lock<Option<Key>> = Lock::new(None);

/// Windows' own lock, for something small.
fn protect(data: &[u8], lock: bool) -> Option<Vec<u8>> {
    let f = if lock { sys::late!("crypt32.dll", "CryptProtectData", Protect) } else { sys::late!("crypt32.dll", "CryptUnprotectData", Protect) }?;
    const NO_WINDOW: u32 = 1;
    unsafe {
        let (from, mut to) = (Blob(data.len() as u32, data.as_ptr().cast_mut()), Blob(0, null_mut()));
        if f(&from, null(), null(), null(), null(), NO_WINDOW, &mut to) == 0 {
            note!("clé illisible : {}\r\n", windows_sys::Win32::Foundation::GetLastError());
            return None;
        }
        let v = core::slice::from_raw_parts(to.1, to.0 as usize).to_vec();
        LocalFree(to.1.cast());
        Some(v)
    }
}

fn random(b: &mut [u8]) -> bool {
    let Some(f) = sys::late!("bcrypt.dll", "BCryptGenRandom", unsafe extern "system" fn(H, *mut u8, u32, u32) -> i32) else { return false };
    const THE_SYSTEM_S: u32 = 2;
    unsafe { f(null_mut(), b.as_mut_ptr(), b.len() as u32, THE_SYSTEM_S) == 0 }
}

fn key() -> Option<Key> {
    KEY.with(|k| {
        if k.is_none() {
            let at = sys::local("key");
            *k = sys::read_bytes(&at).and_then(|b| protect(&b, false)).and_then(|b| b.try_into().ok());
            if k.is_none() {
                // The first time; or this one cannot be opened any more, and nothing it closed either.
                let mut new = Key::default();
                let shut = if random(&mut new) { protect(&new, true)? } else { return None };
                sys::write_bytes(&at, &shut);
                *k = Some(new);
            }
        }
        *k
    })
}

/// `name` goes with it: under another one it cannot be opened.
fn run(name: &str, nonce: &[u8], tag: &mut [u8], from: &[u8], lock: bool) -> Option<Vec<u8>> {
    type Work = unsafe extern "system" fn(H, *const u8, u32, *const Mode, *mut u8, u32, *mut u8, u32, *mut u32, u32) -> i32;
    let make = sys::late!("bcrypt.dll", "BCryptGenerateSymmetricKey", unsafe extern "system" fn(H, *mut H, *mut u8, u32, *const u8, u32, u32) -> i32)?;
    let work = if lock { sys::late!("bcrypt.dll", "BCryptEncrypt", Work) } else { sys::late!("bcrypt.dll", "BCryptDecrypt", Work) }?;
    let end = sys::late!("bcrypt.dll", "BCryptDestroyKey", unsafe extern "system" fn(H) -> i32)?;
    const AES_GCM: H = 0x1E1 as H;
    let key = key()?;
    unsafe {
        let mut k: H = null_mut();
        if make(AES_GCM, &mut k, null_mut(), 0, key.as_ptr(), key.len() as u32, 0) != 0 {
            return None;
        }
        let m = Mode {
            size: size_of::<Mode>() as u32,
            version: 1,
            nonce: nonce.as_ptr(),
            nonce_len: nonce.len() as u32,
            with: name.as_ptr(),
            with_len: name.len() as u32,
            tag: tag.as_mut_ptr(),
            tag_len: tag.len() as u32,
            more: null_mut(),
            more_len: 0,
            with_sum: 0,
            data_sum: 0,
            flags: 0,
        };
        let mut out: Vec<u8> = Vec::with_capacity(from.len());
        let mut n = 0;
        let r = work(k, from.as_ptr(), from.len() as u32, &m, null_mut(), 0, out.as_mut_ptr(), from.len() as u32, &mut n, 0);
        end(k);
        if r != 0 || n as usize != from.len() {
            note!("{name} : chiffrement impossible, {r:#x}\r\n");
            return None;
        }
        out.set_len(n as usize);
        Some(out)
    }
}

/// Writes `data` in `folder`, closed. Whatever was there stays whole until the new one is.
pub fn keep(folder: &str, name: &str, data: &[u8]) -> bool {
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MoveFileExW};
    let mut head = [0u8; NONCE + TAG];
    if !random(&mut head[..NONCE]) {
        return false;
    }
    let (nonce, tag) = head.split_at_mut(NONCE);
    let Some(shut) = run(name, nonce, tag, data, true) else { return false };
    let mut new: String = name.into();
    new.push_str(".new");
    let (new, to) = (sys::local_in(folder, &new), sys::local_in(folder, name));
    sys::write_bytes(&new, &[&head, shut.as_slice()].concat());
    unsafe { MoveFileExW(new.as_ptr(), to.as_ptr(), MOVEFILE_REPLACE_EXISTING) != 0 }
}

/// None: it is not there, or somebody touched it.
pub fn get(folder: &str, name: &str) -> Option<Vec<u8>> {
    let b = sys::read_bytes(&sys::local_in(folder, name))?;
    if b.len() < NONCE + TAG {
        return None;
    }
    let (nonce, rest) = b.split_at(NONCE);
    let (tag, data) = rest.split_at(TAG);
    run(name, nonce, &mut tag.to_vec(), data, false)
}
