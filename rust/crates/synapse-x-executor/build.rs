use std::env;
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let luau_dir = manifest.join("../../../.build/luau-0.750-build/Release");
    assert!(luau_dir.join("luau.lib").is_file(), "pinned Luau 0.750 library is missing");
    println!("cargo:rustc-link-search=native={}", luau_dir.display());
    println!("cargo:rustc-link-lib=static=luau");
}
