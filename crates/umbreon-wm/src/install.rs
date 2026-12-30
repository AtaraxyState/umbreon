//! `--install`: puts Umbreon on this PC and has Windows start it with the session. There are two ways, and it asks which one
//! unless told (`--install admin`, `--install user`):
//! - with administrator rights: in Program Files, where only an administrator can change it. A scheduled task is the one way to
//!   start with these rights without a question at each start;
//! - for the user alone, without these rights: with the user's own programs, started like any of them by the `Run` key.
//!
//! Only one of the two is there at a time. `--remove` takes it all away. The user's settings live in %APPDATA%\umbreon; the only
//! one touched is `admin`, which has to say the same as the way chosen.
//!
//! `umbreon-setup.exe` is this same program: under that name it installs, and all it needs is inside. `quiet` after either says
//! nothing, asks nothing and starts nothing; what went wrong is then in %LOCALAPPDATA%\Umbreon\setup.log.
use crate::sys::{self, narrow, wide};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ptr::{null, null_mut};
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use umbreon_win::rt;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::ApplicationInstallationAndServicing::*;
use windows_sys::Win32::System::Com::CoInitializeEx;
use windows_sys::Win32::System::Environment::GetEnvironmentVariableW;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::{GetSystemDirectoryW, GetTickCount64};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const EXE: &str = "umbreon.exe";
/// A program replaced while it ran.
const OLD: &str = "umbreon-ancien";
/// In "Installed apps".
const LISTED: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Umbreon";
/// The programs Windows starts with the session of this user, and what the user turned off among them in Windows' settings.
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const TURNED: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
/// What goes with the program, when it is there.
const GUIDE: &str = "LISEZMOI.txt";
const LICENCES: &str = include_str!(concat!(env!("OUT_DIR"), "/LICENCES.txt"));
const HOME: &str = "https://github.com/AtaraxyState/umbreon";
const RUNS: (&str, &str) = ("Umbreon tourne encore. Quitte-le avec Win+Échap puis recommence.", "Umbreon is still running. Leave it with Win+Esc, then try again.");

static QUIET: AtomicBool = AtomicBool::new(false);

fn quiet() -> bool {
    QUIET.load(Relaxed)
}

/// Is "quiet" among these words? What is left of them.
fn quietly(how: &str) -> &str {
    let rest = how.trim().strip_suffix("quiet");
    QUIET.store(rest.is_some(), Relaxed);
    rest.unwrap_or(how).trim()
}

/// Runs under the installer's name, however the browser numbered it: "umbreon-setup (1).exe".
pub fn setup() -> bool {
    let mut p = [0u16; 600];
    let n = rt::exe(&mut p);
    narrow(&p[..n]).rsplit('\\').next().unwrap_or("").to_ascii_lowercase().starts_with("umbreon-setup")
}

fn say(text: &str, how: u32) -> i32 {
    if quiet() {
        sys::write(&sys::local("setup.log"), text);
        return 0;
    }
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), w!("Umbreon"), how | MB_SETFOREGROUND) }
}

