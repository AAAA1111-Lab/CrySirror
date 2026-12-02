use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(unity_clr_std_threads)");
    println!("cargo:rustc-check-cfg=cfg(unity_clr_std_clocks)");
    println!("cargo:rustc-check-cfg=cfg(unity_clr_std_filesystem)");
    let target = env::var("TARGET").expect("Cargo supplies the compilation target");
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let families = env::var("CARGO_CFG_TARGET_FAMILY").unwrap_or_default();
    let wasm = families.split(',').any(|family| family == "wasm");
    println!("cargo:rustc-env=UNITY_CLR_RUST_TARGET={target}");
    // Atomic instructions alone do not imply an OS-thread implementation in
    // the precompiled standard library. In particular, both WASIp1 targets
    // expose the same target_has_atomic widths, but only this target has the
    // wasi-threads host imports. Do not infer threading from pointer width.
    let ordinary_os = !matches!(os.as_str(), "unknown" | "none" | "uefi");
    if (!wasm && ordinary_os) || target == "wasm32-wasip1-threads" {
        println!("cargo:rustc-cfg=unity_clr_std_threads");
    }
    if ordinary_os {
        println!("cargo:rustc-cfg=unity_clr_std_clocks");
        println!("cargo:rustc-cfg=unity_clr_std_filesystem");
    }
}
