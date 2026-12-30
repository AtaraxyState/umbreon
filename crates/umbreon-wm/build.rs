// No C runtime and no Microsoft import libraries: every Windows function is linked by name (raw-dylib).
// The icon and the version are written here too, so that building needs no resource compiler.
use std::env::var;
use std::fs;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets");
    if var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    for a in ["/ENTRY:start", "/SUBSYSTEM:WINDOWS", "/NODEFAULTLIB"] {
        println!("cargo:rustc-link-arg-bins={a}");
    }
    let out = var("OUT_DIR").unwrap();
    let out = Path::new(&out);
    fs::write(out.join("LICENCES.txt"), licences()).unwrap();
    let res = out.join("umbreon.res");
    fs::write(&res, resources()).unwrap();
    println!("cargo:rustc-link-arg-bins={}", res.display());
}

/// What we owe to others, in one text that goes with the program.
fn licences() -> String {
    let root = Path::new("../..");
    let (list, dir) = (root.join("THIRD-PARTY.md"), root.join("licences"));
    println!("cargo:rerun-if-changed={}", list.display());
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut all = fs::read_to_string(list).unwrap();
    let mut files: Vec<_> = fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    for f in files {
        all += &format!("\n\n======== {} ========\n\n{}", f.file_stem().unwrap().to_string_lossy(), fs::read_to_string(&f).unwrap());
    }
    all.replace('\r', "").replace('\n', "\r\n")
}

const ICON: u16 = 3;
const ICONS: u16 = 14;
const VERSION: u16 = 16;
const MANIFEST: u16 = 24;

/// A .res file.
fn resources() -> Vec<u8> {
    let mut out = Vec::new();
    // How such a file begins: a resource with nothing in it.
    add(&mut out, 0, 0, &[]);
    let ico = fs::read("assets/umbreon.ico").unwrap();
    let int = |at: usize| u32::from_le_bytes(ico[at..at + 4].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    // The same list as in the file, with the number of each picture instead of its place.
    let mut list = ico[..6].to_vec();
    for n in 0..count {
        let e = 6 + 16 * n as usize;
        let (long, at) = (int(e + 8), int(e + 12));
        add(&mut out, ICON, n + 1, &ico[at..at + long]);
        list.extend(&ico[e..e + 12]);
        list.extend((n + 1).to_le_bytes());
    }
    add(&mut out, ICONS, 1, &list);
    add(&mut out, VERSION, 1, &version());
    // Not number 1, which Windows would apply to the whole program: only the installer's window asks for it.
    add(
        &mut out,
        MANIFEST,
        2,
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency></assembly>"#,
    );
    out
}

fn add(out: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for id in [kind, name] {
        out.extend(0xFFFFu16.to_le_bytes());
        out.extend(id.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes());
    // Movable, pure, discardable, as resource compilers say. English.
    let (how, language) = if kind == 0 { (0u16, 0u16) } else { (0x1030, 0x409) };
    out.extend(how.to_le_bytes());
    out.extend(language.to_le_bytes());
    out.extend([0; 8]);
    out.extend(data);
    align(out);
}

fn align(v: &mut Vec<u8>) {
    v.resize(v.len().next_multiple_of(4), 0);
}

/// What Windows shows in a file's properties, in the Task Manager and when it asks for administrator rights.
fn version() -> Vec<u8> {
    let n = |k: &str| var(format!("CARGO_PKG_VERSION_{k}")).unwrap().parse::<u32>().unwrap();
    let (high, low) = (n("MAJOR") << 16 | n("MINOR"), n("PATCH") << 16);
    let mut fixed = Vec::new();
    // Signature, format, file and product versions, mask, flags, NT, program, no sub-type, no date.
    for v in [0xFEEF04BD, 0x10000, high, low, high, low, 0x3F, 0, 0x40004, 1, 0, 0, 0] {
        fixed.extend(u32::to_le_bytes(v));
    }
    let said = var("CARGO_PKG_VERSION").unwrap();
    let words = [
        ("CompanyName", "AtaraxyState"),
        ("FileDescription", "Umbreon"),
        ("FileVersion", &said),
        ("InternalName", "umbreon"),
        ("OriginalFilename", "umbreon.exe"),
        ("ProductName", "Umbreon"),
        ("ProductVersion", &said),
    ];
    let words = words.map(|(k, v)| {
        let v: Vec<u8> = wide(v);
        node(k, v.len() / 2, true, &v, &[])
    });
    let table = node("040904B0", 0, true, &[], &words);
    let languages = node("Translation", 4, false, &[0x09, 0x04, 0xB0, 0x04], &[]);
    node("VS_VERSION_INFO", fixed.len(), false, &fixed, &[node("StringFileInfo", 0, true, &[], &[table]), node("VarFileInfo", 0, true, &[], &[languages])])
}

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// `long`: of the value, in letters for a text, in bytes otherwise.
fn node(key: &str, long: usize, text: bool, value: &[u8], inside: &[Vec<u8>]) -> Vec<u8> {
    let mut v = vec![0, 0];
    v.extend((long as u16).to_le_bytes());
    v.extend((text as u16).to_le_bytes());
    v.extend(wide(key));
    align(&mut v);
    v.extend(value);
    for i in inside {
        align(&mut v);
        v.extend(i);
    }
    let all = v.len() as u16;
    v[..2].copy_from_slice(&all.to_le_bytes());
    v
}
