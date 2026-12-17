//! Windows only: embeds the icon, version info and application manifest into the .exe.
//!
//! An unsigned executable without any of these looks anonymous to Windows (no icon in Explorer,
//! empty "Details" tab) and is more likely to be flagged by antivirus heuristics. Other targets
//! (macOS) skip this entirely.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=packaging/windows/shiftella.ico");
    println!("cargo:rerun-if-changed=packaging/windows/shiftella.exe.manifest");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let mut res = winresource::WindowsResource::new();
    res.set_icon("packaging/windows/shiftella.ico")
        .set_manifest_file("packaging/windows/shiftella.exe.manifest")
        .set("ProductName", "Shiftella")
        .set("FileDescription", "Shiftella")
        .set("CompanyName", "NnnotAnwar")
        .set("LegalCopyright", "Copyright (c) 2026 NnnotAnwar")
        .set("OriginalFilename", "Shiftella.exe")
        .set("InternalName", "shiftella-game")
        .set("ProductVersion", &version)
        .set("FileVersion", &version);
    // Only the game itself: tests and examples stay plain console executables.
    res.compile_for("shiftella-game")
        .expect("failed to embed Windows resources");
}
