//! Files by name: the list of every file of a disk, kept on that disk in a form that is searched as it is, and the search.
//!
//! A list has two layers: all files as they were read once, and those that came, went or changed names since. Nothing here
//! knows about Windows: outside, the disk's own table of files is read and the lists are mapped into memory.
use crate::search::plain;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::arch::x86_64::*;

const MAGIC: u32 = u32::from_le_bytes(*b"OBF1");
const HEAD: usize = 16;
/// The folder that holds all others, always the same number on NTFS.
pub const ROOT: u32 = 5;
/// Windows' attributes.
const HIDDEN: u32 = 2;
const FOLDER: u32 = 16;
/// Folders inside folders, at most.
const DEEP: usize = 100;

/// Where a file is: the user's own, elsewhere, among programs' and hidden ones, right in the folder of users, or left out.
const MINE: u8 = 0;
const OTHER: u8 = 1;
const SYSTEM: u8 = 2;
const USERS: u8 = 3;
const OUT: u8 = 4;

/// Which disk, when all of it was read, and how far its journal was followed.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Stamp {
    pub serial: u32,
    pub made: u64,
    pub journal: u64,
    pub next: i64,
}

/// What a file is, in one byte: a folder, hidden, where, and how fresh.
fn kind(attributes: u32, place: u8, fresh: u8) -> u8 {
    (attributes & FOLDER != 0) as u8 | ((attributes & HIDDEN != 0) as u8) << 1 | place << 2 | fresh << 5
}

fn place_of(kind: u8) -> u8 {
    kind >> 2 & 7
}

/// Up to 5: written to within a day, a week, a month, three months, a year. In hundreds of nanoseconds, as Windows counts.
pub fn fresh(written: u64, now: u64) -> u8 {
    let days = now.saturating_sub(written) / 864_000_000_000;
    [1, 7, 31, 92, 366].iter().filter(|d| days < **d).count() as u8
}

fn attributes_of(kind: u8) -> u32 {
    (kind & 1) as u32 * FOLDER | (kind >> 1 & 1) as u32 * HIDDEN
}

/// Lower case, without accents.
fn fold(s: &str, to: &mut Vec<u8>) {
    if s.is_ascii() {
        return to.extend(s.bytes().map(|b| b.to_ascii_lowercase()));
    }
    for c in s.chars().flat_map(char::to_lowercase).filter(|c| !('\u{300}'..='\u{36f}').contains(c)) {
        to.extend(plain(c).encode_utf8(&mut [0; 4]).bytes());
    }
}

pub fn folded(s: &str) -> String {
    let mut v = Vec::new();
    fold(s, &mut v);
    String::from_utf8(v).unwrap_or_default()
}

/// Where a file is, from where its folder is (`None`: at the top of the disk). `home`: the folders that lead to the user's own.
fn place(folder: Option<u8>, name: &str, attributes: u32, home: &[String]) -> u8 {
    let mut b = Vec::with_capacity(name.len());
    fold(name, &mut b);
    let n = &b[..];
    let (dir, hidden) = (attributes & FOLDER != 0, attributes & HIDDEN != 0);
    let is = |of: &[&str]| of.iter().any(|w| w.as_bytes() == n);
    match folder {
        None if n.starts_with(b"$") || is(&["system volume information"]) => OUT,
        None if home.first().is_some_and(|h| h.as_bytes() == n) => USERS,
        None if hidden || is(&["windows", "program files", "program files (x86)", "programdata", "perflogs", "windows.old"]) => SYSTEM,
        None => OTHER,
        Some(USERS) if home.get(1).is_some_and(|h| h.as_bytes() == n) => MINE,
        Some(USERS) if is(&["public"]) => OTHER,
        // Not ours to look at.
        Some(USERS) => OUT,
        // The same files again, by the hundred thousand.
        Some(SYSTEM) if dir && is(&["winsxs"]) => OUT,
        Some(p @ (MINE | OTHER)) if !hidden && !(dir && is(&["appdata", "node_modules", ".git", "__pycache__"])) => p,
        Some(OUT) => OUT,
        Some(_) => SYSTEM,
    }
}

fn utf8(name: &[u16], to: &mut Vec<u8>) {
    if name.iter().all(|c| *c < 128) {
        return to.extend(name.iter().map(|c| *c as u8));
    }
    for c in char::decode_utf16(name.iter().copied()) {
        to.extend(c.unwrap_or('\u{fffd}').encode_utf8(&mut [0; 4]).bytes());
    }
}

/// All files of a disk, while they are read.
#[derive(Default)]
pub struct List {
    rec: Vec<u32>,
    parent: Vec<u32>,
    kind: Vec<u8>,
    at: Vec<u32>,
    names: Vec<u8>,
    /// Names found apart from the rest of their file, and files whose names are apart, with their attributes.
    loose: Vec<u32>,
    bare: Vec<(u32, u32)>,
    mixed: bool,
}

