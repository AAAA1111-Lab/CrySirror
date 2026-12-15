// SPDX-License-Identifier: MPL-2.0
//! Offline, local-only capture from the same translators used by the adapter.
//! No player, scripted scene or graphics device is started.
use super::{PACKAGE_LIMIT, tests::installed_archive};
use anyhow::{Context, Result, ensure};
use crysirror_core::vfs::VfsProvider;
use std::{fs, path::PathBuf};

#[test]
#[ignore = "requires installed disc and a new private output directory"]
fn capture_water_programs() -> Result<()> {
    let dir = PathBuf::from(std::env::var_os("SWITCH_PROGRAM_DIR").context("SWITCH_PROGRAM_DIR")?);
    let archive = std::env::var("ND_WATER_ARCHIVE").unwrap_or_else(|_| "pak22.psarc".into());
    let level = std::env::var("ND_WATER_LEVEL").unwrap_or_else(|_| "sham-vista.pak".into());
    let a = installed_archive("water-programs", &archive)?;
    let modules = installed_archive("water-profiles", "dc1.psarc")?;
    let reader = a.open(&level)?;
    let pak = crate::mesh::Loaded::read(reader.as_ref(), PACKAGE_LIMIT)?;
    let mut meshes = crate::scene::meshes_of(&pak, &pak.directory)?;
    let mut state = crate::water_program::State::default();
    let mut programs = Vec::new();
    let mut uploads = 0;
    let mut upload = |bin: &[u8]| -> Result<String> {
        // Texture packages also travel through this callback. Never export
        // geometry, textures, uniforms or the original package.
        if let Ok((program, _)) = crysirror_scene::program::decode_package(bin) {
            programs.push((program.vertex, program.fragment));
        }
        uploads += 1;
        Ok(format!("upload-{uploads}"))
    };
    let river = state.load(
        &pak,
        reader.as_ref(),
        || crate::game::ModuleSource::read(&modules, "water-parameters"),
        &mut upload,
    )?;
    let falls = state.load_cascade(&pak, reader.as_ref(), &mut meshes, upload)?;
    ensure!(
        !programs.is_empty() && programs.len() == river.len() + falls.len(),
        "incomplete water capture for {level}: {} programs, {} river and {} fall draws",
        programs.len(),
        river.len(),
        falls.len()
    );
    fs::create_dir(&dir).with_context(|| format!("create fresh {}", dir.display()))?;
    for (i, (vs, fs)) in programs.iter().enumerate() {
        fs::write(dir.join(format!("{i}.vert.wgsl")), vs)?;
        fs::write(dir.join(format!("{i}.frag.wgsl")), fs)?;
    }
    println!(
        "{level}: {} river and {} waterfall programs",
        river.len(),
        falls.len()
    );
    Ok(())
}
