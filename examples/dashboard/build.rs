//! Puts the icon into the Windows executable, where Explorer, the taskbar and
//! the installer's shortcuts look for it. Other systems keep it in the bundle.

use std::path::Path;

fn main() {
    let root = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it");
    let icon = Path::new(&root).join("../../packaging/icons/icon.res");
    println!("cargo:rerun-if-changed={}", icon.display());

    let target = |key: &str| std::env::var(key).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") == "windows" && target("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bins={}", icon.display());
    }
}