fn variable(name: *const u16) -> Option<String> {
    let mut b = [0u16; 400];
    let n = unsafe { GetEnvironmentVariableW(name, b.as_mut_ptr(), 400) } as usize;
    (1..400).contains(&n).then(|| narrow(&b[..n]))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Way {
    /// With administrator rights.
    Admin,
    /// For this user alone, without them.
    User,
}

impl Way {
    /// C:\Program Files\Umbreon, or C:\Users\…\AppData\Local\Programs\Umbreon.
    fn folder(self) -> Option<String> {
        match self {
            Way::Admin => variable(w!("ProgramFiles")).map(|p| format!("{p}\\Umbreon")),
            Way::User => variable(w!("LOCALAPPDATA")).map(|p| format!("{p}\\Programs\\Umbreon")),
        }
    }
    fn shortcut(self) -> Option<String> {
        let menu = variable(if self == Way::Admin { w!("ProgramData") } else { w!("APPDATA") })?;
        Some(format!("{menu}\\Microsoft\\Windows\\Start Menu\\Programs\\Umbreon.lnk"))
    }
    fn root(self) -> HKEY {
        if self == Way::Admin { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER }
    }
    fn listed(self) -> bool {
        sys::registry(self.root(), LISTED, "InstallLocation").is_some()
    }
    /// Installed this way, even if only a part of it is left.
    fn there(self) -> bool {
        self.listed() || self.folder().is_some_and(|f| exists(&format!("{f}\\{EXE}"))) || self == Way::Admin && at_logon().is_some()
    }
}

fn exists(path: &str) -> bool {
    unsafe { GetFileAttributesW(wide(path).as_ptr()) != INVALID_FILE_ATTRIBUTES }
}

/// The folder this program runs from.
fn here() -> String {
    let b = sys::beside("");
    narrow(&b[..b.len().saturating_sub(2)])
}

/// How the copy that runs was installed. None when it was not.
pub fn installed() -> Option<Way> {
    let here = here();
    [Way::Admin, Way::User].into_iter().find(|w| w.folder().is_some_and(|f| f.eq_ignore_ascii_case(&here)))
}

/// A program of Windows itself, by its full path, without a window. Its exit code.
fn run(program: &str, args: &str, wait: bool) -> u32 {
    unsafe {
        let mut dir = [0u16; 300];
        let n = GetSystemDirectoryW(dir.as_mut_ptr(), 300) as usize;
        let dir = narrow(&dir[..n]);
        let (file, mut line) = (wide(&format!("{dir}\\{program}")), wide(&format!("\"{dir}\\{program}\" {args}")));
        let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..core::mem::zeroed() };
        let mut pi: PROCESS_INFORMATION = core::mem::zeroed();
        if CreateProcessW(file.as_ptr(), line.as_mut_ptr(), null(), null(), 0, CREATE_NO_WINDOW, null(), wide(&dir).as_ptr(), &si, &mut pi) == 0 {
            return GetLastError().max(1);
        }
        let mut code = 0;
        if wait {
            WaitForSingleObject(pi.hProcess, 15_000);
            GetExitCodeProcess(pi.hProcess, &mut code);
        }
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
        code
    }
}

/// Starts the copy in Program Files the way Windows does, without a question. False when that is not possible.
pub fn start() -> bool {
    run("schtasks.exe", "/run /tn Umbreon", true) == 0
}

/// Who a process belongs to, as Windows writes it: S-1-5-21-…
fn owner(process: HANDLE) -> Option<String> {
    unsafe {
        let mut t = null_mut();
        if process.is_null() || OpenProcessToken(process, TOKEN_QUERY, &mut t) == 0 {
            return None;
        }
        let (mut b, mut n) = ([0u64; 32], 0);
        let ok = GetTokenInformation(t, TokenUser, b.as_mut_ptr().cast(), size_of_val(&b) as u32, &mut n) != 0;
        CloseHandle(t);
        let mut s = null_mut();
        if !ok || ConvertSidToStringSidW((*b.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut s) == 0 {
            return None;
        }
        let n = (0..).take_while(|i| *s.add(*i) != 0).count();
        let text = narrow(core::slice::from_raw_parts(s, n));
        LocalFree(s.cast());
        Some(text)
    }
}

/// Who is in front of the screen.
fn user() -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), &mut pid);
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        let o = owner(p);
        CloseHandle(p);
        o
    }
}

/// Has the Umbreon that runs leave, and waits until everything is back in its place.
fn stop() -> bool {
    unsafe {
        sys::send("session-quit skip-confirmation");
        for _ in 0..100 {
            let m = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, w!("Local\\UmbreonWm"));
            // Any other error: it is there, with administrator rights we do not have.
            if m.is_null() && GetLastError() == ERROR_FILE_NOT_FOUND {
                return true;
            }
            if !m.is_null() {
                CloseHandle(m);
            }
            Sleep(100);
        }
        false
    }
}

