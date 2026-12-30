//! `/file` in the launcher: every file of the NTFS disks by its name, without walking through any folder.
//!
//! `umbreon --files` reads a disk's own table of files once, from then on only its journal of changes, writes the lists to
//! `%LOCALAPPDATA%\Umbreon\files` and ends. The bar looks at them where they lie, and only while `/file` is on the screen.
//!
//! Each list has two places, written in turn: the one the bar looks at cannot be written over.
use crate::{bar, later, panel, sys};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::mem::{size_of, size_of_val, zeroed};
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use umbreon_ui::files::{Changes, Disk, Hit, Index, List, Stamp, folded, pieces, search as look};
use umbreon_ui::launcher::Lists;
use umbreon_win::{clock::micros, rt};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

/// All is read again after a week, or this many changes.
const WEEK: u64 = 7 * 86_400 * 10_000_000;
const MANY: usize = 100_000;
/// How much of the journal may pass without anything to write down, so that nothing is written for nothing.
const IDLE: i64 = 4 << 20;
/// Ten minutes: Windows writes its table of files to the disk long before that.
const JUST: i64 = 600 * 10_000_000;
/// Results shown.
const MOST: usize = 50;

// ---- the lists ----

/// The disks that have such a table, and their serial numbers.
fn disks() -> Vec<(char, u32)> {
    let all = unsafe { GetLogicalDrives() };
    let mut v = Vec::new();
    for letter in ('A'..='Z').filter(|c| all >> (*c as u32 - 65) & 1 != 0) {
        let root = sys::wide(&format!("{letter}:\\"));
        let (mut serial, mut kind) = (0, [0u16; 16]);
        unsafe {
            if GetDriveTypeW(root.as_ptr()) == DRIVE_FIXED
                && GetVolumeInformationW(root.as_ptr(), null_mut(), 0, &mut serial, null_mut(), null_mut(), kind.as_mut_ptr(), 16) != 0
                && kind.starts_with(&[78, 84, 70, 83, 0])
            {
                v.push((letter, serial));
            }
        }
    }
    v
}

fn place(letter: char, layer: &str, turn: usize) -> Vec<u16> {
    sys::local_in("files", &format!("{letter}{turn}.{layer}"))
}

/// The latest of the two of a layer: its turn, its bytes, and what they say.
fn latest(letter: char, serial: u32, layer: &str) -> Option<(usize, &'static [u8], Index<'static>)> {
    let mut best: Option<(usize, &'static [u8], Index<'static>)> = None;
    for turn in 0..2 {
        let Some(b) = sys::map(&place(letter, layer, turn)) else { continue };
        match Index::open(b).filter(|i| i.stamp.serial == serial) {
            Some(i) if best.as_ref().is_none_or(|b| (b.2.stamp.made, b.2.stamp.next) < (i.stamp.made, i.stamp.next)) => {
                if let Some((_, old, _)) = best.replace((turn, b, i)) {
                    sys::unmap(old);
                }
            }
            _ => sys::unmap(b),
        }
    }
    best
}

/// One disk's lists in memory, and the turns of its two layers.
struct Held {
    maps: Vec<&'static [u8]>,
    turns: (usize, usize),
    disk: Disk<'static>,
}

impl Held {
    fn open(letter: char, serial: u32) -> Option<Held> {
        let (turn, bytes, base) = latest(letter, serial, "all")?;
        let over = latest(letter, serial, "new");
        let maps = [Some(bytes), over.map(|o| o.1)].into_iter().flatten().collect();
        Some(Held { maps, turns: (turn, over.map_or(1, |o| o.0)), disk: Disk::new(letter, base, over.map(|o| o.2)) })
    }

    fn close(self) {
        self.maps.into_iter().for_each(sys::unmap);
    }
}

// ---- `--files` ----

fn control<I, O>(v: HANDLE, what: u32, i: *const I, o: *mut O, room: usize) -> Option<usize> {
    let mut n = 0;
    let size = if i.is_null() { 0 } else { size_of::<I>() };
    let ok = unsafe { DeviceIoControl(v, what, i.cast::<c_void>(), size as u32, o.cast(), room as u32, &mut n, null_mut()) } != 0;
    ok.then_some(n as usize)
}

