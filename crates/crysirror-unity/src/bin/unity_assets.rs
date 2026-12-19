// SPDX-License-Identifier: MPL-2.0
//! Inspect Unity asset files or import a static Unity 1.x scene.

use anyhow::{Context, Result, ensure};
use crysirror_capfs::{
    ambient_authority,
    fs::{Dir, File},
};
use crysirror_core::service::MemoryAssetReader;
use crysirror_unity::{SerializedFile, legacy_scene, legacy_web::WebPlayer, world6::GlbOptions};
use std::{
    collections::BTreeMap,
    fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

const MAX_INPUT: u64 = 256 << 20;
const USAGE: &str = "crysirror-unity-assets inspect INPUT\ncrysirror-unity-assets scene INPUT NEW_OUTPUT_DIR\n\nINPUT is a serialized file (e.g. Contents/Data/level0) or a Unity 1.x .unityweb file.";

fn load(file: File) -> Result<Vec<u8>> {
    ensure!(file.metadata()?.is_file(), "expected an asset file");
    let mut bytes = Vec::new();
    file.take(MAX_INPUT + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_INPUT,
        "Unity input exceeds 256 MiB"
    );
    Ok(bytes)
}

fn serialized(file: File) -> Result<SerializedFile> {
    SerializedFile::open(Arc::new(MemoryAssetReader(load(file)?.into())))
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next().context(USAGE)?;
    if mode == "--help" || mode == "-h" {
        println!("{USAGE}");
        return Ok(());
    }
    ensure!(mode == "inspect" || mode == "scene", "{USAGE}");
    let input = PathBuf::from(args.next().context(USAGE)?);
    let output = if mode == "scene" {
        Some(PathBuf::from(args.next().context(USAGE)?))
    } else {
        None
    };
    ensure!(args.next().is_none(), "{USAGE}");
    let dir = input
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir = Dir::open_ambient_dir(dir, ambient_authority())?;
    let input_name = input
        .file_name()
        .and_then(|s| s.to_str())
        .context("invalid Unity input filename")?;
    let web = if input.extension().and_then(|s| s.to_str()) == Some("unityweb") {
        Some(load(dir.open(input_name)?)?)
    } else {
        None
    };
    let web = web.as_deref().map(WebPlayer::open).transpose()?;
    let filename = if web.is_some() {
        "mainData"
    } else {
        input_name
    };
    if let Some(output) = output {
        let (models, report) = legacy_scene::import(
            filename,
            |name| {
                if let Some(web) = &web {
                    return web.serialized(name);
                }
                match dir.open(name) {
                    Ok(file) => Ok(Some(serialized(file)?)),
                    Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
                    Err(e) => Err(e).with_context(|| format!("open Unity asset {name}")),
                }
            },
            &GlbOptions::default(),
        )?;
        for error in &report.errors {
            eprintln!("{error}");
        }
        ensure!(!models.is_empty(), "no static Unity meshes were imported");
        fs::create_dir(&output).with_context(|| format!("create {}", output.display()))?;
        for (index, model) in models.iter().enumerate() {
            fs::write(output.join(format!("scene-{index}.glb")), model)?;
        }
        println!(
            "{} renderers, {} materials, {} textures across {} GLB files",
            report.renderers,
            report.materials,
            report.textures,
            models.len()
        );
    } else {
        let file = if let Some(web) = &web {
            let file = web.serialized(filename)?.context("missing Unity scene")?;
            println!("Unity {}", web.build_version());
            file
        } else {
            serialized(dir.open(input_name)?)?
        };
        let mut classes = BTreeMap::new();
        for object in &file.objects {
            *classes.entry(object.class_id).or_insert(0usize) += 1;
        }
        println!(
            "Serialized format {} with {} objects and {} types",
            file.format,
            file.objects.len(),
            file.types.len()
        );
        for (class, count) in classes {
            println!("Class {class}: {count}");
        }
        for external in &file.externals {
            println!("External asset: {external}");
        }
    }
    Ok(())
}