impl List {
    /// One more name of a file: its number, its folder's, its attributes, how fresh it is.
    pub fn push(&mut self, rec: u32, parent: u32, attributes: u32, fresh: u8, name: &[u16]) {
        if rec == ROOT || self.names.len() > 1 << 31 {
            return;
        }
        self.mixed |= self.rec.last().is_some_and(|l| *l > rec);
        self.rec.push(rec);
        self.parent.push(parent);
        self.kind.push(kind(attributes, 0, fresh));
        self.at.push(self.names.len() as u32);
        utf8(name, &mut self.names);
    }

    pub fn len(&self) -> usize {
        self.rec.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rec.is_empty()
    }

    /// Takes the names out of a record of the disk's own table of files. False when it was read while it was written.
    ///
    /// This and what it needs come from WinRust's `mft.rs`, `mft_read.rs` and `mft_runs.rs`.
    pub fn take(&mut self, rec: u32, b: &mut [u8], now: u64) -> bool {
        let there = b.get(..4) == Some(b"FILE") && le(b, 0x16, 2).unwrap_or(0) & 1 != 0;
        let whole = !there || mend(b).is_some();
        if there && whole {
            self.read(rec, b, now);
        }
        whole
    }

    /// The same from a record that Windows gave, already put right.
    pub fn read(&mut self, rec: u32, b: &[u8], now: u64) {
        let flags = le(b, 0x16, 2).unwrap_or(0);
        if flags & 1 == 0 {
            return;
        }
        // Not everything fits in one record: another one goes on for it.
        let of = le(b, 0x20, 6).unwrap_or(0) as u32;
        let (mut attributes, mut new, mut any) = ((flags as u32 & 2) << 3, 0, false);
        each_attribute(b, |a| {
            let v = value(a)?;
            match le(a, 0, 4)? {
                0x10 => {
                    attributes |= le(v, 0x20, 4)? as u32 & HIDDEN;
                    new = fresh(le(v, 8, 8)?, now);
                }
                // Not those only made for old programs: "PROGRA~1".
                0x30 if le(v, 0x41, 1)? != 2 => {
                    let mut name = [0u16; 255];
                    let n = le(v, 0x40, 1)? as usize;
                    let text = v.get(0x42..0x42 + 2 * n)?;
                    name.iter_mut().zip(text.chunks_exact(2)).for_each(|(c, b)| *c = u16::from_le_bytes([b[0], b[1]]));
                    any = true;
                    if of != 0 {
                        self.loose.push(self.rec.len() as u32);
                    }
                    self.push(if of == 0 { rec } else { of }, le(v, 0, 6)? as u32, attributes, new, &name[..n]);
                }
                _ => {}
            }
            Some(())
        });
        if !any && of == 0 {
            self.bare.push((rec, attributes));
        }
    }

    /// Puts names found apart back with their files.
    fn sort(&mut self) {
        for i in core::mem::take(&mut self.loose) {
            if let Ok(b) = self.bare.binary_search_by_key(&self.rec[i as usize], |b| b.0) {
                self.kind[i as usize] = kind(self.bare[b].1, 0, 0);
            }
        }
        if !core::mem::take(&mut self.mixed) {
            return;
        }
        let mut order: Vec<usize> = (0..self.len()).collect();
        order.sort_by_key(|i| self.rec[*i]);
        let mut l = List::default();
        for i in order {
            l.rec.push(self.rec[i]);
            l.parent.push(self.parent[i]);
            l.kind.push(self.kind[i]);
            l.at.push(l.names.len() as u32);
            l.names.extend(self.name(i).bytes());
        }
        *self = l;
    }

    fn name(&self, i: usize) -> &str {
        let end = self.at.get(i + 1).map_or(self.names.len(), |e| *e as usize);
        core::str::from_utf8(&self.names[self.at[i] as usize..end]).unwrap_or("")
    }

    /// The first layer, ready to be written. Files that are left out, or whose folder is unknown, are not in it.
    pub fn finish(mut self, stamp: Stamp, home: &[String]) -> Vec<u8> {
        const UNKNOWN: u8 = 255;
        self.sort();
        let n = self.len();
        let mut places = alloc::vec![UNKNOWN; n];
        let mut last = (0, None);
        let mut chain: Vec<usize> = Vec::new();
        for i in 0..n {
            let mut at = i;
            // Up to a folder already known, then back down.
            let mut from = loop {
                if places[at] != UNKNOWN {
                    break Some(places[at]);
                }
                chain.push(at);
                let up = self.parent[at];
                if up == ROOT {
                    break None;
                }
                if last.0 != up {
                    last = (up, self.rec.binary_search(&up).ok());
                }
                match last.1 {
                    Some(p) if chain.len() < DEEP => at = p,
                    _ => break Some(OUT),
                }
            };
            for c in chain.drain(..).rev() {
                let p = place(from, self.name(c), attributes_of(self.kind[c]), home);
                places[c] = p;
                from = Some(p);
            }
        }
        // Closes the gaps left by those that are out.
        let (mut k, mut to) = (0, 0);
        for i in 0..n {
            let (a, b) = (self.at[i] as usize, self.at.get(i + 1).map_or(self.names.len(), |e| *e as usize));
            if places[i] == OUT {
                continue;
            }
            self.names.copy_within(a..b, to);
            (self.rec[k], self.parent[k], self.at[k]) = (self.rec[i], self.parent[i], to as u32);
            self.kind[k] = kind(attributes_of(self.kind[i]), places[i], self.kind[i] >> 5);
            (k, to) = (k + 1, to + b - a);
        }
        self.rec.truncate(k);
        self.parent.truncate(k);
        self.kind.truncate(k);
        self.at.truncate(k);
        self.names.truncate(to);
        self.pack(stamp, &[])
    }