/// Every record of an answer that begins with where to go on.
fn records(b: &[u64], n: usize, mut f: impl FnMut(&USN_RECORD_V2, &[u16])) {
    let mut at = 8;
    while at + size_of::<USN_RECORD_V2>() <= n + 4 {
        unsafe {
            let r = &*b.as_ptr().byte_add(at).cast::<USN_RECORD_V2>();
            let long = r.RecordLength as usize;
            if long < 60 || at + long > n {
                return;
            }
            if r.MajorVersion == 2 && r.FileNameOffset as usize + r.FileNameLength as usize <= long {
                let name = (&raw const *r).byte_add(r.FileNameOffset as usize).cast::<u16>();
                f(r, core::slice::from_raw_parts(name, r.FileNameLength as usize / 2));
            }
            at += long;
        }
    }
}

/// The folders that lead to the user's own on this disk.
fn home(letter: char) -> Vec<String> {
    let mut b = [0u16; 400];
    let n = unsafe { windows_sys::Win32::System::Environment::GetEnvironmentVariableW(w!("USERPROFILE"), b.as_mut_ptr(), 400) } as usize;
    let p = sys::narrow(&b[..n.min(400)]);
    match p.strip_prefix(letter).and_then(|r| r.strip_prefix(":\\")) {
        Some(r) => r.split('\\').map(folded).collect(),
        None => Vec::new(),
    }
}

fn write(letter: char, layer: &str, was: usize, b: &[u8]) {
    if !sys::write_bytes(&place(letter, layer, 1 - was), b) {
        note!("fichiers : liste de {letter}: impossible à écrire (code {})\r\n", unsafe { GetLastError() });
    }
}

/// Adds what the journal says from `from` on, as far as it is younger than `since`. How much that was, and where it ended.
fn follow(v: HANDLE, j: &USN_JOURNAL_DATA_V0, from: i64, since: i64, buf: &mut [u64], c: &mut Changes) -> Option<(usize, i64)> {
    let mut q = READ_USN_JOURNAL_DATA_V0 {
        StartUsn: from,
        ReasonMask: USN_REASON_FILE_CREATE | USN_REASON_FILE_DELETE | USN_REASON_RENAME_NEW_NAME,
        UsnJournalID: j.UsnJournalID,
        ..unsafe { zeroed() }
    };
    let mut n = 0;
    loop {
        let got = control(v, FSCTL_READ_USN_JOURNAL, &q, buf.as_mut_ptr(), size_of_val(buf))?;
        records(buf, got, |r, name| {
            if r.TimeStamp < since {
                return;
            }
            n += 1;
            let (rec, parent) = (r.FileReferenceNumber as u32, r.ParentFileReferenceNumber as u32);
            if r.Reason & USN_REASON_FILE_DELETE != 0 {
                c.gone(rec);
            } else {
                c.put(rec, parent, r.FileAttributes, name);
            }
        });
        q.StartUsn = buf[0] as i64;
        if got <= 8 || q.StartUsn >= j.NextUsn {
            return Some((n, q.StartUsn));
        }
    }
}

/// All files, from the disk's own table as it lies there. How it is found and read comes from WinRust's `mft_read.rs`.
fn table(v: HANDLE, now: u64, buf: &mut [u64]) -> Option<List> {
    let mut d: NTFS_VOLUME_DATA_BUFFER = unsafe { zeroed() };
    control(v, FSCTL_GET_NTFS_VOLUME_DATA, null::<u8>(), &mut d, size_of::<NTFS_VOLUME_DATA_BUFFER>())?;
    let (size, cluster) = (d.BytesPerFileRecordSegment as usize, d.BytesPerCluster as usize);
    if !(512..=4096).contains(&size) || cluster < size {
        return None;
    }
    // One record at a time, through Windows. It answers with the nearest one before when that one is free.
    let one = |n: u32, out: &mut [u64]| {
        control(v, FSCTL_GET_NTFS_FILE_RECORD, &(n as i64), out.as_mut_ptr(), 12 + size)?;
        (out[0] as u32 == n).then_some(())
    };
    let mut l = List::default();
    let mut first = Vec::new();
    first.resize((12 + size).div_ceil(8), 0u64);
    one(0, &mut first)?;
    let bytes = |b: &[u64]| unsafe { core::slice::from_raw_parts(b.as_ptr().cast::<u8>().add(12), size) };
    let (mut left, mut rec, mut torn) = (d.MftValidDataLength as u64, 0u32, Vec::new());
    for (at, long) in pieces(bytes(&first))? {
        let mut long = (long * cluster as u64).min(left);
        left -= long;
        if at == 0 {
            rec += (long / size as u64) as u32;
            continue;
        }
        let mut n = 0;
        unsafe { SetFilePointerEx(v, (at * cluster as u64) as i64, null_mut(), FILE_BEGIN) };
        while long > 0 {
            let want = long.min(size_of_val(buf) as u64) as u32;
            if unsafe { ReadFile(v, buf.as_mut_ptr().cast(), want, &mut n, null_mut()) } == 0 || n != want {
                return None;
            }
            let b = unsafe { core::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), n as usize) };
            for r in b.chunks_exact_mut(size) {
                if !l.take(rec, r, now) {
                    torn.push(rec);
                }
                rec += 1;
            }
            long -= n as u64;
        }
    }
    for n in torn {
        if one(n, &mut first).is_some() {
            l.read(n, bytes(&first), now);
        }
    }
    // In so many pieces that some of them are told elsewhere: the other way knows.
    (left == 0).then_some(l)
}

