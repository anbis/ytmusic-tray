//! Links Homebrew's libopus statically, wherever cargo is run from.
//!
//! opusic-sys (without its cmake-based `bundled` feature) only emits `-lopus`. ld64 takes the first
//! search directory that has either `libopus.dylib` or `libopus.a`, so a directory holding only the
//! static archive makes the link static and the built app independent of Homebrew at runtime.

use std::path::PathBuf;

fn main() {
    let prefixes = ["/opt/homebrew/opt/opus/lib", "/usr/local/opt/opus/lib"];
    let archive = prefixes
        .iter()
        .map(|dir| PathBuf::from(dir).join("libopus.a"))
        .find(|path| path.is_file())
        .expect("libopus.a not found: run `brew install opus`");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("opus-static");
    std::fs::create_dir_all(&out_dir).unwrap();
    std::fs::copy(&archive, out_dir.join("libopus.a")).unwrap();

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rerun-if-changed={}", archive.display());
    println!("cargo:rerun-if-changed=build.rs");
}
