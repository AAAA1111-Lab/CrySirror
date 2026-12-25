// SPDX-License-Identifier: MPL-2.0
//! The processor specification the emulator decodes instructions with.
use crate::machine::{Res, Stop};
use icicle_vm::{Vm, cpu::Config};

const FILES: &[(&str, &str)] = &[
    ("adx.sinc", include_str!("../spec/languages/adx.sinc")),
    ("avx.sinc", include_str!("../spec/languages/avx.sinc")),
    ("avx2.sinc", include_str!("../spec/languages/avx2.sinc")),
    (
        "avx2_manual.sinc",
        include_str!("../spec/languages/avx2_manual.sinc"),
    ),
    (
        "avx_manual.sinc",
        include_str!("../spec/languages/avx_manual.sinc"),
    ),
    ("bmi1.sinc", include_str!("../spec/languages/bmi1.sinc")),
    ("bmi2.sinc", include_str!("../spec/languages/bmi2.sinc")),
    ("cet.sinc", include_str!("../spec/languages/cet.sinc")),
    ("clwb.sinc", include_str!("../spec/languages/clwb.sinc")),
    ("fma.sinc", include_str!("../spec/languages/fma.sinc")),
    ("ia.sinc", include_str!("../spec/languages/ia.sinc")),
    (
        "lockable.sinc",
        include_str!("../spec/languages/lockable.sinc"),
    ),
    ("lzcnt.sinc", include_str!("../spec/languages/lzcnt.sinc")),
    ("macros.sinc", include_str!("../spec/languages/macros.sinc")),
    ("mpx.sinc", include_str!("../spec/languages/mpx.sinc")),
    (
        "pclmulqdq.sinc",
        include_str!("../spec/languages/pclmulqdq.sinc"),
    ),
    ("rdrand.sinc", include_str!("../spec/languages/rdrand.sinc")),
    ("sgx.sinc", include_str!("../spec/languages/sgx.sinc")),
    ("sha.sinc", include_str!("../spec/languages/sha.sinc")),
    ("smx.sinc", include_str!("../spec/languages/smx.sinc")),
    (
        "x86-64-gcc.cspec",
        include_str!("../spec/languages/x86-64-gcc.cspec"),
    ),
    (
        "x86-64-win.cspec",
        include_str!("../spec/languages/x86-64-win.cspec"),
    ),
    (
        "x86-64.pspec",
        include_str!("../spec/languages/x86-64.pspec"),
    ),
    (
        "x86-64.slaspec",
        include_str!("../spec/languages/x86-64.slaspec"),
    ),
    ("x86.ldefs", include_str!("../spec/languages/x86.ldefs")),
    ("x86.slaspec", include_str!("../spec/languages/x86.slaspec")),
];

/// The specification compiler only reads files, so it gets a private copy.
pub fn build(config: &Config) -> Res<Vm> {
    let io = |e: std::io::Error| Stop::Error(format!("processor specification: {e}"));
    let root = tempfile::tempdir().map_err(io)?;
    let dir = root.path().join("x86/data/languages");
    std::fs::create_dir_all(&dir).map_err(io)?;
    for (name, text) in FILES {
        std::fs::write(dir.join(name), text).map_err(io)?;
    }
    icicle_vm::build_with_path(config, root.path()).map_err(|e| Stop::Error(e.to_string()))
}
