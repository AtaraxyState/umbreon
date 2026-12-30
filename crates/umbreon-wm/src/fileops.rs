//! What the explorer does to files, the way Windows' Explorer does it: the clipboard holds them as the Explorer puts them there,
//! so that they go from one to the other, and Windows' own engine (`IFileOperation`) copies, moves, renames and throws away. It
//! shows its own progress and asks about names already taken, and Ctrl+Z in the Explorer undoes what was done here.
//!
//! Right-clicking shows Windows' own menu, with what other programs add to it.
use crate::sys;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::{null, null_mut};
use windows::Win32::Foundation::{HWND as WHWND, POINT as WPOINT};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::HMENU as WHMENU;
use windows::core::{Interface, PCSTR, PCWSTR};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Threading::CreateThread;
use windows_sys::Win32::UI::Shell::{DROPFILES, DragQueryFileW, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};

const CF_HDROP: u32 = 15;
const MOVE: u32 = 2;
const COPY: u32 = 1;
/// The verb and the folder are in wide letters (SEE_MASK_UNICODE).
const CMIC_MASK_UNICODE: u32 = 0x4000;

fn effect_format() -> u32 {
    unsafe { RegisterClipboardFormatW(sys::wide("Preferred DropEffect").as_ptr()) }
}

/// Puts `all` on the clipboard as files; `cut`: pasting moves them.
pub fn copy(h: HWND, all: &[String], cut: bool) -> bool {
    // DROPFILES, then each path in wide letters, an empty one at the end.
    let names: Vec<u16> = all.iter().flat_map(|p| p.encode_utf16().chain([0])).chain([0]).collect();
    let head = size_of::<DROPFILES>();
    unsafe {
        let g = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, head + names.len() * 2);
        if g.is_null() {
            return false;
        }
        let p = GlobalLock(g).cast::<u8>();
        let d = p.cast::<DROPFILES>();
        (*d).pFiles = head as u32;
        (*d).fWide = 1;
        core::ptr::copy_nonoverlapping(names.as_ptr().cast::<u8>(), p.add(head), names.len() * 2);
        GlobalUnlock(g);
        let e = GlobalAlloc(GMEM_MOVEABLE, 4);
        *GlobalLock(e).cast::<u32>() = if cut { MOVE } else { COPY };
        GlobalUnlock(e);
        if OpenClipboard(h) == 0 {
            GlobalFree(g);
            GlobalFree(e);
            return false;
        }
        EmptyClipboard();
        SetClipboardData(CF_HDROP, g);
        SetClipboardData(effect_format(), e);
        CloseClipboard();
    }
    true
}

/// The files on the clipboard, and whether they were cut.
fn clipped(h: HWND) -> Option<(Vec<String>, bool)> {
    unsafe {
        if OpenClipboard(h) == 0 {
            return None;
        }
        let d = GetClipboardData(CF_HDROP);
        let mut all = Vec::new();
        if !d.is_null() {
            let n = DragQueryFileW(d as HDROP, u32::MAX, null_mut(), 0);
            for i in 0..n {
                let mut b = [0u16; 1024];
                let len = DragQueryFileW(d as HDROP, i, b.as_mut_ptr(), 1024) as usize;
                all.push(String::from_utf16_lossy(&b[..len]));
            }
        }
        let e = GetClipboardData(effect_format());
        let cut = !e.is_null() && {
            let p = GlobalLock(e).cast::<u32>();
            let v = if p.is_null() { 0 } else { *p };
            GlobalUnlock(e);
            v & MOVE != 0
        };
        CloseClipboard();
        (!all.is_empty()).then_some((all, cut))
    }
}

/// What `IFileOperation` is asked to do.
enum Job {
    Copy(Vec<String>, String),
    Move(Vec<String>, String),
    Delete(Vec<String>, bool),
    Rename(String, String),
}