fn write(path: &str, bytes: &[u8]) -> bool {
    unsafe {
        let f = CreateFileW(wide(path).as_ptr(), FILE_GENERIC_WRITE, 0, null(), CREATE_ALWAYS, 0, null_mut());
        if f == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut n = 0;
        let ok = WriteFile(f, bytes.as_ptr(), bytes.len() as u32, &mut n, null_mut()) != 0 && n as usize == bytes.len();
        CloseHandle(f);
        ok
    }
}

/// Files of `dir` whose name ends with `end`.
fn files(dir: &str, end: &str) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let mut d: WIN32_FIND_DATAW = core::mem::zeroed();
        let f = FindFirstFileW(wide(&format!("{dir}\\*{end}")).as_ptr(), &mut d);
        if f == INVALID_HANDLE_VALUE {
            return out;
        }
        loop {
            let n = d.cFileName.iter().position(|c| *c == 0).unwrap_or(0);
            if d.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
                out.push(narrow(&d.cFileName[..n]));
            }
            if FindNextFileW(f, &mut d) == 0 {
                break;
            }
        }
        FindClose(f);
    }
    out
}

/// The task as Windows wants it written. What it does by itself is all wrong for this: it would stop us after three days, not
/// start us on battery, and give us less of the processor than the programs we arrange.
fn task(user: &str, exe: &str, on: bool) -> Vec<u8> {
    let exe = exe.replace('&', "&amp;").replace('<', "&lt;");
    let xml = format!(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\
<RegistrationInfo><Description>Umbreon</Description></RegistrationInfo>\
<Triggers><LogonTrigger><Enabled>{on}</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>\
<Principals><Principal id=\"Author\"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>\
<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\
<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><AllowStartOnDemand>true</AllowStartOnDemand><Enabled>true</Enabled>\
<ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>4</Priority></Settings>\
<Actions Context=\"Author\"><Exec><Command>{exe}</Command></Exec></Actions></Task>"
    );
    xml.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// What the task that Windows keeps says of the start with the session, if there is one.
fn at_logon() -> Option<bool> {
    let mut dir = [0u16; 300];
    let n = unsafe { GetSystemDirectoryW(dir.as_mut_ptr(), 300) } as usize;
    let b = sys::map(&wide(&format!("{}\\Tasks\\Umbreon", narrow(&dir[..n]))))?;
    let t: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let t = String::from_utf16_lossy(&t);
    let part = t.split("<LogonTrigger>").nth(1)?.split("</LogonTrigger>").next()?;
    Some(!part.contains("<Enabled>false"))
}

/// Puts this program on the user's own list of what starts with the session, or takes ours off it.
fn on_list(exe: Option<&str>) -> bool {
    unsafe {
        let mut k = null_mut();
        if RegCreateKeyExW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), 0, null(), 0, KEY_SET_VALUE, null(), &mut k, null_mut()) != 0 {
            return false;
        }
        let e = match exe {
            Some(exe) => {
                let v = wide(&format!("\"{exe}\""));
                RegSetValueExW(k, w!("Umbreon"), 0, REG_SZ, v.as_ptr().cast(), v.len() as u32 * 2)
            }
            None => RegDeleteValueW(k, w!("Umbreon")),
        };
        RegCloseKey(k);
        e == 0 || exe.is_none() && e == ERROR_FILE_NOT_FOUND
    }
}

fn is_on_list() -> bool {
    sys::registry(HKEY_CURRENT_USER, RUN, "Umbreon").is_some()
}

/// Turned off by the user in Windows' settings or the Task Manager. It stays on the list then, and that choice is not ours to
/// undo.
fn turned_off() -> bool {
    let (mut b, mut n) = ([0u8; 32], 32);
    let e = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(TURNED).as_ptr(), w!("Umbreon"), RRF_RT_REG_BINARY, null_mut(), b.as_mut_ptr().cast(), &mut n) };
    e == 0 && n > 0 && b[0] & 1 == 1
}