    fn pack(self, stamp: Stamp, gone: &[u32]) -> Vec<u8> {
        let n = self.len();
        let mut low = Vec::with_capacity(self.names.len() + n);
        let mut lows = Vec::with_capacity(n + 1);
        for i in 0..n {
            lows.push(low.len() as u32);
            fold(self.name(i), &mut low);
            // In no name: a word is never found across two of them.
            low.push(0);
        }
        lows.push(low.len() as u32);
        let mut out = Vec::with_capacity(HEAD * 4 + (4 * n + 2 + gone.len()) * 4 + n + self.names.len() + low.len());
        let mut words = |w: &[u32]| w.iter().for_each(|w| out.extend(w.to_le_bytes()));
        words(&[MAGIC, n as u32, gone.len() as u32, self.names.len() as u32, low.len() as u32, stamp.serial]);
        words(&[stamp.made as u32, (stamp.made >> 32) as u32, stamp.journal as u32, (stamp.journal >> 32) as u32, stamp.next as u32, (stamp.next >> 32) as u32, 0, 0, 0, 0]);
        words(&self.rec);
        words(&self.parent);
        words(&self.at);
        words(&[self.names.len() as u32]);
        words(&lows);
        words(gone);
        out.extend(&self.kind);
        out.extend(&self.names);
        out.extend(&low);
        out
    }
}

/// A number of `n` bytes at `o`.
fn le(b: &[u8], o: usize, n: usize) -> Option<u64> {
    let s = b.get(o..o.checked_add(n)?)?;
    Some(s.iter().rev().fold(0, |a, x| a << 8 | *x as u64))
}

/// Puts back the last two bytes of each sector, which hold a mark that shows whether the record was written whole.
fn mend(b: &mut [u8]) -> Option<()> {
    let (at, n) = (le(b, 4, 2)? as usize, le(b, 6, 2)? as usize);
    let mark = [*b.get(at)?, *b.get(at + 1)?];
    for i in 1..n {
        let end = i * 512 - 2;
        if end + 2 > b.len() {
            break;
        }
        if b[end..end + 2] != mark {
            return None;
        }
        (b[end], b[end + 1]) = (*b.get(at + 2 * i)?, *b.get(at + 2 * i + 1)?);
    }
    Some(())
}

fn each_attribute(b: &[u8], mut f: impl FnMut(&[u8]) -> Option<()>) -> Option<()> {
    let (mut o, end) = (le(b, 0x14, 2)? as usize, (le(b, 0x18, 4)? as usize).min(b.len()));
    while o + 8 <= end {
        let long = le(b, o + 4, 4)? as usize;
        if le(b, o, 4)? == 0xFFFF_FFFF || long < 9 || o + long > end {
            break;
        }
        f(&b[o..o + long]);
        o += long;
    }
    Some(())
}

/// What an attribute kept in the record itself says.
fn value(a: &[u8]) -> Option<&[u8]> {
    let (at, long) = (le(a, 0x14, 2)? as usize, le(a, 0x10, 4)? as usize);
    (a[8] == 0).then(|| a.get(at..at.checked_add(long)?))?
}

/// Where the table of files lies, from its own first record: the places and lengths of its pieces, in clusters. A place of 0
/// is a hole.
pub fn pieces(b: &[u8]) -> Option<Vec<(u64, u64)>> {
    let mut found = None;
    each_attribute(b, |a| {
        // Its contents, not kept in the record, and not one of those with a name.
        if found.is_none() && le(a, 0, 4)? == 0x80 && a[8] != 0 && *a.get(9)? == 0 {
            found = Some(runs(a.get(le(a, 0x20, 2)? as usize..)?)?);
        }
        Some(())
    });
    found
}

fn runs(b: &[u8]) -> Option<Vec<(u64, u64)>> {
    let (mut p, mut at, mut v) = (0, 0i64, Vec::new());
    while let Some(&h) = b.get(p).filter(|h| **h != 0) {
        let (n, m) = ((h & 15) as usize, (h >> 4) as usize);
        if n > 8 || m > 8 {
            return None;
        }
        let long = le(b, p + 1, n)?;
        let by = le(b, p + 1 + n, m)?;
        if m > 0 {
            // It may go back: the sign is in the last byte there is.
            let unused = 64 - 8 * m as u32;
            at = at.checked_add((by << unused) as i64 >> unused).filter(|a| *a >= 0)?;
        }
        v.push((if m == 0 { 0 } else { at as u64 }, long));
        p += 1 + n + m;
    }
    Some(v)
}

/// One layer, as it lies on the disk.
#[derive(Clone, Copy)]
pub struct Index<'a> {
    pub stamp: Stamp,
    rec: &'a [u32],
    parent: &'a [u32],
    name: &'a [u32],
    low: &'a [u32],
    /// Numbers the first layer no longer speaks for.
    gone: &'a [u32],
    kind: &'a [u8],
    names: &'a [u8],
    lows: &'a [u8],
}