/// Pastes what the clipboard holds into `to`. Cut files that moved leave the clipboard, as in the Explorer.
pub fn paste(h: HWND, to: &str) {
    let Some((all, cut)) = clipped(h) else { return };
    run(h, if cut { Job::Move(all, to.into()) } else { Job::Copy(all, to.into()) });
    if cut {
        unsafe {
            if OpenClipboard(h) != 0 {
                EmptyClipboard();
                CloseClipboard();
            }
        }
    }
}

pub fn delete(h: HWND, all: Vec<String>, forever: bool) {
    run(h, Job::Delete(all, forever));
}

pub fn rename(h: HWND, path: String, to: String) {
    run(h, Job::Rename(path, to));
}

/// A new folder in `dir`, under a name not taken yet. Its name, once made.
pub fn new_folder(dir: &str) -> Option<String> {
    for n in 1..100 {
        let name = if n == 1 { String::from("New Folder") } else { alloc::format!("New Folder ({n})") };
        let p = sys::wide(&umbreon_ui::explorer::join(dir, &name));
        if unsafe { windows_sys::Win32::Storage::FileSystem::CreateDirectoryW(p.as_ptr(), null()) } != 0 {
            return Some(name);
        }
        if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            return None;
        }
    }
    None
}

/// On a thread of its own: Windows' engine shows its progress and its questions, and the window goes on meanwhile.
fn run(h: HWND, job: Job) {
    unsafe extern "system" fn work(p: *mut c_void) -> u32 {
        let (h, job) = *unsafe { Box::from_raw(p.cast::<(usize, Job)>()) };
        unsafe {
            let ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            if let Err(e) = perform(WHWND(h as _), job) {
                // Cancelled by the user: nothing to say.
                if e.code().0 as u32 != 0x8007_04C7 {
                    note!("fichiers : l'opération a échoué ({:#x})\r\n", e.code().0);
                }
            }
            if ok {
                CoUninitialize();
            }
        }
        0
    }
    let p = Box::into_raw(Box::new((h as usize, job)));
    unsafe {
        let t = CreateThread(null(), 0, Some(work), p.cast(), 0, null_mut());
        if t.is_null() {
            drop(Box::from_raw(p));
        } else {
            CloseHandle(t);
        }
    }
}

fn item(path: &str) -> windows::core::Result<IShellItem> {
    let w = sys::wide(path);
    unsafe { SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None) }
}

unsafe fn perform(owner: WHWND, job: Job) -> windows::core::Result<()> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOwnerWindow(owner)?;
        let undo = FOF_ALLOWUNDO | FOFX_ADDUNDORECORD;
        match job {
            Job::Copy(all, to) | Job::Move(all, to) if all.is_empty() || to.is_empty() => return Ok(()),
            Job::Copy(all, to) => {
                op.SetOperationFlags(undo | FOF_NOCONFIRMMKDIR)?;
                let to = item(&to)?;
                for p in &all {
                    // Into the same folder: Windows names it "- Copy".
                    op.CopyItem(&item(p)?, &to, PCWSTR::null(), None)?;
                }
            }
            Job::Move(all, to) => {
                op.SetOperationFlags(undo | FOF_NOCONFIRMMKDIR)?;
                let to = item(&to)?;
                for p in &all {
                    op.MoveItem(&item(p)?, &to, PCWSTR::null(), None)?;
                }
            }
            Job::Delete(all, forever) => {
                op.SetOperationFlags(if forever { FOF_WANTNUKEWARNING } else { undo | FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING })?;
                for p in &all {
                    op.DeleteItem(&item(p)?, None)?;
                }
            }
            Job::Rename(p, to) => {
                op.SetOperationFlags(undo)?;
                let w = sys::wide(&to);
                op.RenameItem(&item(&p)?, PCWSTR(w.as_ptr()), None)?;
            }
        }
        op.PerformOperations()
    }
}

