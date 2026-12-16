// SPDX-License-Identifier: MPL-2.0
use std::{env, path::Path, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("TARGET").as_deref() != Ok("aarch64-linux-android") {
        return;
    }
    // The CLR instruction-cache flush calls __clear_cache. Android's bionic
    // does not export it. Ask the selected NDK for its matching compiler-rt
    // archive instead of depending on a particular Clang version or host OS.
    println!("cargo:rerun-if-env-changed=CC_aarch64_linux_android");
    println!("cargo:rerun-if-env-changed=CC_aarch64-linux-android");
    println!("cargo:rerun-if-env-changed=CARGO_NDK_SYSROOT_PATH");
    println!("cargo:rerun-if-env-changed=ANDROID_NDK_HOME");
    let compiler = env::var_os("CC_aarch64_linux_android")
        .or_else(|| env::var_os("CC_aarch64-linux-android"))
        .map(std::path::PathBuf::from)
        .or_else(|| {
            let sysroot = env::var_os("CARGO_NDK_SYSROOT_PATH")?;
            Some(Path::new(&sysroot).parent()?.join("bin/clang"))
        })
        .or_else(|| {
            let home = env::var_os("ANDROID_NDK_HOME")?;
            let prebuilt = Path::new(&home).join("toolchains/llvm/prebuilt");
            std::fs::read_dir(prebuilt)
                .ok()?
                .flatten()
                .map(|e| e.path().join("bin/clang"))
                .find(|cc| cc.is_file() || cc.with_extension("exe").is_file())
        });
    let Some(cc) = compiler else {
        // Other build systems may supply their own runtime via the linker.
        println!("cargo:rustc-link-arg-cdylib=-Wl,-z,defs");
        return;
    };
    let result = Command::new(cc)
        .args(["--target=aarch64-linux-android", "-print-libgcc-file-name"])
        .output()
        .expect("query Android NDK compiler runtime");
    let path = std::str::from_utf8(&result.stdout).unwrap().trim();
    assert!(
        result.status.success() && Path::new(path).is_file(),
        "missing Android NDK compiler runtime"
    );
    println!("cargo:rustc-link-arg-cdylib={path}");
    println!("cargo:rustc-link-arg-cdylib=-Wl,-z,defs");
}
