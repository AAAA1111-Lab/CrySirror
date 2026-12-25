// SPDX-License-Identifier: MPL-2.0
//! Feed GLSL ES pairs into the same native cookers as renderer captures.
use super::programs::Sources;
use anyhow::{Context, Result, ensure};
use crysirror_shaders::{glsl_program, kzgpu};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

fn pair(out: &mut Sources, vs: &str, fs: &str) -> Result<()> {
    let program = glsl_program::translate_console(vs, fs)?;
    for (source, stage, tag) in [
        (program.vertex_wgsl, naga::ShaderStage::Vertex, "vertex"),
        (
            program.fragment_wgsl,
            naga::ShaderStage::Fragment,
            "fragment",
        ),
    ] {
        let module = naga::front::wgsl::parse_str(&source)
            .map_err(|e| anyhow::anyhow!("{}", e.emit_to_string(&source)))?;
        let [ep] = module.entry_points.as_slice() else {
            anyhow::bail!("expected one Canvas {tag} entry")
        };
        ensure!(ep.stage == stage, "wrong Canvas stage for {tag}");
        out.add(source, &format!("{tag} {}", ep.name))?;
    }
    Ok(())
}

fn sources(dirs: &[String]) -> Result<Sources> {
    let mut out = Sources::default();
    for (name, vs, fs) in kzgpu::PROGRAMS {
        pair(&mut out, vs, fs).with_context(|| format!("kzgpu {name}"))?;
    }
    for dir in dirs {
        let mut pairs = BTreeMap::new();
        for file in fs::read_dir(dir)? {
            let file = file?;
            let name = file.file_name();
            let name = name.to_str().context("non-UTF8 shader name")?;
            let name = name.strip_suffix(".glsl").unwrap_or(name);
            let (id, index) = if let Some(id) = name.strip_suffix(".vert") {
                (id, 0)
            } else if let Some(id) = name.strip_suffix(".frag") {
                (id, 1)
            } else {
                continue;
            };
            ensure!(
                !id.is_empty() && file.file_type()?.is_file() && file.metadata()?.len() <= 4 << 20,
                "invalid Canvas stage {name}"
            );
            let slot = &mut pairs.entry(id.to_owned()).or_insert([None, None])[index];
            ensure!(
                slot.replace(file.path()).is_none(),
                "duplicate stage {name}"
            );
        }
        ensure!(!pairs.is_empty(), "no Canvas pairs in {dir}");
        for (id, files) in pairs {
            let [Some(vs), Some(fs)] = files else {
                anyhow::bail!("missing Canvas stage for {dir}/{id}")
            };
            pair(&mut out, &fs::read_to_string(vs)?, &fs::read_to_string(fs)?)
                .with_context(|| format!("Canvas {dir}/{id}"))?;
        }
    }
    Ok(out)
}

pub fn capture(args: Vec<String>) -> Result<()> {
    let (dir, dirs) = args
        .split_first()
        .context("usage: canvas-glsl CAPTURE [GLSL_DIR ...]")?;
    let mut stages = sources(dirs)?;
    // Include transition variants that short captures may never exercise.
    stages.add(
        crysirror_shaders::wgsl::COMPOSITE.into(),
        "vertex vs_main\nfragment fs_main",
    )?;
    let dir = Path::new(dir);
    fs::create_dir_all(dir)?;
    for (hash, (source, entries)) in stages.0 {
        let path = dir.join(format!("{hash}.wgsl"));
        if path.try_exists()? {
            ensure!(
                fs::read_to_string(&path)? == source,
                "capture hash collision {hash}"
            );
        } else {
            fs::write(&path, source)?;
        }
        let path = path.with_extension("entries");
        let old = if path.try_exists()? {
            fs::read_to_string(&path)?
        } else {
            String::new()
        };
        let lines = old
            .lines()
            .chain(entries.lines())
            .filter(|s| !s.is_empty())
            .collect::<BTreeSet<_>>();
        fs::write(
            path,
            lines
                .into_iter()
                .map(|s| format!("{s}\n"))
                .collect::<String>(),
        )?;
    }
    Ok(())
}

pub fn vita(out: &Path, dirs: &[String]) -> Result<Vec<serde_json::Value>> {
    let mut exports = Vec::new();
    for (hash, (source, entries)) in sources(dirs)?.0 {
        for line in entries.lines().collect::<BTreeSet<_>>() {
            let (tag, name) = line.split_once(' ').context("Canvas stage name")?;
            let stage = match tag {
                "vertex" => naga::ShaderStage::Vertex,
                "fragment" => naga::ShaderStage::Fragment,
                _ => anyhow::bail!("unexpected Canvas stage {tag}"),
            };
            exports.extend(super::psv::export(
                out,
                &format!("canvas_{hash}"),
                &source,
                name,
                stage,
            )?);
        }
    }
    Ok(exports)
}

#[cfg(test)]
mod tests {
    #[test]
    fn canvas_has_exactly_one_entry_per_module() {
        let modules = super::sources(&[]).unwrap();
        for (hash, (source, entries)) in modules.0 {
            assert_eq!(hash, &blake3::hash(source.as_bytes()).to_hex()[..32]);
            assert_eq!(entries.lines().collect::<super::BTreeSet<_>>().len(), 1);
        }
    }
}