/// The same one file after the other through Windows: slower, but it always answers.
fn asked(v: HANDLE, buf: &mut [u64]) -> List {
    let mut l = List::default();
    let mut q = MFT_ENUM_DATA_V0 { StartFileReferenceNumber: 0, LowUsn: 0, HighUsn: i64::MAX };
    while let Some(got) = control(v, FSCTL_ENUM_USN_DATA, &q, buf.as_mut_ptr(), size_of_val(buf)).filter(|n| *n > 8) {
        records(buf, got, |r, name| l.push(r.FileReferenceNumber as u32, r.ParentFileReferenceNumber as u32, r.FileAttributes, 0, name));
        q.StartFileReferenceNumber = buf[0];
    }
    l
}

/// Brings the lists of a disk up to date.
fn update(letter: char, serial: u32) -> Option<()> {
    let from = micros();
    let v = unsafe { CreateFileW(sys::wide(&format!("\\\\.\\{letter}:")).as_ptr(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut()) };
    if v == INVALID_HANDLE_VALUE {
        note!("fichiers : {letter}: ne s'ouvre pas (code {})\r\n", unsafe { GetLastError() });
        return None;
    }
    let mut now = 0u64;
    unsafe { GetSystemTimeAsFileTime((&raw mut now).cast()) };
    let mut j: USN_JOURNAL_DATA_V0 = unsafe { zeroed() };
    // Without a journal everything is read each time.
    let journal = control(v, FSCTL_QUERY_USN_JOURNAL, null::<u8>(), &mut j, size_of::<USN_JOURNAL_DATA_V0>()).is_some();
    let mut buf = Vec::new();
    buf.resize(1 << 18, 0u64);
    let old = Held::open(letter, serial);
    let turns = old.as_ref().map_or((1, 1), |o| o.turns);
    let mut done = false;
    if let Some(o) = &old
        && let s = o.disk.stamp()
        && journal
        && s.journal == j.UsnJournalID
        && s.next >= j.FirstUsn
        && now.wrapping_sub(s.made) < WEEK
    {
        let mut c = Changes::new(&o.disk);
        let r = follow(v, &j, s.next, 0, &mut buf, &mut c).filter(|_| c.len() < MANY);
        done = r.is_some();
        if let Some((n, end)) = r.filter(|(n, end)| *n > 0 || end - s.next > IDLE) {
            let k = c.len();
            write(letter, "new", turns.1, &c.finish(&o.disk.base, end, &home(letter)));
            note!("fichiers : {letter}: {n} changements suivis, {k} en tout, {} ms\r\n", (micros() - from) / 1000);
        }
    }
    if !done {
        let raw = table(v, now, &mut buf);
        let how = if raw.is_some() { "directement" } else { "par Windows" };
        let l = raw.unwrap_or_else(|| asked(v, &mut buf));
        let (n, read) = (l.len(), (micros() - from) / 1000);
        if n > 0 {
            let b = l.finish(Stamp { serial, made: now, journal: j.UsnJournalID, next: j.NextUsn }, &home(letter));
            write(letter, "all", turns.0, &b);
            // What happened just before may not have reached the disk yet: the journal knows.
            if let Some(base) = Index::open(&b).filter(|_| journal) {
                let mut c = Changes::new(&Disk::new(letter, base, None));
                if let Some((1.., end)) = follow(v, &j, j.FirstUsn, now as i64 - JUST, &mut buf, &mut c) {
                    write(letter, "new", turns.1, &c.finish(&base, end, &home(letter)));
                }
            }
            note!("fichiers : {letter}: {n} noms lus {how} en {read} ms, liste de {} Ko en {} ms\r\n", b.len() / 1024, (micros() - from) / 1000);
        }
    }
    unsafe { CloseHandle(v) };
    // What nobody looks at any more. It stays when the bar does.
    if let Some(o) = old {
        o.close();
    }
    if let Some(o) = Held::open(letter, serial) {
        unsafe {
            DeleteFileW(place(letter, "all", 1 - o.turns.0).as_ptr());
            DeleteFileW(place(letter, "new", 1 - o.turns.1).as_ptr());
        }
        o.close();
    }
    Some(())
}

pub fn main(aside: bool) -> u32 {
    unsafe {
        let one = CreateMutexW(null(), 1, w!("Local\\UmbreonFiles"));
        if one.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return 1;
        }
        if aside {
            SetPriorityClass(GetCurrentProcess(), PROCESS_MODE_BACKGROUND_BEGIN);
        }
    }
    for (letter, serial) in disks() {
        update(letter, serial);
    }
    unsafe { PostMessageW(FindWindowW(bar::CLASS, null()), bar::FILES, 0, 0) };
    0
}

