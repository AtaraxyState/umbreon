// No C runtime and no Microsoft import libraries: every Windows function is linked by name (raw-dylib).
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        for a in ["/ENTRY:start", "/SUBSYSTEM:CONSOLE", "/NODEFAULTLIB"] {
            println!("cargo:rustc-link-arg-bins={a}");
        }
    }
}