/// Does Windows start it with the session?
pub fn starts() -> bool {
    match installed() {
        Some(Way::Admin) => at_logon() == Some(true),
        Some(Way::User) => is_on_list() && !turned_off(),
        None => false,
    }
}

/// Has Windows start this copy with the session, or no longer. The error is for the user.
fn follow(on: bool) -> Result<(), &'static str> {
    let exe = format!("{}\\{EXE}", here());
    match installed() {
        // The task stays: it is also how we start again without a question.
        Some(Way::Admin) => {
            let refused = "Windows refused to change the task";
            let me = user().ok_or(refused)?;
            let xml = narrow(&sys::local("task.xml"));
            let made = write(&xml, &task(&me, &exe, on)) && run("schtasks.exe", &format!("/create /f /tn Umbreon /xml \"{xml}\""), true) == 0;
            unsafe { DeleteFileW(wide(&xml).as_ptr()) };
            if made { Ok(()) } else { Err(refused) }
        }
        Some(Way::User) if !on_list(on.then_some(&exe)) => Err("Windows refused to change its list of startup apps"),
        Some(Way::User) if on && turned_off() => Err("Umbreon is turned off in Windows: Settings > Apps > Startup"),
        Some(Way::User) => Ok(()),
        None => Err("Umbreon has to be installed first: run the installer"),
    }
}

/// Windows starts it with the session from now on, or no longer.
pub fn with_session(on: bool) {
    crate::later::run(
        move || follow(on),
        move |done| {
            if let Err(why) = done {
                umbreon_ui::settings::mirror(umbreon_ui::prefs::S::AtStart, umbreon_ui::prefs::Value::On(!on));
                crate::options::touch();
                crate::inbox::own_urgent("Start with Windows", why);
            }
        },
    );
}

fn link(to: &str, exe: &str, dir: &str) -> windows::core::Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(exe))?;
        l.SetWorkingDirectory(&HSTRING::from(dir))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(to), true)
    }
}

/// Puts it in "Installed apps", from where it can be removed.
fn list(way: Way, dir: &str, size: u32) -> bool {
    unsafe {
        let mut k = null_mut();
        if RegCreateKeyExW(way.root(), wide(LISTED).as_ptr(), 0, null(), 0, KEY_SET_VALUE, null(), &mut k, null_mut()) != 0 {
            return false;
        }
        let words = [
            (w!("DisplayName"), String::from("Umbreon")),
            (w!("DisplayVersion"), env!("CARGO_PKG_VERSION").into()),
            (w!("InstallLocation"), dir.into()),
            (w!("DisplayIcon"), format!("{dir}\\{EXE}")),
            (w!("UninstallString"), format!("\"{dir}\\{EXE}\" --remove")),
            (w!("QuietUninstallString"), format!("\"{dir}\\{EXE}\" --remove quiet")),
            (w!("Publisher"), "AtaraxyState".into()),
            (w!("URLInfoAbout"), HOME.into()),
        ];
        for (name, v) in &words {
            let v = wide(v);
            RegSetValueExW(k, *name, 0, REG_SZ, v.as_ptr().cast(), v.len() as u32 * 2);
        }
        for (name, v) in [(w!("NoModify"), 1u32), (w!("NoRepair"), 1), (w!("EstimatedSize"), size)] {
            RegSetValueExW(k, name, 0, REG_DWORD, (&raw const v).cast(), 4);
        }
        RegCloseKey(k);
        true
    }
}

/// Starts again as administrator when needed. Some(code): nothing more to do here.
fn rights(arg: &str) -> Option<u32> {
    if sys::is_admin() {
        return None;
    }
    if quiet() {
        // Whoever runs it this way wants to know how it ended.
        return Some(elevated(&format!("{arg} quiet")).unwrap_or(1));
    }
    let mut p = [0u16; 600];
    rt::exe(&mut p);
    Some(unsafe { ShellExecuteW(null_mut(), w!("runas"), p.as_ptr(), wide(arg).as_ptr(), null(), SW_SHOWNORMAL) as isize <= 32 } as u32)
}

