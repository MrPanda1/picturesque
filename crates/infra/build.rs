//! On Windows, links against the libvips build that
//! `scripts/setup-windows-libvips.sh` unpacks into `target/`, so no
//! terminal needs extra environment variables to build.

use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let link = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/libvips-windows/link");
    println!("cargo:rerun-if-changed={}", link.display());
    if link.is_dir() {
        println!("cargo:rustc-link-search=native={}", link.display());
    }
}
