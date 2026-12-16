// SPDX-License-Identifier: MPL-2.0
//! Win64 Unity 2020.3 GraphicsSettings v13 and QualitySettings v5, and
//! the separately verified Unity 2021.3.33f1 serialized layout.
//! The release type trees contain the already-selected platform's quality
//! list. The editor's per-platform quality map is absent from a built player.
//! Win64 UnityPlayer 2020.3.33f1 INTERNAL_currentRenderPipeline (RVA 0x941bc0)
//! calls 0x5f12c0: use the selected quality entry only if both the default
//! pipeline and that override resolve. Otherwise use the graphics default.
//! The later 2021 Win64 icall 0x7ca80 -> 0x2f4f60 resolves the selected
//! custom pointer first, even when the default is absent.
use crate::{PPtr, Reader, SerializedFile, class_id, player_scene::MonoScript};
use anyhow::{Context, Result, ensure};
use crysirror_il2cpp::unity_objects::RenderPipelineAsset;

#[derive(Debug, PartialEq, Eq)]
pub struct QualityLevel {
    pub name: String,
    pub pipeline: PPtr,
}

#[derive(Debug)]
pub struct PipelineSettings {
    pub default: PPtr,
    pub current_quality: usize,
    pub levels: Vec<QualityLevel>,
}

impl PipelineSettings {
    pub fn active_reference(&self) -> Result<PPtr> {
        let quality = self
            .levels
            .get(self.current_quality)
            .context("invalid current Unity quality level")?
            .pipeline;
        if self.default.is_null() || quality.is_null() {
            Ok(self.default)
        } else {
            Ok(quality)
        }
    }
}

pub fn supports(file: &SerializedFile) -> bool {
    file.format == 22
        && matches!(file.platform, 5 | 19)
        && (file.unity_version.starts_with("2020.3.")
            || (file.platform == 19 && file.unity_version == "2021.3.33f1"))
}

fn graphics(bytes: &[u8], v29: bool) -> Result<PPtr> {
    let mut r = Reader::new(bytes);
    r.take(8 * 16 + 4)?; // Eight BuiltinShaderSettings and video inclusion mode.
    for _ in 0..2 {
        let count = r.count(12)?; // AlwaysIncludedShaders, PreloadedShaders.
        r.take(count * 12)?;
    }
    if v29 {
        r.i32()?; // m_PreloadShadersBatchTimeLimit (Win64 transfer 0x2e1aae).
    }
    r.pptr64()?; // SpritesDefaultMaterial
    r.pptr64()
}

fn quality(bytes: &[u8], v29: bool) -> Result<(usize, Vec<QualityLevel>)> {
    let mut r = Reader::new(bytes);
    let current = usize::try_from(r.i32()?).context("negative Unity current quality")?;
    let count = r.count(136)?; // empty aligned name + settings + one PPtr
    ensure!(
        current < count && count <= 4096,
        "invalid Unity current quality level or count"
    );
    let mut levels = Vec::with_capacity(count);
    for _ in 0..count {
        let name = r.string()?;
        r.take(64)?; // Light/shadow settings, skin weights, texture and AA enums.
        r.take(4 + 12 + if v29 { 4 } else { 0 })?;
        // Four bools, vSyncCount, v29 realtimeGICPUUsage, lodBias, maximumLODLevel.
        r.take(4 + 28 + 4 + 4)?; // Aligned mip flags, streaming/upload settings, DPI factor.
        levels.push(QualityLevel {
            name,
            pipeline: r.pptr64()?,
        });
    }
    r.i32()?; // m_StrippedMaximumLODLevel
    ensure!(
        r.remaining() == 0,
        "unexpected trailing Unity QualitySettings fields"
    );
    Ok((current, levels))
}

pub fn read(managers: &SerializedFile) -> Result<PipelineSettings> {
    ensure!(
        supports(managers),
        "unsupported graphics settings profile {} / {}",
        managers.unity_version,
        managers.platform
    );
    let manager = |class: i32| -> Result<Vec<u8>> {
        let mut found = managers.objects.iter().filter(|o| o.class_id == class);
        let info = found
            .next()
            .with_context(|| format!("missing Unity settings class {class}"))?;
        ensure!(
            found.next().is_none() && info.size <= 8 << 20,
            "duplicate or oversized Unity settings class {class}"
        );
        managers.bytes(info)
    };
    let v29 = managers.unity_version == "2021.3.33f1";
    let default = graphics(&manager(30)?, v29)?;
    let (current_quality, levels) = quality(&manager(47)?, v29)?;
    Ok(PipelineSettings {
        default,
        current_quality,
        levels,
    })
}

