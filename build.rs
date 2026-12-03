//! Android link shims for transcribe-cpp.
//!
//! transcribe-cpp-sys asks the linker for `-lpthread` and `-lstdc++`, which
//! exist on glibc Linux but not in the Android NDK. On Android, pthreads live
//! in bionic's libc and the C++ runtime is libc++, so both names resolve to
//! small stand-ins here.
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("android") {
        return;
    }
    let dir = PathBuf::from(env::var("OUT_DIR").unwrap()).join("android-link-shims");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("libpthread.a"), "!<arch>\n").unwrap();
    fs::write(dir.join("libstdc++.a"), "INPUT(-lc++_shared)\n").unwrap();
    println!("cargo:rustc-link-search=native={}", dir.display());
}
