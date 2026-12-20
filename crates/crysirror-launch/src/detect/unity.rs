// SPDX-License-Identifier: MPL-2.0
use super::{Plan, SourcePath, find, project, with_ext};
use anyhow::{Result, ensure};
use serde_json::json;
use std::path::Path;

pub(super) fn detect(
    dir: &SourcePath,
    names: &[String],
    title: &str,
    entry: Option<&str>,
) -> Result<Option<Plan>> {
    let mut candidates = Vec::new();
    let executables = with_ext(names, "exe")
        .map(|exe| (exe, true))
        .chain(with_ext(names, "x86_64").map(|exe| (exe, false)));
    for (exe, windows) in
        executables.filter(|(exe, _)| entry.is_none_or(|s| s.eq_ignore_ascii_case(exe)))
    {
        let Some(stem) = Path::new(exe).file_stem().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(data) = find(names, &format!("{stem}_Data")) else {
            continue;
        };
        let root = dir.join(data);
        if !root.join("globalgamemanagers").is_file() {
            if windows && let Some(size) = legacy_standalone(dir, &root)? {
                candidates.push((exe, data, "mono", Some(size)));
            }
            continue;
        }
        if !root.join("level0").is_file() {
            continue;
        }
        if !windows
            && (!dir.join("UnityPlayer.so").is_file()
                || !root.join("Managed/UnityEngine.CoreModule.dll").is_file()
                || dir.join("GameAssembly.so").is_file()
                || root.join("il2cpp_data/Metadata/global-metadata.dat").is_file())
        {
            continue;
        }
        let backend = if windows && dir.join("GameAssembly.dll").is_file()
            && root
                .join("il2cpp_data/Metadata/global-metadata.dat")
                .is_file()
        {
            "il2cpp"
        } else if root.join("Managed/Assembly-CSharp.dll").is_file() {
            "mono"
        } else {
            continue;
        };
        candidates.push((exe, data, backend, None));
    }
    if candidates.is_empty() {
        return Ok(None);
    }
    ensure!(
        candidates.len() == 1,
        "multiple Unity players found ({}), select the game executable",
        candidates
            .iter()
            .map(|(e, _, _, _)| e.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let (_, data, backend, historical_size) = candidates[0];
    let size = if let Some(size) = historical_size {
        size
    } else {
        let managers = dir.join(data).join("globalgamemanagers").canonicalize()?;
        ensure!(
            managers.starts_with(dir.canonicalize()?),
            "Unity settings outside game root"
        );
        let source = crate::source_path::SourceFile::open(managers)?.into_reader();
        let managers = crysirror_unity::SerializedFile::open(source)?;
        crysirror_unity::player_settings::screen_size(&managers)?.unwrap_or([1280, 720])
    };
    Ok(Some(Plan {
        engine: "Unity",
        project: project(
            title,
            size,
            "unity",
            json!({"data_dir": data, "backend": backend, "canvas":size}),
        ),
        evidence: Vec::new(),
        profiles: Default::default(),
        mounts: Vec::new(),
    }))
}

fn legacy_standalone(dir: &SourcePath, data: &SourcePath) -> Result<Option<[u32; 2]>> {
    let main = data.join("mainData");
    let framework = data.join("Managed/UnityEngine.dll");
    let corlib = data.join("Managed/mscorlib.dll");
    if !main.is_file() || !framework.is_file() || !corlib.is_file() {
        return Ok(None);
    }
    let root = dir.canonicalize()?;
    let confined = |path: SourcePath| {
        let path = path.canonicalize()?;
        ensure!(path.starts_with(&root), "Unity mainData path outside game root");
        Ok(path)
    };
    confined(corlib)?;
    let open = |path| {
        Ok::<_, anyhow::Error>(crate::source_path::SourceFile::open(confined(path)?)?.into_reader())
    };
    crysirror_unity::player::probe_historical_standalone(open(framework)?, open(main)?)
}
