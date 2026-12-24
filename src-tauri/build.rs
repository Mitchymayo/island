use std::path::PathBuf;
use std::process::Command;

/// Builds the Swift part (native/*.swift) into a static library, and the small helper that
/// reads what is playing. Both need only the Xcode Command Line Tools.
fn native() {
    println!("cargo:rerun-if-changed=native");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let arch = if std::env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "x86_64" { "x86_64" } else { "arm64" };
    let swift: Vec<PathBuf> = std::fs::read_dir("native").unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "swift")).collect();
    let ok = Command::new("swiftc")
        .args(["-O", "-emit-library", "-static", "-parse-as-library", "-module-name", "IslandNative", "-target", &format!("{arch}-apple-macos26.0"), "-o"])
        .arg(out.join("libislandnative.a"))
        .args(&swift)
        .status()
        .expect("swiftc");
    assert!(ok.success(), "the Swift part did not build");
    let ok = Command::new("clang")
        .args(["-dynamiclib", "-fobjc-arc", "-O2", "-arch", arch, "-mmacosx-version-min=26.0", "-framework", "Foundation", "native/media.m", "-o"])
        .arg(out.join("media.dylib"))
        .status()
        .expect("clang");
    assert!(ok.success(), "the media helper did not build");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=islandnative");
    println!("cargo:rustc-link-search=native=/usr/lib/swift");
    let tools = Command::new("xcode-select").arg("-p").output().expect("xcode-select");
    let tools = String::from_utf8_lossy(&tools.stdout).trim().to_string();
    for lib in ["usr/lib/swift/macosx", "Toolchains/XcodeDefault.xctoolchain/usr/lib/swift/macosx"] {
        println!("cargo:rustc-link-search=native={tools}/{lib}");
    }
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
}

fn main() {
    native();
    tauri_build::build()
}