fn external(
    file: &SerializedFile,
    id: i32,
    open: &mut impl FnMut(&str) -> Result<SerializedFile>,
) -> Result<Option<SerializedFile>> {
    if id == 0 {
        return Ok(None);
    }
    let name = file.external(id)?;
    let external =
        open(name).with_context(|| format!("open Unity graphics settings reference {name}"))?;
    ensure!(
        external.unity_version == file.unity_version && external.platform == file.platform,
        "mismatched Unity graphics settings asset {name}"
    );
    Ok(Some(external))
}

fn asset(
    managers: &SerializedFile,
    ptr: PPtr,
    open: &mut impl FnMut(&str) -> Result<SerializedFile>,
) -> Result<(RenderPipelineAsset, String)> {
    asset_candidate(managers, ptr, open)?
        .with_context(|| format!("unresolved render pipeline {ptr:?}"))
}

fn asset_candidate(
    managers: &SerializedFile,
    ptr: PPtr,
    open: &mut impl FnMut(&str) -> Result<SerializedFile>,
) -> Result<Option<(RenderPipelineAsset, String)>> {
    if ptr.is_null() {
        return Ok(None);
    }
    let serialized_file = if ptr.file_id == 0 {
        "globalgamemanagers"
    } else {
        managers.external(ptr.file_id)?
    };
    let external_asset = external(managers, ptr.file_id, open)?;
    let source = external_asset.as_ref().unwrap_or(managers);
    let Some(obj) = source.object(ptr.path_id) else {
        return Ok(None);
    };
    ensure!(
        obj.class_id == class_id::MONO_BEHAVIOUR && obj.size >= 32,
        "expected a serialized scriptable render pipeline asset"
    );

    // ScriptableObject includes the class 114 header. Avoid loading its
    // textures, frame settings, and arbitrary managed payload to find the script.
    let mut prefix = [0; 32];
    crate::read_exact(source.source.as_ref(), obj.offset, &mut prefix)?;
    let mut r = Reader::new(&prefix);
    ensure!(
        r.pptr64()?.is_null(),
        "render pipeline object is attached to a GameObject"
    );
    r.bool()?;
    r.align()?;
    let script = r.pptr64()?;
    ensure!(!script.is_null(), "render pipeline has no MonoScript");
    let name_len = usize::try_from(r.i32()?).context("negative render pipeline name length")?;
    ensure!(
        name_len <= 64 << 10 && name_len.next_multiple_of(4) <= obj.size as usize - prefix.len(),
        "invalid render pipeline asset name length"
    );
    let mut name = vec![0; name_len];
    crate::read_exact(source.source.as_ref(), obj.offset + 32, &mut name)?;
    let scripts = external(source, script.file_id, open)?;
    let scripts = scripts.as_ref().unwrap_or(source);
    let info = scripts
        .object(script.path_id)
        .context("missing render pipeline MonoScript")?;
    ensure!(
        info.size <= 64 << 10,
        "oversized render pipeline MonoScript"
    );
    let mono = MonoScript::read(scripts, script)?;
    let (namespace, class) = mono
        .class_name
        .rsplit_once('.')
        .unwrap_or(("", &mono.class_name));
    ensure!(
        !class.is_empty() && !mono.assembly.is_empty(),
        "render pipeline script has empty identity"
    );
    Ok(Some((
        RenderPipelineAsset {
            serialized_file: serialized_file.to_owned(),
            path_id: ptr.path_id,
            assembly: mono.assembly,
            namespace: namespace.to_owned(),
            class: class.to_owned(),
        },
        String::from_utf8(name)?,
    )))
}