/// What Windows' shell gives for these files of one folder (their menu, or what a drag carries), with the names it knows them
/// by, to be given back with `free`.
unsafe fn of_files<T: Interface>(h: WHWND, all: &[String]) -> windows::core::Result<Option<(T, Vec<*mut ITEMIDLIST>)>> {
    unsafe {
        let mut pidls = Vec::new();
        for p in all {
            let w = sys::wide(p);
            let mut id = null_mut();
            if SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut id, 0, None).is_ok() && !id.is_null() {
                pidls.push(id);
            }
        }
        if pidls.is_empty() {
            return Ok(None);
        }
        let parent: windows::core::Result<IShellFolder> = SHBindToParent(pidls[0], None);
        let lasts: Vec<*const ITEMIDLIST> = pidls.iter().map(|&p| ILFindLastID(p) as *const ITEMIDLIST).collect();
        match parent.and_then(|f| f.GetUIObjectOf::<T>(h, &lasts, None)) {
            Ok(o) => Ok(Some((o, pidls))),
            Err(e) => {
                free(pidls);
                Err(e)
            }
        }
    }
}

fn free(mut pidls: Vec<*mut ITEMIDLIST>) {
    pidls.drain(..).for_each(|p| unsafe { CoTaskMemFree(Some(p as *const c_void)) });
}

// ---- Dragging ----

/// Drags these out, to another folder, the desktop or any program that takes files. Returns once they are dropped.
pub fn drag(h: HWND, all: &[String]) {
    unsafe {
        match of_files::<windows::Win32::System::Com::IDataObject>(WHWND(h as _), all) {
            Ok(Some((data, pidls))) => {
                use windows::Win32::System::Ole::{DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, IDropSource};
                let r = SHDoDragDrop(Some(WHWND(h as _)), &data, None::<&IDropSource>, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK);
                if let Err(e) = r {
                    // DRAGDROP_S_CANCEL and DROP are not failures.
                    if e.code().0 < 0 {
                        note!("explorateur : glisser impossible ({:#x})\r\n", e.code().0);
                    }
                }
                free(pidls);
            }
            Ok(None) => {}
            Err(e) => note!("explorateur : glisser impossible ({:#x})\r\n", e.code().0),
        }
    }
}

/// Files dropped on the window by another program: their paths, and the point of the window they were dropped at.
pub fn dropped(d: WPARAM) -> (Vec<String>, i32, i32) {
    let d = d as HDROP;
    let mut all = Vec::new();
    let mut p = POINT { x: 0, y: 0 };
    unsafe {
        let n = DragQueryFileW(d, u32::MAX, null_mut(), 0);
        for i in 0..n {
            let mut b = [0u16; 1024];
            let len = DragQueryFileW(d, i, b.as_mut_ptr(), 1024) as usize;
            all.push(String::from_utf16_lossy(&b[..len]));
        }
        windows_sys::Win32::UI::Shell::DragQueryPoint(d, &mut p);
        windows_sys::Win32::UI::Shell::DragFinish(d);
    }
    (all, p.x, p.y)
}

/// Dropped files go into `to`: moved on the same disk, copied to another, as in the Explorer; Ctrl copies, Shift moves.
pub fn drop_into(h: HWND, all: Vec<String>, to: String) {
    let key = |k: u16| unsafe { GetKeyState(k as i32) } < 0;
    let disk = |p: &str| p.get(..2).map(|d| d.to_ascii_lowercase());
    let here = all.iter().all(|p| disk(p) == disk(&to));
    // Into the folder they are in, or into themselves: nothing to do.
    let all: Vec<String> = all.into_iter().filter(|p| umbreon_ui::explorer::parent(p).as_deref() != Some(to.as_str()) && *p != to).collect();
    if all.is_empty() {
        return;
    }
    let moving = if key(VK_CONTROL) { false } else { key(VK_SHIFT) || here };
    run(h, if moving { Job::Move(all, to) } else { Job::Copy(all, to) });
}

// ---- Windows' menu ----

/// The menu shown, which some of its parts ("Open with", "Send to") draw themselves.
static mut SHOWN: Option<IContextMenu3> = None;

