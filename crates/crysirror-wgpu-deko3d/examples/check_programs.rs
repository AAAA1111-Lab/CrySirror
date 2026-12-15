// SPDX-License-Identifier: MPL-2.0
//! Check a private cook against the original ProgramPackage source pairs.
//! Exercises the production lookup and cache with the null driver, not the GPU.
use crysirror_wgpu_deko3d::{
    driver::Null,
    library::{Cooked, ShaderLibrary, Stage, hash},
};
use std::{fs, path::PathBuf, sync::Arc};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let lib = Cooked::open(
        args.next()
            .ok_or("usage: check_programs COOKED_DIR PROGRAM_DIR")?,
    )?;
    let root = PathBuf::from(args.next().ok_or("missing program directory")?);
    let driver = Null::default();
    let mut count = 0;
    for file in fs::read_dir(&root)? {
        let name = file?.file_name();
        let Some(id) = name.to_str().and_then(|s| s.strip_suffix(".vert.wgsl")) else {
            continue;
        };
        for (ext, entry, stage) in [
            ("vert", "vs_main", Stage::Vertex),
            ("frag", "fs_main", Stage::Fragment),
        ] {
            let source = fs::read_to_string(root.join(format!("{id}.{ext}.wgsl")))?;
            let key = hash(&source);
            let load = || lib.program(&driver, &source, &key, Some(entry), stage, &[]);
            let p = load()?;
            if !Arc::ptr_eq(&p, &load()?) {
                return Err("shader cache returned a different program".into());
            }
            if lib
                .program(&driver, &source, &key, Some("unknown"), stage, &[])
                .is_ok()
            {
                return Err("invalid entry matched".into());
            }
            count += 1;
        }
    }
    if count == 0 {
        return Err("no shader pairs".into());
    }
    println!("{count} stage lookups and cache hits verified (null driver)");
    Ok(())
}