pub fn active(
    managers: &SerializedFile,
    mut open: impl FnMut(&str) -> Result<SerializedFile>,
) -> Result<Option<RenderPipelineAsset>> {
    let settings = read(managers)?;
    if managers.unity_version == "2021.3.33f1" {
        let override_ptr = settings.levels[settings.current_quality].pipeline;
        if override_ptr != settings.default
            && let Some((asset, _)) = asset_candidate(managers, override_ptr, &mut open)?
        {
            return Ok(Some(asset));
        }
        return Ok(asset_candidate(managers, settings.default, &mut open)?.map(|(asset, _)| asset));
    }
    if settings.default.is_null() {
        return Ok(None);
    }
    let default = asset(managers, settings.default, &mut open)?.0;
    let current = settings.active_reference()?;
    if current == settings.default {
        return Ok(Some(default));
    }
    Ok(Some(asset(managers, current, &mut open)?.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::service::MemoryAssetReader;
    use std::{fs, path::PathBuf, sync::Arc};

    fn ptr(id: i64) -> PPtr {
        PPtr {
            file_id: i32::from(id != 0),
            path_id: id,
        }
    }
    fn append_ptr(bytes: &mut Vec<u8>, p: PPtr) {
        bytes.extend(p.file_id.to_le_bytes());
        bytes.extend(p.path_id.to_le_bytes());
    }

    #[test]
    fn reads_shader_vectors_and_quality_rows_before_applying_selection() -> Result<()> {
        // Variable shader vector and variable lengths in two quality names
        // ensure resolution follows the serialized fields across alignment.
        let mut g = vec![0; 132];
        g.extend(2i32.to_le_bytes());
        append_ptr(&mut g, ptr(19));
        append_ptr(&mut g, ptr(20));
        g.extend(1i32.to_le_bytes());
        append_ptr(&mut g, ptr(21));
        append_ptr(&mut g, ptr(99));
        append_ptr(&mut g, ptr(100));
        let mut q = vec![];
        q.extend(1i32.to_le_bytes());
        q.extend(2i32.to_le_bytes());
        for (level, asset) in [("Low", 0), ("High+", 43)] {
            q.extend((level.len() as i32).to_le_bytes());
            q.extend(level.as_bytes());
            q.resize(q.len().next_multiple_of(4) + 120, 0);
            append_ptr(&mut q, ptr(asset));
        }
        q.extend(0i32.to_le_bytes());
        let (current_quality, levels) = quality(&q, false)?;
        let mut settings = PipelineSettings {
            default: graphics(&g, false)?,
            current_quality,
            levels,
        };
        assert_eq!(settings.active_reference()?, ptr(43));
        settings.current_quality = 0;
        assert_eq!(settings.active_reference()?, ptr(100));
        settings.current_quality = 1;
        settings.default = ptr(0);
        assert_eq!(settings.active_reference()?, ptr(0)); // 2020 built-in pipeline
        assert!(quality(&q[..q.len() - 1], false).is_err());
        q[..4].copy_from_slice(&2i32.to_le_bytes());
        assert!(quality(&q, false).is_err());
        assert!(graphics(&g[..g.len() - 1], false).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "set ROOM_GIRL_DATA to the installed 2020.3.33f1 RoomGirl_Data"]
    fn installed_windows_selected_pipeline_matches_its_serialized_monoscript() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("ROOM_GIRL_DATA").context("ROOM_GIRL_DATA")?);
        let mut open = |name: &str| {
            SerializedFile::open(Arc::new(MemoryAssetReader(
                fs::read(root.join(name))?.into(),
            )))
        };
        let managers = open("globalgamemanagers")?;
        let settings = read(&managers)?;
        assert_eq!((settings.current_quality, settings.levels.len()), (0, 1));
        assert_eq!(settings.levels[0].name, "Default");
        assert_eq!(settings.default, ptr(3878));
        assert_eq!(settings.levels[0].pipeline, settings.default);
        let (identity, name) = asset(&managers, settings.active_reference()?, &mut open)?;
        assert_eq!(name, "RoomGirl HDRenderPipelineAsset");
        assert_eq!(
            (identity.serialized_file.as_str(), identity.path_id),
            ("globalgamemanagers.assets", 3878)
        );
        assert_eq!(
            identity.assembly,
            "Unity.RenderPipelines.HighDefinition.Runtime.dll"
        );
        assert_eq!(identity.namespace, "UnityEngine.Rendering.HighDefinition");
        assert_eq!(identity.class, "HDRenderPipelineAsset");
        assert_eq!(active(&managers, open)?, Some(identity));
        Ok(())
    }
    #[test]
    #[ignore = "requires Samabake's installed 2021.3.33f1 data directory"]
    fn installed_v29_windows_urp_asset_matches_native_fields() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?)
            .join("SamabakeScramble_Data");
        let mut open = |name: &str| {
            SerializedFile::open(Arc::new(MemoryAssetReader(
                fs::read(root.join(name))?.into(),
            )))
        };
        let managers = open("globalgamemanagers")?;
        let settings = read(&managers)?;
        assert_eq!(settings.default, ptr(5754));
        assert_eq!(settings.current_quality, 0);
        assert_eq!(
            settings.levels,
            [QualityLevel {
                name: "Windows".into(),
                pipeline: ptr(5754)
            }]
        );
        let (pipeline, name) = asset(&managers, ptr(5754), &mut open)?;
        assert_eq!(name, "UniversalRenderPipelineAsset");
        assert_eq!(
            pipeline,
            RenderPipelineAsset {
                serialized_file: "globalgamemanagers.assets".into(),
                path_id: 5754,
                assembly: "Unity.RenderPipelines.Universal.Runtime.dll".into(),
                namespace: "UnityEngine.Rendering.Universal".into(),
                class: "UniversalRenderPipelineAsset".into(),
            }
        );
        assert!(asset_candidate(&managers, ptr(i64::MAX), &mut open)?.is_none());
        assert_eq!(active(&managers, open)?, Some(pipeline));
        Ok(())
    }
}