/// Runs this program as administrator with these arguments, until it ends. Its exit code, or None when the user says no.
fn elevated(args: &str) -> Option<u32> {
    let mut p = [0u16; 600];
    rt::exe(&mut p);
    let args = wide(args);
    unsafe {
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: p.as_ptr(),
            lpParameters: args.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..core::mem::zeroed()
        };
        if ShellExecuteExW(&mut i) == 0 || i.hProcess.is_null() {
            return None;
        }
        let mut code = 1;
        WaitForSingleObject(i.hProcess, 60_000);
        GetExitCodeProcess(i.hProcess, &mut code);
        CloseHandle(i.hProcess);
        Some(code)
    }
}

/// Which of the two ways. None: neither.
fn choose() -> Option<Way> {
    let title = format!("{} {}", sys::either("Installer Umbreon", "Install Umbreon"), env!("CARGO_PKG_VERSION"));
    let admin = sys::either(
        "Avec les droits administrateur\nWindows demande l'autorisation une fois. Les raccourcis et la souris marchent aussi quand une fenêtre administrateur, \
comme le Gestionnaire des tâches, est devant.",
        "With administrator rights\nWindows asks once. Shortcuts and the mouse also work when an administrator window, such as the Task Manager, is in front.",
    );
    let user = sys::either(
        "Pour ce compte seulement\nSans aucun droit administrateur. Quand une fenêtre administrateur est devant, les raccourcis ne répondent plus et la souris \
reste sur son écran. La recherche /file et le choix du DNS ne marchent pas.",
        "For this account only\nNo administrator rights at all. When an administrator window is in front, shortcuts do not answer and the mouse stays on its \
monitor. The /file search and the choice of DNS do not work.",
    );
    let after = sys::either(
        "Umbreon démarrera avec la session. Tes réglages restent quand tu mets à jour, changes de choix ou désinstalles.",
        "Umbreon will start with the session. Your settings stay when you update, change your choice or uninstall.",
    );
    // What is there already is what Enter keeps.
    let kept = if Way::User.there() && !Way::Admin.there() { Way::User } else { Way::Admin };
    if let Some(way) = ask(&title, [admin, user], after, kept) {
        return way;
    }
    let text = format!("{title}\n\n{} : {admin}\n\n{} : {user}\n\n{after}", sys::either("Oui", "Yes"), sys::either("Non", "No"));
    match say(&text, MB_YESNOCANCEL | MB_ICONQUESTION | if kept == Way::User { MB_DEFBUTTON2 } else { MB_DEFBUTTON1 }) {
        IDYES => Some(Way::Admin),
        IDNO => Some(Way::User),
        _ => None,
    }
}

/// The question in a window with two large buttons. None when Windows cannot show it.
fn ask(title: &str, ways: [&str; 2], after: &str, kept: Way) -> Option<Option<Way>> {
    const ADMIN: i32 = 100;
    const USER: i32 = 101;
    type Dialog = unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut windows_sys::core::BOOL) -> i32;
    if quiet() {
        return Some(None);
    }
    unsafe {
        let me = GetModuleHandleW(null());
        // Windows gives an older library, without this window, to who does not ask for the new one: see build.rs.
        let c = ACTCTXW {
            cbSize: size_of::<ACTCTXW>() as u32,
            // The name of the resource and the module are given.
            dwFlags: 0x8 | 0x80,
            lpResourceName: 2 as _,
            hModule: me,
            ..core::mem::zeroed()
        };
        let (h, mut cookie) = (CreateActCtxW(&c), 0);
        if h == INVALID_HANDLE_VALUE || ActivateActCtx(h, &mut cookie) == 0 {
            return None;
        }
        let show = sys::late!("comctl32.dll", "TaskDialogIndirect", Dialog)?;
        let [admin, user] = ways.map(wide);
        let buttons = [TASKDIALOG_BUTTON { nButtonID: ADMIN, pszButtonText: admin.as_ptr() }, TASKDIALOG_BUTTON { nButtonID: USER, pszButtonText: user.as_ptr() }];
        let (title, after) = (wide(title), wide(after));
        let d = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hInstance: me,
            dwFlags: TDF_USE_COMMAND_LINKS | TDF_ALLOW_DIALOG_CANCELLATION,
            dwCommonButtons: TDCBF_CANCEL_BUTTON,
            pszWindowTitle: w!("Umbreon"),
            Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: 1 as _ },
            pszMainInstruction: title.as_ptr(),
            cButtons: 2,
            pButtons: buttons.as_ptr(),
            nDefaultButton: if kept == Way::User { USER } else { ADMIN },
            pszFooter: after.as_ptr(),
            cxWidth: 300,
            ..core::mem::zeroed()
        };
        let mut said = 0;
        if show(&d, &mut said, null_mut(), null_mut()) != 0 {
            return None;
        }
        Some(match said {
            ADMIN => Some(Way::Admin),
            USER => Some(Way::User),
            _ => None,
        })
    }
}