/// While the menu is up: what is for it goes to it. True when it was.
pub fn menu_message(m: u32, wp: WPARAM, lp: LPARAM, out: &mut LRESULT) -> bool {
    let Some(c) = (unsafe { (*(&raw const SHOWN)).as_ref() }) else { return false };
    if !matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR | WM_MENUSELECT) {
        return false;
    }
    let mut r = windows::Win32::Foundation::LRESULT(0);
    let ok = unsafe { c.HandleMenuMsg2(m, windows::Win32::Foundation::WPARAM(wp), windows::Win32::Foundation::LPARAM(lp), Some(&mut r)) }.is_ok();
    *out = r.0;
    ok && m != WM_MENUSELECT
}

/// What was chosen in the menu, when it is ours to do.
pub enum Chosen {
    Nothing,
    Rename,
}

/// Windows' menu for `all`, files of the folder `dir`, or for `dir` itself when there are none, at the point `x`, `y` of the
/// screen.
pub fn menu(h: HWND, all: &[String], dir: &str, x: i32, y: i32, more: bool) -> Chosen {
    match unsafe { show(WHWND(h as _), all, dir, x, y, more) } {
        Ok(c) => c,
        Err(e) => {
            note!("explorateur : pas de menu ({:#x})\r\n", e.code().0);
            Chosen::Nothing
        }
    }
}

unsafe fn show(h: WHWND, all: &[String], dir: &str, x: i32, y: i32, more: bool) -> windows::core::Result<Chosen> {
    unsafe {
        let (menu, pidls): (IContextMenu, Vec<*mut ITEMIDLIST>) = if all.is_empty() {
            // The folder's own: "New", "Paste", "View"…
            let folder: IShellFolder = item(dir)?.BindToHandler(None, &BHID_SFObject)?;
            (folder.CreateViewObject(h)?, Vec::new())
        } else {
            match of_files::<IContextMenu>(h, all)? {
                Some(m) => m,
                None => return Ok(Chosen::Nothing),
            }
        };
        let popup = CreatePopupMenu();
        const FIRST: u32 = 1;
        let mut flags = CMF_NORMAL | CMF_EXPLORE | CMF_CANRENAME;
        if more {
            flags |= CMF_EXTENDEDVERBS;
        }
        let _ = menu.QueryContextMenu(WHMENU(popup as _), 0, FIRST, 0x7FFF, flags);
        SHOWN = menu.cast::<IContextMenu3>().ok();
        // A menu whose window is not in front closes at once (Windows' own advice for TrackPopupMenu).
        SetForegroundWindow(h.0 as HWND);
        let cmd = TrackPopupMenuEx(popup, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, h.0 as HWND, null());
        PostMessageW(h.0 as HWND, WM_NULL, 0, 0);
        SHOWN = None;
        let mut chosen = Chosen::Nothing;
        if cmd >= FIRST as i32 {
            let n = (cmd as u32 - FIRST) as usize;
            // Renaming happens in our list, which Windows' menu knows nothing of.
            let mut verb = [0u16; 64];
            let named = menu.GetCommandString(n, GCS_VERBW, None, windows::core::PSTR(verb.as_mut_ptr().cast()), 64).is_ok();
            let verb = if named { sys::narrow(&verb) } else { String::new() };
            if verb.eq_ignore_ascii_case("rename") {
                chosen = Chosen::Rename;
            } else {
                let d = sys::wide(dir);
                let info = CMINVOKECOMMANDINFOEX {
                    cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                    fMask: CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE,
                    hwnd: h,
                    lpVerb: PCSTR(n as *const u8),
                    lpVerbW: PCWSTR(n as *const u16),
                    lpDirectoryW: PCWSTR(d.as_ptr()),
                    nShow: SW_SHOWNORMAL,
                    ptInvoke: WPOINT { x, y },
                    ..Default::default()
                };
                if let Err(e) = menu.InvokeCommand((&raw const info).cast()) {
                    if e.code().0 as u32 != 0x8007_04C7 {
                        note!("explorateur : commande du menu refusée ({:#x})\r\n", e.code().0);
                    }
                }
            }
        }
        DestroyMenu(popup);
        free(pidls);
        Ok(chosen)
    }
}