fn start(aside: bool) {
    let p = rt::spawn(if aside { "--files 1" } else { "--files" }, 0);
    if !p.is_null() {
        unsafe { CloseHandle(p) };
    }
}

// ---- the bar's side ----

/// What is looked at now.
static HELD: later::Lock<Vec<Held>> = later::Lock::new(Vec::new());
/// Counts questions: an old one is not answered.
static LAST: AtomicU32 = AtomicU32::new(0);
/// The next one tells the log how long it took.
static FIRST: AtomicBool = AtomicBool::new(false);

fn close() {
    HELD.with(|h| core::mem::take(h)).into_iter().for_each(Held::close);
}

/// Takes the lists as they are now. False without any.
fn open() -> bool {
    close();
    let v: Vec<Held> = disks().into_iter().filter_map(|(l, s)| Held::open(l, s)).collect();
    for b in v.iter().flat_map(|h| &h.maps) {
        // In one go rather than page by page.
        let r = WIN32_MEMORY_RANGE_ENTRY { VirtualAddress: b.as_ptr() as *mut c_void, NumberOfBytes: b.len() };
        unsafe { PrefetchVirtualMemory(GetCurrentProcess(), 1, &r, 0) };
    }
    let any = !v.is_empty();
    HELD.with(|h| *h = v);
    any
}

/// The first list is made when nobody waits for it.
pub fn first() {
    later::run(|| disks().into_iter().any(|(l, _)| (0..2).any(|t| unsafe { GetFileAttributesW(place(l, "all", t).as_ptr()) } != INVALID_FILE_ATTRIBUTES)), |there| if !there { start(true) });
}

/// `/file` begins: shows what is known, and has it brought up to date.
pub fn begin() {
    FIRST.store(true, Release);
    later::run(open, |any| {
        panel::found(move |l| l.lists = if any { Lists::There } else { Lists::Coming });
        start(false);
    });
}

/// `--files` is done.
pub fn fresh() {
    if panel::seeking() {
        later::run(open, |any| {
            panel::found(move |l| {
                l.lists = if any { Lists::There } else { Lists::None };
                l.seek_again();
            })
        });
    }
}

pub fn search(q: String) {
    let n = LAST.fetch_add(1, AcqRel) + 1;
    later::run(
        move || {
            let current = LAST.load(Acquire) == n;
            let v: Option<Vec<Hit>> = current.then(|| HELD.with(|h| {
                let from = micros();
                let all: Vec<Disk> = h.iter().map(|h| h.disk).collect();
                let v = look(&all, &q, MOST);
                if FIRST.swap(false, AcqRel) {
                    note!("fichiers : première recherche en {} µs parmi {}\r\n", micros() - from, all.iter().map(|d| d.base.len()).sum::<usize>());
                }
                v
            }));
            (q, v)
        },
        |(q, v)| if let Some(v) = v { panel::found(move |l| l.answered(q, v)) },
    );
}

/// `/file` is over: nothing of it stays in memory.
pub fn closed() {
    later::run(close, |()| {});
}