/// `how`: "admin", "user", or nothing to ask. "quiet" may follow.
pub fn install(how: &str) -> u32 {
    let way = match quietly(how) {
        "admin" => Some(Way::Admin),
        "user" => Some(Way::User),
        _ => choose(),
    };
    let Some(way) = way else { return 1 };
    if way == Way::Admin
        && let Some(code) = rights("--install admin")
    {
        return code;
    }
    let exe = match put(way) {
        Ok(exe) => exe,
        Err(why) => {
            say(&format!("{} : {why}", sys::either("Installation impossible", "Umbreon was not installed")), MB_ICONERROR);
            return 1;
        }
    };
    if quiet() {
        return 0;
    }
    if way == Way::Admin {
        start();
        return 0;
    }
    // Never with our rights, should we have been started as administrator.
    let line = format!("\"{exe}\"");
    let code = if sys::is_admin() { sys::as_user(&format!("--open {line}"), true) } else { Some(sys::open(&line)) };
    if code != Some(0) {
        say(sys::either("Umbreon est installé, mais Windows n'a pas voulu le démarrer.", "Umbreon is installed, but Windows would not start it."), MB_ICONERROR);
        return 1;
    }
    0
}

/// Where the program is now.
fn put(way: Way) -> Result<String, String> {
    let (dir, from) = (way.folder().ok_or(sys::either("dossier des programmes introuvable", "no folder for programs"))?, here());
    let me = owner(unsafe { GetCurrentProcess() }).ok_or(sys::either("compte introuvable", "no account"))?;
    // The installer lies among the user's downloads: what is next to it is not ours to take.
    let alone = setup();
    // The settings and what starts it would be someone else's.
    if user().is_some_and(|u| u != me) {
        return Err(sys::either("le compte administrateur utilisé n'est pas celui de cette session.", "the administrator account used is not the one of this session.").into());
    }
    let other = if way == Way::Admin { Way::User } else { Way::Admin };
    let switched = other.there();
    // Only an administrator can take that one away, and it would start at the same time as this one.
    if switched && other == Way::Admin {
        if installed() == Some(other) {
            return Err(sys::either("lance l'installateur, pas la copie qui est dans Program Files.", "run the installer, not the copy in Program Files.").into());
        }
        let ask = sys::either(
            "Umbreon est déjà installé avec les droits administrateur. Il faut d'abord retirer cette installation : Windows demande l'autorisation une \
dernière fois.\n\nTes réglages restent.",
            "Umbreon is installed with administrator rights already. That installation has to go first: Windows asks one last time.\n\nYour settings stay.",
        );
        if say(ask, MB_OKCANCEL | MB_ICONINFORMATION) != IDOK || elevated("--remove sure") != Some(0) {
            return Err(sys::either("l'installation avec les droits administrateur est toujours là.", "the installation with administrator rights is still there.").into());
        }
    }
    crate::old::succeed();
    if !stop() {
        return Err(sys::either(RUNS.0, RUNS.1).into());
    }
    let exe = format!("{dir}\\{EXE}");
    unsafe {
        let copy = |a: &str, b: &str, keep: bool| CopyFileW(wide(a).as_ptr(), wide(b).as_ptr(), keep as i32) != 0;
        // The folder of the user's programs may not be there yet.
        if let Some((above, _)) = dir.rsplit_once('\\') {
            CreateDirectoryW(wide(above).as_ptr(), null());
        }
        CreateDirectoryW(wide(&dir).as_ptr(), null());
        if installed() != Some(way) {
            let mut p = [0u16; 600];
            let n = rt::exe(&mut p);
            let me = narrow(&p[..n]);
            for f in files(&dir, ".exe").iter().filter(|f| f.starts_with(OLD)) {
                DeleteFileW(wide(&format!("{dir}\\{f}")).as_ptr());
            }
            if !copy(&me, &exe, false) {
                let why = GetLastError();
                // A window of the file explorer still runs from there. Windows writes over no program that runs, but lets it change
                // its name: the window goes on with the old one, and the next installation deletes it.
                let aside = format!("{dir}\\{OLD}{}.exe", GetTickCount64());
                let moved = matches!(why, ERROR_SHARING_VIOLATION | ERROR_USER_MAPPED_FILE) && MoveFileW(wide(&exe).as_ptr(), wide(&aside).as_ptr()) != 0;
                let refused = |why: u32| format!("{} {dir} (code {why})", sys::either("copie refusée vers", "Windows refused to copy to"));
                if !moved {
                    return Err(refused(why));
                }
                if !copy(&me, &exe, false) {
                    let why = GetLastError();
                    MoveFileW(wide(&aside).as_ptr(), wide(&exe).as_ptr());
                    return Err(refused(why));
                }
            }
            write(&format!("{dir}\\LICENCES.txt"), LICENCES.as_bytes());
            if !alone {
                copy(&format!("{from}\\{GUIDE}"), &format!("{dir}\\{GUIDE}"), false);
            }
        }
        // Never over the user's own.
        if let Some(own) = variable(w!("APPDATA")).map(|p| format!("{p}\\umbreon")) {
            CreateDirectoryW(wide(&own).as_ptr(), null());
            for f in if alone { Vec::new() } else { files(&from, ".toml") } {
                copy(&format!("{from}\\{f}"), &format!("{own}\\{f}"), true);
            }
            for (f, text) in crate::settings::OWN {
                let path = format!("{own}\\{f}");
                if !exists(&path) {
                    write(&path, text.as_bytes());
                }
            }
            // It would ask for these rights at each start, or say it has none when it does.
            let extra = wide(&format!("{own}\\windows.toml"));
            if (way == Way::User || switched)
                && let Some(old) = sys::read(&extra)
            {
                let new = umbreon_config::with_key(&old, "admin", if way == Way::Admin { "true" } else { "false" });
                if new != old && !sys::write_bytes(&extra, new.as_bytes()) {
                    return Err(sys::either("windows.toml, dans %APPDATA%\\umbreon, ne peut pas être changé.", "windows.toml, in %APPDATA%\\umbreon, cannot be changed.").into());
                }
            }
        }
        // The wallpapers of the other system, and its favourites unless some were chosen here. The one shown now stays.
        let to = crate::wall::pictures();
        if !alone && !to.is_empty() {
            for f in [".png", ".jpg", ".jpeg", ".webp", ".bmp"].iter().flat_map(|e| files(&format!("{from}\\fonds"), e)) {
                copy(&format!("{from}\\fonds\\{f}"), &format!("{to}\\{f}"), true);
            }
            let kept = sys::local(crate::wall::KEPT);
            if GetFileAttributesW(kept.as_ptr()) == INVALID_FILE_ATTRIBUTES
                && let Some(s) = sys::read(&wide(&format!("{from}\\fonds\\choix.txt")))
            {
                sys::write(&kept, &s.replace("%IMAGES%", &to));
            }
        }
        // Installed again: the start with the session stays as the user left it.
        let made = match way {
            Way::Admin => {
                let xml = format!("{dir}\\task.xml");
                let made = write(&xml, &task(&me, &exe, at_logon() != Some(false))) && run("schtasks.exe", &format!("/create /f /tn Umbreon /xml \"{xml}\""), true) == 0;
                DeleteFileW(wide(&xml).as_ptr());
                made
            }
            Way::User => way.listed() && !is_on_list() || on_list(Some(&exe)),
        };
        if !made {
            return Err(sys::either("Windows a refusé de démarrer Umbreon avec la session.", "Windows refused to start Umbreon with the session.").into());
        }
        CoInitializeEx(null(), 2);
        if let Some(to) = way.shortcut() {
            _ = link(&to, &exe, &dir);
        }
        // In kilobytes, as Windows shows it.
        let size = |f: &String| sys::map(&wide(f)).map_or(0, |b| b.len() as u32 / 1024 + 1);
        list(way, &dir, size(&exe));
    }
    if way == Way::Admin {
        if switched {
            clear(other);
        }
        forget();
    }
    Ok(exe)
}

