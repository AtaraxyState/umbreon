//! Pictures from files, whatever their kind: Windows decodes them. They come out just as big as they are shown.
use crate::sys;
use alloc::vec::Vec;
use core::ptr::{null, null_mut};
use umbreon_ui::canvas::Picture;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::*;
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, GENERIC_READ, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::*;

pub enum From<'a> {
    File(&'a [u16]),
    Bytes(&'a [u8]),
}

fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Fills `w` × `h` with the middle of the picture.
pub fn cover(from: From, w: i32, h: i32) -> Option<Picture> {
    decode(from, w, h).ok()
}

fn decode(from: From, w: i32, h: i32) -> Result<Picture> {
    unsafe {
        let f = factory()?;
        let stream = f.CreateStream()?;
        let d = match from {
            From::File(p) => f.CreateDecoderFromFilename(PCWSTR(p.as_ptr()), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand)?,
            From::Bytes(b) => {
                stream.InitializeFromMemory(b)?;
                f.CreateDecoderFromStream(&stream, null(), WICDecodeMetadataCacheOnDemand)?
            }
        };
        let frame = d.GetFrame(0)?;
        let (mut fw, mut fh) = (0, 0);
        frame.GetSize(&mut fw, &mut fh)?;
        let k = (w as f64 / fw as f64).max(h as f64 / fh as f64);
        let (sw, sh) = (((fw as f64 * k + 0.5) as u32).max(w as u32), ((fh as f64 * k + 0.5) as u32).max(h as u32));
        let s = f.CreateBitmapScaler()?;
        s.Initialize(&frame, sw, sh, WICBitmapInterpolationModeFant)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&s, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut px: Vec<u32> = Vec::new();
        px.resize((w * h) as usize, 0);
        let part = WICRect { X: (sw as i32 - w) / 2, Y: (sh as i32 - h) / 2, Width: w, Height: h };
        c.CopyPixels(&part, w as u32 * 4, core::slice::from_raw_parts_mut(px.as_mut_ptr().cast(), px.len() * 4))?;
        Ok(Picture { w, h, px })
    }
}

/// The whole picture, no larger than this and no larger than it is.
pub fn within(path: &[u16], w: i32, h: i32) -> Option<Picture> {
    let (fw, fh) = size(path).ok()?;
    let k = (w as f64 / fw as f64).min(h as f64 / fh as f64).min(1.0);
    cover(From::File(path), ((fw as f64 * k + 0.5) as i32).max(1), ((fh as f64 * k + 0.5) as i32).max(1))
}

pub fn size(path: &[u16]) -> Result<(u32, u32)> {
    unsafe {
        let d = factory()?.CreateDecoderFromFilename(PCWSTR(path.as_ptr()), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let (mut w, mut h) = (0, 0);
        d.GetFrame(0)?.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 { Err(Error::empty()) } else { Ok((w, h)) }
    }
}

/// Gives a picture row after row, whatever is seen through it: a large one is never there as a whole.
pub fn rows<T>(path: &[u16], begin: impl FnOnce(usize, usize) -> T, row: impl FnMut(&mut T, &[u32])) -> Option<T> {
    read(path, begin, row).ok()
}

fn read<T>(path: &[u16], begin: impl FnOnce(usize, usize) -> T, mut row: impl FnMut(&mut T, &[u32])) -> Result<T> {
    const STEP: u32 = 64;
    unsafe {
        let f = factory()?;
        let frame = f.CreateDecoderFromFilename(PCWSTR(path.as_ptr()), None, windows::Win32::Foundation::GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (mut w, mut h) = (0, 0);
        c.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 {
            return Err(Error::empty());
        }
        let mut t = begin(w as usize, h as usize);
        let mut px: Vec<u32> = alloc::vec![0; (w * STEP.min(h)) as usize];
        for y in (0..h).step_by(STEP as usize) {
            let n = STEP.min(h - y);
            let part = WICRect { X: 0, Y: y as i32, Width: w as i32, Height: n as i32 };
            let px = &mut px[..(w * n) as usize];
            c.CopyPixels(&part, w * 4, core::slice::from_raw_parts_mut(px.as_mut_ptr().cast(), px.len() * 4))?;
            px.chunks_exact(w as usize).for_each(|r| row(&mut t, r));
        }
        Ok(t)
    }
}

/// When a file was last written, None if it is not there.
pub fn written(path: &[u16]) -> Option<u64> {
    unsafe {
        let f = CreateFileW(path.as_ptr(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, null(), OPEN_EXISTING, 0, null_mut());
        if f == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut t = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let ok = GetFileTime(f, null_mut(), null_mut(), &mut t) != 0;
        CloseHandle(f);
        ok.then_some((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64)
    }
}

/// Like `cover`, but remembers the last one made under this name: decoding a big picture takes a tenth of a second.
pub fn kept(path: &[u16], w: i32, h: i32, name: &str) -> Option<Picture> {
    made(path, w, h, name, 0, |p| p)
}

/// What a kept picture was made from. `mark` stands for whatever was done to it.
fn head(path: &[u16], w: i32, h: i32, mark: u64) -> Option<[u64; 3]> {
    let hash = path.iter().fold(0xCBF2_9CE4_8422_2325 ^ mark, |h, c| (h ^ *c as u64).wrapping_mul(0x100_0000_01B3));
    Some([hash, written(path)?, (w as u64) << 32 | h as u64])
}

/// The one kept under this name, if it still is that picture.
pub fn ready(path: &[u16], w: i32, h: i32, name: &str, mark: u64) -> Option<Picture> {
    let head = head(path, w, h, mark)?;
    let b = sys::map(&sys::local(name))?;
    let same = b.len() == 24 + (w * h) as usize * 4 && head.iter().enumerate().all(|(n, v)| b[n * 8..n * 8 + 8] == v.to_le_bytes());
    let p = same.then(|| Picture { w, h, px: b[24..].chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() });
    sys::unmap(b);
    p
}

/// The same, made if need be: `change` has the last word on it.
pub fn made(path: &[u16], w: i32, h: i32, name: &str, mark: u64, change: impl FnOnce(Picture) -> Picture) -> Option<Picture> {
    if let Some(p) = ready(path, w, h, name, mark) {
        return Some(p);
    }
    let (head, at) = (head(path, w, h, mark)?, sys::local(name));
    let p = change(cover(From::File(path), w, h)?);
    let mut b: Vec<u8> = Vec::with_capacity(24 + p.px.len() * 4);
    head.iter().for_each(|v| b.extend(v.to_le_bytes()));
    p.px.iter().for_each(|v| b.extend(v.to_le_bytes()));
    sys::write_bytes(&at, &b);
    Some(p)
}

/// As a file, whole: a png.
pub fn save(path: &[u16], p: &Picture) -> bool {
    encode(path, p).is_ok()
}

fn encode(path: &[u16], p: &Picture) -> Result<()> {
    unsafe {
        let f = factory()?;
        let s = f.CreateStream()?;
        s.InitializeFromFilename(PCWSTR(path.as_ptr()), windows::Win32::Foundation::GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(&GUID_ContainerFormatPng, null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let (mut frame, mut set) = (None, None);
        e.CreateNewFrame(&mut frame, &mut set)?;
        let frame = frame.ok_or(Error::empty())?;
        frame.Initialize(None)?;
        frame.SetSize(p.w as u32, p.h as u32)?;
        frame.WriteSource(&plain(&f, p)?, null())?;
        frame.Commit()?;
        e.Commit()
    }
}

/// The size a png says it has.
pub fn shape(png: &[u8]) -> Option<(u32, u32)> {
    let n = |at: usize| Some(u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?));
    let size = (n(16)?, n(20)?);
    (png.starts_with(b"\x89PNG\r\n\x1a\n") && size.0 > 0 && size.1 > 0).then_some(size)
}

/// A bitmap as the clipboard has them, without the head a file has, as a png.
pub fn png(dib: &[u8]) -> Option<Vec<u8>> {
    let n = |at: usize| Some(u32::from_le_bytes(dib.get(at..at + 4)?.try_into().ok()?));
    let (head, bits, how, colours) = (n(0)?, n(12)? >> 16, n(16)?, n(32)?);
    // Masks follow the shortest head, then the colours of those that have few.
    let masks = if head == 40 { [0, 0, 0, 12, 0, 0, 16].get(how as usize).copied().unwrap_or(0) } else { 0 };
    let colours = if bits <= 8 && colours == 0 { 1 << bits } else { colours.min(256) };
    let mut b: Vec<u8> = Vec::with_capacity(dib.len() + 14);
    b.extend(b"BM");
    [dib.len() as u32 + 14, 0, 14 + head + masks + 4 * colours].iter().for_each(|v| b.extend(v.to_le_bytes()));
    b.extend(dib);
    packed(&b).ok()
}

fn packed(file: &[u8]) -> Result<Vec<u8>> {
    unsafe {
        let f = factory()?;
        let from = f.CreateStream()?;
        from.InitializeFromMemory(file)?;
        let frame = f.CreateDecoderFromStream(&from, null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        squeezed(&f, &frame.cast()?, file.len())
    }
}

/// Writes a picture as a jpeg. `quality`: of 100.
pub fn jpeg(p: &Picture, path: &[u16], quality: f32) -> bool {
    let make = || unsafe {
        let f = factory()?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&plain(&f, p)?, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let to = f.CreateStream()?;
        to.InitializeFromFilename(PCWSTR(path.as_ptr()), windows::Win32::Foundation::GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(&GUID_ContainerFormatJpeg, null())?;
        e.Initialize(&to, WICBitmapEncoderNoCache)?;
        let (mut page, mut set) = (None, None);
        e.CreateNewFrame(&mut page, &mut set)?;
        let page = page.ok_or(Error::empty())?;
        if let Some(set) = &set {
            let mut name = sys::wide("ImageQuality");
            let what = StructuredStorage::PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
            set.Write(1, &what, &windows::Win32::System::Variant::VARIANT::from((quality / 100.0).clamp(0.01, 1.0)))?;
        }
        page.Initialize(set.as_ref())?;
        page.WriteSource(&c, null())?;
        page.Commit()?;
        e.Commit()
    };
    make().is_ok()
}

/// A picture as a png, without see-through parts if it has none.
pub fn pack(p: &Picture) -> Option<Vec<u8>> {
    let whole = p.px.iter().all(|c| c >> 24 == 255);
    let make = || unsafe {
        let f = factory()?;
        let b = plain(&f, p)?;
        let c = f.CreateFormatConverter()?;
        let kind = if whole { &GUID_WICPixelFormat24bppBGR } else { &GUID_WICPixelFormat32bppBGRA };
        c.Initialize(&b, kind, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        squeezed(&f, &c.cast()?, p.px.len() * 4)
    };
    make().ok()
}

fn plain(f: &IWICImagingFactory, p: &Picture) -> Result<IWICBitmap> {
    unsafe {
        let bytes = core::slice::from_raw_parts(p.px.as_ptr().cast(), p.px.len() * 4);
        f.CreateBitmapFromMemory(p.w as u32, p.h as u32, &GUID_WICPixelFormat32bppPBGRA, p.w as u32 * 4, bytes)
    }
}

/// The same picture at another size.
pub fn scaled(p: &Picture, w: i32, h: i32) -> Option<Picture> {
    let make = || unsafe {
        let f = factory()?;
        let s = f.CreateBitmapScaler()?;
        s.Initialize(&plain(&f, p)?, w as u32, h as u32, WICBitmapInterpolationModeFant)?;
        let mut px: Vec<u32> = Vec::new();
        px.resize((w * h) as usize, 0);
        s.CopyPixels(null(), w as u32 * 4, core::slice::from_raw_parts_mut(px.as_mut_ptr().cast(), px.len() * 4))?;
        Result::Ok(Picture { w, h, px })
    };
    make().ok()
}

/// `size`: how many bytes it takes as it is.
fn squeezed(f: &IWICImagingFactory, from: &IWICBitmapSource, size: usize) -> Result<Vec<u8>> {
    unsafe {
        // What cannot be made smaller hardly gets larger.
        let mut out: Vec<u8> = Vec::new();
        out.resize(size + size / 50 + 65536, 0);
        let to = f.CreateStream()?;
        to.InitializeFromMemory(&out)?;
        let e = f.CreateEncoder(&GUID_ContainerFormatPng, null())?;
        e.Initialize(&to, WICBitmapEncoderNoCache)?;
        let (mut page, mut set) = (None, None);
        e.CreateNewFrame(&mut page, &mut set)?;
        let page = page.ok_or(Error::empty())?;
        page.Initialize(None)?;
        page.WriteSource(from, null())?;
        page.Commit()?;
        e.Commit()?;
        drop((page, e, to));
        // It ends after the part called IEND: each has its length, its name, what it holds and a sum.
        let mut at = 8;
        while let Some(p) = out.get(at..at + 8) {
            let end = at + 12 + u32::from_be_bytes([p[0], p[1], p[2], p[3]]) as usize;
            if &p[4..] == b"IEND" {
                out.truncate(end);
                out.shrink_to_fit();
                return Ok(out);
            }
            at = end;
        }
        Err(Error::empty())
    }
}

/// And back, for the programs that only know those.
pub fn dib(png: &[u8]) -> Option<Vec<u8>> {
    let (w, h) = shape(png)?;
    let p = cover(From::Bytes(png), w as i32, h as i32)?;
    let mut b: Vec<u8> = Vec::with_capacity(40 + p.px.len() * 4);
    [40, w, h, 32 << 16 | 1, 0, w * h * 4, 0, 0, 0, 0].iter().for_each(|v: &u32| b.extend(v.to_le_bytes()));
    // The last row first.
    p.px.chunks_exact(w as usize).rev().flatten().for_each(|v| b.extend(v.to_le_bytes()));
    Some(b)
}