impl<'a> Index<'a> {
    /// `None` for anything else than a whole list.
    pub fn open(b: &'a [u8]) -> Option<Index<'a>> {
        // Any bytes are whole numbers.
        let (before, w, _) = unsafe { b.align_to::<u32>() };
        if !before.is_empty() || w.len() < HEAD || w[0] != MAGIC {
            return None;
        }
        let (n, g, names, lows) = (w[1] as usize, w[2] as usize, w[3] as usize, w[4] as usize);
        let numbers = HEAD + 4 * n + 2 + g;
        if numbers * 4 + n + names + lows != b.len() {
            return None;
        }
        let long = |i: usize| w[i] as u64 | (w[i + 1] as u64) << 32;
        let mut rest = &w[HEAD..numbers];
        let mut cut = |k: usize| {
            let (a, b) = rest.split_at(k);
            rest = b;
            a
        };
        let bytes = &b[numbers * 4..];
        Some(Index {
            stamp: Stamp { serial: w[5], made: long(6), journal: long(8), next: long(10) as i64 },
            rec: cut(n),
            parent: cut(n),
            name: cut(n + 1),
            low: cut(n + 1),
            gone: cut(g),
            kind: &bytes[..n],
            names: &bytes[n..n + names],
            lows: &bytes[n + names..],
        })
    }

    pub fn len(&self) -> usize {
        self.rec.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rec.is_empty()
    }

    fn name(&self, i: usize) -> &'a str {
        self.names.get(self.name[i] as usize..self.name[i + 1] as usize).and_then(|b| core::str::from_utf8(b).ok()).unwrap_or("")
    }

    fn low(&self, i: usize) -> &'a [u8] {
        self.lows.get(self.low[i] as usize..(self.low[i + 1] as usize).wrapping_sub(1)).unwrap_or(&[])
    }

    /// Every file whose name holds `key`, once.
    fn each(&self, key: &[u8], mut f: impl FnMut(usize)) {
        let (mut from, mut i) = (0, 0);
        while let Some(p) = self.lows.get(from..).and_then(|h| find(h, key)) {
            let p = (from + p) as u32;
            // Whose name that is: not far from the last one, usually.
            let mut step = 1;
            while i + step < self.len() && self.low[i + step] <= p {
                step *= 2;
            }
            let end = (i + step).min(self.len());
            i += self.low[i..end].partition_point(|l| *l <= p).max(1) - 1;
            f(i);
            i += 1;
            if i >= self.len() {
                return;
            }
            from = self.low[i] as usize;
        }
    }
}

/// Where `key` is first found.
fn find(hay: &[u8], key: &[u8]) -> Option<usize> {
    let n = key.len();
    let last = hay.len().checked_sub(n).filter(|_| n > 0)?;
    let mut i = 0;
    // Sixteen places at once where both its first and last letters are right.
    unsafe {
        let (a, b) = (_mm_set1_epi8(key[0] as i8), _mm_set1_epi8(key[n - 1] as i8));
        while i + 15 <= last {
            let x = _mm_loadu_si128(hay.as_ptr().add(i).cast());
            let y = _mm_loadu_si128(hay.as_ptr().add(i + n - 1).cast());
            let mut m = _mm_movemask_epi8(_mm_and_si128(_mm_cmpeq_epi8(x, a), _mm_cmpeq_epi8(y, b))) as u32;
            while m != 0 {
                let k = i + m.trailing_zeros() as usize;
                if n < 3 || hay[k + 1..k + n - 1] == key[1..n - 1] {
                    return Some(k);
                }
                m &= m - 1;
            }
            i += 16;
        }
    }
    (i..=last).find(|&i| hay[i..i + n] == *key)
}

/// Both layers of one disk.
#[derive(Clone, Copy)]
pub struct Disk<'a> {
    pub letter: char,
    pub base: Index<'a>,
    pub over: Option<Index<'a>>,
}

impl<'a> Disk<'a> {
    /// `over` only counts when it was made over this very `base`.
    pub fn new(letter: char, base: Index<'a>, over: Option<Index<'a>>) -> Disk<'a> {
        Disk { letter, base, over: over.filter(|o| (o.stamp.made, o.stamp.serial) == (base.stamp.made, base.stamp.serial)) }
    }

    /// How far this list goes.
    pub fn stamp(&self) -> Stamp {
        self.over.map_or(self.base.stamp, |o| o.stamp)
    }

    fn get(&self, rec: u32) -> Option<(Index<'a>, usize)> {
        if let Some(o) = self.over {
            if let Ok(i) = o.rec.binary_search(&rec) {
                return Some((o, i));
            }
            if o.gone.binary_search(&rec).is_ok() {
                return None;
            }
        }
        self.base.rec.binary_search(&rec).ok().map(|i| (self.base, i))
    }

    /// The folders that lead to a file, the nearest first. `None` when one of them is no more.
    fn folders(&self, mut rec: u32, to: &mut Vec<(Index<'a>, usize)>) -> Option<()> {
        to.clear();
        while rec != ROOT {
            let e = self.get(rec).filter(|_| to.len() < DEEP)?;
            to.push(e);
            rec = e.0.parent[e.1];
        }
        Some(())
    }
}

