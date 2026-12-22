use std::path::PathBuf;

fn main() {
    if std::env::var_os("CARGO_FEATURE_BLOOD_ENGINE").is_none() {
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let lib_dir = manifest_dir.join("../../blood/target");
    let lib_path = lib_dir.join("libbargain_core.a");
    println!("cargo:rerun-if-changed={}", lib_path.display());
    assert!(
        lib_path.is_file(),
        "missing {}; build it with `cd blood && blood build bargain_core --emit staticlib --emit-header target/bargain_core.h -o target/libbargain_core.a`",
        lib_path.display()
    );
    let abs = lib_dir.canonicalize().unwrap_or(lib_dir);
    println!("cargo:rustc-link-search=native={}", abs.display());
    println!("cargo:rustc-link-lib=static:-bundle=bargain_core");
    println!("cargo:rustc-link-lib=m");
    println!("cargo:rustc-link-lib=pthread");
    println!("cargo:rustc-link-lib=dl");
}