/// Takes away what was installed under the first name. Its settings have moved already.
fn forget() {
    let Some(dir) = Way::Admin.folder().map(|d| d.replace("\\Umbreon", "\\Oberon")) else { return };
    unsafe {
        let there = exists(&dir);
        let listed = RegDeleteTreeW(HKEY_LOCAL_MACHINE, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Oberon")) == 0;
        if !there && !listed {
            return;
        }
        run("schtasks.exe", "/delete /f /tn Oberon", true);
        if let Some(s) = Way::Admin.shortcut() {
            DeleteFileW(wide(&s.replace("Umbreon.lnk", "Oberon.lnk")).as_ptr());
        }
        if there && dir.ends_with("\\Oberon") {
            run("cmd.exe", &format!("/d /c rmdir /s /q \"{dir}\""), true);
        }
    }
}

/// Takes away what was installed this way. False when Windows would still start it with the session.
fn clear(way: Way) -> bool {
    let gone = match way {
        Way::Admin => {
            run("schtasks.exe", "/delete /f /tn Umbreon", true);
            at_logon().is_none()
        }
        Way::User => on_list(None),
    };
    unsafe {
        RegDeleteTreeW(way.root(), wide(LISTED).as_ptr());
        if let Some(s) = way.shortcut() {
            DeleteFileW(wide(&s).as_ptr());
        }
    }
    // A program cannot delete itself: someone else does, once we are gone.
    if let Some(dir) = way.folder().filter(|d| d.ends_with("\\Umbreon") && exists(&format!("{d}\\{EXE}"))) {
        run("cmd.exe", &format!("/d /c ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{dir}\""), false);
    }
    gone
}

/// `how`: "sure" when the installer takes away the one with administrator rights, and has asked already. Or "quiet".
pub fn remove(how: &str) -> u32 {
    let sure = quietly(how) == "sure" && sys::is_admin();
    // The copy that runs, as Windows' settings start it, else the one that is there.
    let way = match installed() {
        _ if sure => Way::Admin,
        Some(way) => way,
        None if Way::User.there() && !Way::Admin.there() => Way::User,
        None => Way::Admin,
    };
    if way == Way::Admin
        && let Some(code) = rights("--remove")
    {
        return code;
    }
    let ask = sys::either("Désinstaller Umbreon ?\n\nTes réglages restent dans %APPDATA%\\umbreon.", "Uninstall Umbreon?\n\nYour settings stay in %APPDATA%\\umbreon.");
    if !sure && !quiet() && say(ask, MB_YESNO | MB_ICONQUESTION) != IDYES {
        return 1;
    }
    if !stop() {
        say(sys::either(RUNS.0, RUNS.1), MB_ICONERROR);
        return 1;
    }
    crate::dns::restore();
    (!clear(way) && sure) as u32
}