/// What happened on a disk since its first layer was made.
pub struct Changes(BTreeMap<u32, Option<(u32, u32, String)>>);

impl Changes {
    /// Goes on from what the second layer already knows.
    pub fn new(d: &Disk) -> Changes {
        let mut m = BTreeMap::new();
        if let Some(o) = d.over {
            m.extend(o.gone.iter().map(|g| (*g, None)));
            m.extend((0..o.len()).map(|i| (o.rec[i], Some((o.parent[i], attributes_of(o.kind[i]), String::from(o.name(i)))))));
        }
        Changes(m)
    }

    /// A file is new there, or has a new name or folder.
    pub fn put(&mut self, rec: u32, parent: u32, attributes: u32, name: &[u16]) {
        let mut b = Vec::with_capacity(name.len());
        utf8(name, &mut b);
        self.0.insert(rec, Some((parent, attributes, String::from_utf8(b).unwrap_or_default())));
    }

    pub fn gone(&mut self, rec: u32) {
        self.0.insert(rec, None);
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn place(&self, base: &Index, rec: u32, deep: usize, home: &[String]) -> u8 {
        match self.0.get(&rec) {
            Some(Some((parent, a, name))) => {
                let from = match *parent {
                    ROOT => None,
                    _ if deep > DEEP => Some(OUT),
                    p => Some(self.place(base, p, deep + 1, home)),
                };
                place(from, name, *a, home)
            }
            Some(None) => OUT,
            None => base.rec.binary_search(&rec).map_or(OUT, |i| place_of(base.kind[i])),
        }
    }

    /// The second layer, ready to be written.
    pub fn finish(self, base: &Index, next: i64, home: &[String]) -> Vec<u8> {
        let mut l = List::default();
        for (rec, e) in &self.0 {
            let Some((parent, a, name)) = e else { continue };
            let p = self.place(base, *rec, 0, home);
            if p != OUT {
                l.rec.push(*rec);
                l.parent.push(*parent);
                // Since the last time all was read, a week at most.
                l.kind.push(kind(*a, p, 4));
                l.at.push(l.names.len() as u32);
                l.names.extend(name.bytes());
            }
        }
        let gone: Vec<u32> = self.0.keys().copied().collect();
        l.pack(Stamp { next, ..base.stamp }, &gone)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Hit {
    pub path: String,
    /// Where its name begins in `path`.
    pub name: usize,
    pub folder: bool,
}

/// How well a word fits a name: all of it, all but its ending, its beginning, the beginning of a word in it, or anywhere.
fn fits(name: &[u8], w: &[u8]) -> f32 {
    let (mut best, mut from) = (0.0f32, 0);
    while let Some(p) = find(&name[from..], w) {
        let p = from + p;
        let end = p + w.len();
        best = best.max(match p {
            0 if end == name.len() => 100.0,
            0 if name[end] == b'.' && !name[end + 1..].contains(&b'.') => 92.0,
            0 => 70.0,
            _ if !name[p - 1].is_ascii_alphanumeric() && name[p - 1] < 128 => 55.0,
            _ => 30.0,
        });
        from = p + 1;
    }
    best
}

/// The best `max` files whose names hold all words of `query`. A word may also be in the name of a folder above, as long as
/// one of them is in the file's own.
pub fn search(disks: &[Disk], query: &str, max: usize) -> Vec<Hit> {
    let query = folded(query).replace(['/', '\\'], " ");
    let mut words: Vec<&str> = query.split_whitespace().collect();
    let whole = words.join(" ");
    // The longest first: the fewest names hold it.
    words.sort_by_key(|w| core::cmp::Reverse(w.len()));
    words.dedup();
    let mut best: Vec<(f32, Hit)> = Vec::new();
    let mut way = Vec::new();
    // Names that hold one word but in no folder with the others: enough is enough.
    let mut climbs = 50_000;
    for d in disks {
        for layer in [d.over, Some(d.base)].into_iter().flatten() {
            let old = d.over.filter(|_| layer.gone.is_empty()).map_or(&[][..], |o| o.gone);
            for (n, key) in words.iter().enumerate() {
                layer.each(key.as_bytes(), |i| {
                    let name = layer.low(i);
                    // Seen with a word before.
                    if words[..n].iter().any(|w| find(name, w.as_bytes()).is_some()) {
                        return;
                    }
                    let mut s = fits(name, whole.as_bytes());
                    let mut above = 0;
                    if s == 0.0 {
                        for w in &words {
                            let f = fits(name, w.as_bytes());
                            above += (f == 0.0) as usize;
                            s += f;
                        }
                        s = s * 0.8 / words.len() as f32;
                    }
                    let k = layer.kind[i];
                    s += match place_of(k) {
                        MINE => 20.0,
                        OTHER => 10.0,
                        _ => 0.0,
                    };
                    s += (k >> 5) as f32 * 1.5;
                    s += if k & 1 != 0 { 3.0 } else if name.ends_with(b".lnk") { -8.0 } else { 0.0 };
                    s -= name.len().min(100) as f32 * 0.1;
                    if best.len() == max && s <= best[max - 1].0 || climbs == 0 || old.binary_search(&layer.rec[i]).is_ok() {
                        return;
                    }
                    climbs -= 1;
                    if d.folders(layer.parent[i], &mut way).is_none() {
                        return;
                    }
                    if above > 0 && !words.iter().all(|w| find(name, w.as_bytes()).is_some() || way.iter().any(|(l, f)| find(l.low(*f), w.as_bytes()).is_some())) {
                        return;
                    }
                    let mut path = String::from(d.letter) + ":\\";
                    for (l, f) in way.iter().rev() {
                        path += l.name(*f);
                        path.push('\\');
                    }
                    let start = path.len();
                    path += layer.name(i);
                    // The same from further down is less likely the one.
                    s -= way.len().min(20) as f32 * 0.05;
                    let at = best.partition_point(|b| b.0 >= s);
                    best.insert(at, (s, Hit { path, name: start, folder: k & 1 != 0 }));
                    best.truncate(max);
                });
            }
        }
    }
    best.into_iter().map(|b| b.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;
    use alloc::vec;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn home() -> Vec<String> {
        vec!["users".into(), "ana".into()]
    }

    /// number, folder, attributes, name
    const DISK: [(u32, u32, u32, &str); 20] = [
        (4, 5, 6, "$MFT"), (30, 5, 16, "Users"), (31, 30, 16, "Ana"), (32, 30, 16, "Bob"), (33, 32, 0, "secret notes.txt"), (34, 31, 16, "Documents"),
        (35, 34, 0, "Été 2026.pdf"), (36, 34, 0, "notes.txt"), (37, 5, 16, "Windows"), (38, 37, 16, "WinSxS"), (39, 38, 0, "notepad.exe"), (40, 37, 16, "System32"),
        (41, 40, 0, "notepad.exe"), (42, 31, 18, "AppData"), (43, 42, 0, "notes-cache.txt"), (44, 5, 16, "Jeux"), (45, 44, 0, "Notes de jeu.txt"), (46, 99, 0, "notes lost.txt"),
        (47, 34, 16, "Factures"), (48, 47, 0, "edf mars.pdf"),
    ];

    fn made() -> Vec<u8> {
        let mut l = List::default();
        DISK.iter().for_each(|f| l.push(f.0, f.1, f.2, 0, &wide(f.3)));
        l.finish(Stamp { serial: 7, made: 9, journal: 3, next: 100 }, &home())
    }

    fn paths(d: &Disk, q: &str) -> Vec<String> {
        search(core::slice::from_ref(d), q, 50).into_iter().map(|h| h.path).collect()
    }

    #[test]
    fn finds_and_ranks() {
        let b = made();
        let d = Disk::new('C', Index::open(&b).unwrap(), None);
        assert_eq!(d.stamp(), Stamp { serial: 7, made: 9, journal: 3, next: 100 });
        assert_eq!(paths(&d, "NOTES"), ["C:\\Users\\Ana\\Documents\\notes.txt", "C:\\Jeux\\Notes de jeu.txt", "C:\\Users\\Ana\\AppData\\notes-cache.txt"], "not Bob's, nor one without a folder");
        assert_eq!(paths(&d, "notepad"), ["C:\\Windows\\System32\\notepad.exe"], "nor Windows' second copies");
        assert_eq!(paths(&d, "ete"), ["C:\\Users\\Ana\\Documents\\Été 2026.pdf"]);
        assert_eq!(paths(&d, "2026 été"), ["C:\\Users\\Ana\\Documents\\Été 2026.pdf"]);
        assert_eq!(paths(&d, "factures edf"), ["C:\\Users\\Ana\\Documents\\Factures\\edf mars.pdf"], "a word from its folder");
        assert_eq!(paths(&d, "factures"), ["C:\\Users\\Ana\\Documents\\Factures"]);
        assert_eq!(paths(&d, "documents\\not"), ["C:\\Users\\Ana\\Documents\\notes.txt"]);
        assert!(paths(&d, "$mft").is_empty() && paths(&d, "  ").is_empty() && paths(&d, "bob").is_empty());
        let h = &search(&[d], "edf", 5)[0];
        assert_eq!((&h.path[h.name..], h.folder), ("edf mars.pdf", false));
    }

    #[test]
    fn follows_what_happens() {
        let b = made();
        let base = Index::open(&b).unwrap();
        let d = Disk::new('C', base, None);
        let mut c = Changes::new(&d);
        c.gone(36);
        c.put(34, 31, 16, &wide("Papiers"));
        c.put(50, 34, 0, &wide("notes neuves.txt"));
        c.put(51, 32, 0, &wide("notes de bob.txt"));
        c.put(48, 47, 0, &wide("edf avril.pdf"));
        let o = c.finish(&base, 200, &home());
        let d = Disk::new('C', base, Index::open(&o));
        assert_eq!(d.stamp().next, 200);
        assert_eq!(paths(&d, "notes")[0], "C:\\Users\\Ana\\Papiers\\notes neuves.txt");
        assert_eq!(paths(&d, "notes").len(), 3);
        assert_eq!(paths(&d, "edf"), ["C:\\Users\\Ana\\Papiers\\Factures\\edf avril.pdf"], "under the folder's new name");
        // Again, from there: the whole folder goes away, and one file comes back elsewhere.
        let mut c = Changes::new(&d);
        c.gone(34);
        c.put(36, 44, 0, &wide("notes.txt"));
        let o = c.finish(&base, 300, &home());
        let d = Disk::new('C', base, Index::open(&o));
        assert_eq!(paths(&d, "notes"), ["C:\\Jeux\\notes.txt", "C:\\Jeux\\Notes de jeu.txt", "C:\\Users\\Ana\\AppData\\notes-cache.txt"]);
        assert!(paths(&d, "edf").is_empty() && paths(&d, "papiers").is_empty());
        // A layer made over another list counts for nothing.
        let mut l = List::default();
        l.push(30, 5, 0, 0, &wide("seul.txt"));
        let other = l.finish(Stamp { serial: 7, made: 10, ..Stamp::default() }, &home());
        let d = Disk::new('C', Index::open(&other).unwrap(), Index::open(&o));
        assert_eq!(paths(&d, "seul"), ["C:\\seul.txt"]);
    }

    /// A record of the table: flags, whose it goes on for, when it was written to, and names with their folder and kind.
    fn record(flags: u16, of: u64, attributes: u32, written: u64, names: &[(u64, u8, &str)]) -> Vec<u8> {
        let mut b = vec![0u8; 1024];
        let mut put = |o: usize, v: u64, n: usize| b[o..o + n].copy_from_slice(&v.to_le_bytes()[..n]);
        put(0, u32::from_le_bytes(*b"FILE") as u64, 4);
        [(4, 0x30), (6, 3), (0x14, 0x38), (0x16, flags as u64)].iter().for_each(|(o, v)| put(*o, *v, 2));
        put(0x20, of, 8);
        let mut o = 0x38;
        if of == 0 {
            [(0, 0x10, 4), (4, 0x60, 4), (0x10, 0x48, 4), (0x14, 0x18, 2), (0x20, written, 8), (0x38, attributes as u64, 4)].iter().for_each(|(at, v, n)| put(o + at, *v, *n));
            o += 0x60;
        }
        for (parent, how, name) in names {
            let text = wide(name);
            let long = (0x18 + 0x42 + 2 * text.len()).next_multiple_of(8);
            [(0, 0x30, 4), (4, long as u64, 4), (0x10, 0x42 + 2 * text.len() as u64, 4), (0x14, 0x18, 2), (0x18, *parent, 8), (0x58, text.len() as u64, 1), (0x59, *how as u64, 1)]
                .iter()
                .for_each(|(at, v, n)| put(o + at, *v, *n));
            text.iter().enumerate().for_each(|(i, c)| put(o + 0x5A + 2 * i, *c as u64, 2));
            o += long;
        }
        put(o, 0xFFFF_FFFF, 4);
        put(0x18, o as u64 + 8, 4);
        // As it lies on the disk: the ends of both sectors are kept apart and marked.
        put(0x30, 0x1234, 2);
        for i in 1..3 {
            let end = i * 512 - 2;
            (b[0x30 + 2 * i], b[0x31 + 2 * i]) = (b[end], b[end + 1]);
            (b[end], b[end + 1]) = (0x34, 0x12);
        }
        b
    }

    #[test]
    fn reads_the_table_itself() {
        const DAY: u64 = 864_000_000_000;
        let now = 1000 * DAY;
        let mut l = List::default();
        let seq = 7 << 48;
        assert!(l.take(40, &mut record(3, 0, 0, now, &[(5 | seq, 3, "Outils")]), now));
        // Two names, and the short one for old programs; a second folder that comes later in the table.
        assert!(l.take(41, &mut record(1, 0, 0, now - 40 * DAY, &[(40 | seq, 2, "LONGNA~1.TXT"), (40 | seq, 1, "long name with an accent é that reaches over the end of the first half of its record, as many do.txt"), (60 | seq, 1, "bis.txt")]), now));
        // Its name is in another record, and it is a hidden folder.
        assert!(l.take(42, &mut record(3, 0, 2, now, &[]), now));
        assert!(l.take(43, &mut record(0, 0, 0, now, &[(5, 1, "deleted.txt")]), now) && l.take(44, &mut [0; 1024], now));
        assert!(l.take(60, &mut record(3, 0, 0, now - 500 * DAY, &[(5 | seq, 1, "Autre")]), now));
        assert!(l.take(61, &mut record(1, 42 | seq, 0, 0, &[(5 | seq, 1, "Loin")]), now));
        let mut torn = record(1, 0, 0, now, &[(5, 1, "torn.txt")]);
        torn[1022] = 0;
        assert!(!l.take(62, &mut torn, now));
        let b = l.finish(Stamp::default(), &[]);
        let i = Index::open(&b).unwrap();
        assert_eq!(i.rec, [40, 41, 41, 42, 60]);
        assert_eq!(i.kind, [kind(FOLDER, OTHER, 5), kind(0, OTHER, 2), kind(0, OTHER, 2), kind(FOLDER | HIDDEN, SYSTEM, 0), kind(FOLDER, OTHER, 0)]);
        let d = Disk::new('C', i, None);
        assert_eq!(paths(&d, "txt").len(), 2);
        assert_eq!((paths(&d, "bis"), paths(&d, "loin")), (vec!["C:\\Autre\\bis.txt".to_string()], vec!["C:\\Loin".to_string()]));
        assert!(paths(&d, "many do.txt")[0].ends_with("Outils\\long name with an accent é that reaches over the end of the first half of its record, as many do.txt"));
    }

    #[test]
    fn finds_the_pieces_of_the_table() {
        // Two clusters at 16, a hole of three, then one just before the first piece.
        let list = [0x11, 0x02, 0x10, 0x03, 0x03, 0x00, 0x00, 0x11, 0x01, 0xFF, 0x00];
        assert_eq!(runs(&list), Some(vec![(16, 2), (0, 3), (15, 1)]));
        assert!(runs(&[0x09]).is_none() && runs(&[0x11, 0x02]).is_none() && runs(&[0x11, 1, 0xF0]).is_none());
        let mut b = record(1, 0, 0, 0, &[(5, 3, "$MFT")]);
        mend(&mut b).unwrap();
        assert_eq!(pieces(&b), None);
        let o = le(&b, 0x18, 4).unwrap() as usize - 8;
        b[o..o + 0x58].fill(0);
        (b[o], b[o + 4], b[o + 8], b[o + 0x20]) = (0x80, 0x50, 1, 0x40);
        b[o + 0x40..o + 0x40 + list.len()].copy_from_slice(&list);
        b[o + 0x50..o + 0x54].fill(0xFF);
        b[0x18..0x1C].copy_from_slice(&(o as u32 + 0x58).to_le_bytes());
        assert_eq!(pieces(&b), Some(vec![(16, 2), (0, 3), (15, 1)]));
    }

    #[test]
    fn half_a_list_is_none() {
        let b = made();
        assert!(Index::open(&b[..b.len() - 1]).is_none() && Index::open(&b[..40]).is_none() && Index::open(&[]).is_none());
        let e = List::default().finish(Stamp::default(), &[]);
        assert!(search(&[Disk::new('D', Index::open(&e).unwrap(), None)], "a", 5).is_empty());
    }

    #[test]
    fn finds_as_a_plain_search_would() {
        // Every name that holds the word, whatever its place among the others.
        let mut l = List::default();
        let mut seed = 7u32;
        let mut names = Vec::new();
        for i in 0..3000u32 {
            let mut s = String::new();
            for _ in 0..1 + i % 9 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                s.push(char::from(b'a' + (seed >> 16) as u8 % 3));
            }
            l.push(100 + i, ROOT, 0, 0, &wide(&s));
            names.push(s);
        }
        let b = l.finish(Stamp::default(), &[]);
        let x = Index::open(&b).unwrap();
        for key in ["a", "ab", "abc", "cba", "aaaa", "bcabc", "ccccccccc", "d"] {
            let mut seen = Vec::new();
            x.each(key.as_bytes(), |i| seen.push(i));
            let want: Vec<usize> = (0..names.len()).filter(|i| names[*i].contains(key)).collect();
            assert_eq!(seen, want, "{key}");
        }
    }

    /// `UMBREON_NAMES=file cargo test --release -- --ignored speed --nocapture`: paths, one per line.
    #[test]
    #[ignore]
    fn speed() {
        extern crate std;
        use std::time::Instant;
        let text = std::fs::read_to_string(std::env::var("UMBREON_NAMES").unwrap()).unwrap();
        let t = Instant::now();
        let (mut l, mut dirs) = (List::default(), BTreeMap::from([(String::new(), ROOT)]));
        let mut rec = 100;
        for p in text.lines() {
            let mut from = 0;
            let mut up = ROOT;
            for (at, _) in p.match_indices('/').chain([(p.len(), "")]).filter(|m| m.0 > 0) {
                if let Some(d) = dirs.get(&p[..at]) {
                    up = *d;
                } else {
                    rec += 1;
                    l.push(rec, up, 16 * (at < p.len()) as u32, 0, &wide(&p[from..at].trim_start_matches('/')));
                    dirs.insert(p[..at].to_string(), rec);
                    up = rec;
                }
                from = at;
            }
        }
        std::println!("{} files read in {:?}", l.len(), t.elapsed());
        let t = Instant::now();
        let b = l.finish(Stamp::default(), &["home".into(), "rain".into()]);
        std::println!("list of {} KB made in {:?}", b.len() / 1024, t.elapsed());
        let d = [Disk::new('C', Index::open(&b).unwrap(), None)];
        for q in ["e", "re", "umbriel", "config toml", "umbreon worker", "windows.toml", "zzzzqq", "src main", "a b c"] {
            let t = Instant::now();
            let v = search(&d, q, 50);
            std::println!("{:>8.2} ms  {q:16} {} found", t.elapsed().as_secs_f64() * 1e3, v.len());
        }
    }
}
