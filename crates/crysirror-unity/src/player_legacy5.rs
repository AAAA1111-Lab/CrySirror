// SPDX-License-Identifier: MPL-2.0
//! Original Win64 Unity 5.0–5.2 `mainData` startup records. These
//! templates still embed the first build scene alongside the managers.

use super::{PlayerIdentity, legacy3};
use crate::{Reader, SerializedFile, class_id};
use anyhow::{Result, ensure};
use crysirror_dotnet::clr::{Runtime, metadata::Assembly};

const UNITY_50: &str = "5.0.4f1";
const UNITY_51: &str = "5.1.5f1";
const UNITY_52: &str = "5.2.5f1";

pub(crate) fn release(version: &str) -> bool {
    matches!(version, UNITY_50 | UNITY_51 | UNITY_52)
}

pub(super) fn original_assembly(assembly: &Assembly, version: &str) -> bool {
    let mvid = match version {
        UNITY_50 => [0xd0, 0xfb, 0x40, 0xeb, 0xbd, 0xed, 0xfd, 0x43, 0xa4, 0x21, 0x84, 0xba, 0x1f, 0x98, 0x87, 0xd2],
        UNITY_51 => [0x81, 0xd2, 0x27, 0x31, 0x91, 0xdb, 0xa8, 0x4f, 0xae, 0xe8, 0x6d, 0x63, 0xa9, 0x33, 0x19, 0xee],
        UNITY_52 => [0xcc, 0xe1, 0x1e, 0x92, 0xeb, 0xec, 0x77, 0x44, 0x85, 0xd8, 0x69, 0xa3, 0xe0, 0xa5, 0x9e, 0xc8],
        _ => return false,
    };
    assembly.name == "UnityEngine" && assembly.module_version_id == mvid
}

pub(crate) fn original_engine(vm: &Runtime, version: &str) -> Option<usize> {
    vm.assemblies().find_map(|(id, assembly)| original_assembly(assembly, version).then_some(id))
}

pub(crate) fn matches_main_data(file: &SerializedFile, version: &str) -> bool {
    release(version) && file.unity_version == version && !file.big_endian
        && (file.format, file.platform) == (15, 19)
}

pub(super) fn callbacks(main: &SerializedFile) -> Result<Vec<crate::player_init::Callback>> {
    match main.unity_version.as_str() {
        UNITY_50 | UNITY_51 => crate::player_init::early_main_data_callbacks(main),
        UNITY_52 => crate::player_init::load(main, || unreachable!("Unity 5 uses a binary initialization manager")),
        _ => anyhow::bail!("unverified Unity 5 initialization manager"),
    }
}

pub(super) fn build_scenes(main: &SerializedFile) -> Result<Vec<String>> {
    use legacy3::{align, bytes, end, manager, rows, string, strings};
    let bytes_in = manager(main, class_id::BUILD_SETTINGS)?;
    let mut r = Reader::new(&bytes_in);
    let scenes = strings(&mut r, "BuildSettings.scenes")?;
    ensure!(!scenes.is_empty() && scenes.iter().all(|path| !path.trim().is_empty()),
        "empty Unity 5 build scene path");
    strings(&mut r, "BuildSettings.preloadedPlugins")?;
    ensure!(r.take(16)?.iter().all(|&value| value <= 1), "invalid Unity 5 BuildSettings flag");
    align(&mut r)?;
    string(&mut r)?; // m_Version
    bytes(&mut r)?; // opaque build metadata
    let classes = rows(&mut r, 20, "BuildSettings.runtimeClassHashes")?;
    r.take(classes * 20)?;
    let scripts = rows(&mut r, 32, "BuildSettings.scriptHashes")?;
    r.take(scripts * 32)?;
    if matches!(main.unity_version.as_str(), UNITY_51 | UNITY_52) {
        let apis = rows(&mut r, 4, "BuildSettings.m_GraphicsAPIs")?;
        r.take(apis * 4)?;
    }
    end(&r, "Unity 5 BuildSettings")?;
    Ok(scenes)
}

pub(super) fn identity(main: &SerializedFile, canvas: Option<[u32; 2]>) -> Result<(PlayerIdentity, [u32; 2])> {
    use legacy3::{align, flag, floats, manager, string};
    let bytes = manager(main, 129)?;
    let mut r = Reader::new(&bytes);
    flag(&mut r)?; // AndroidProfiler
    align(&mut r)?;
    match main.unity_version.as_str() {
        UNITY_50 => { r.take(24)?; }
        UNITY_51 => { r.take(16)?; }
        UNITY_52 => {
            r.take(12)?;
            flag(&mut r)?; // useOnDemandResources
            align(&mut r)?;
            r.i32()?; // accelerometerFrequency
        }
        _ => anyhow::bail!("unverified Unity 5 PlayerSettings layout"),
    }
    let company_name = string(&mut r)?;
    let product_name = string(&mut r)?;
    if main.unity_version == UNITY_50 {
        string(&mut r)?; // cloudProjectId
    }
    r.pptr64()?; // defaultCursor
    floats::<2>(&mut r)?; // cursorHotspot
    flag(&mut r)?; // m_ShowUnitySplashScreen
    align(&mut r)?;
    let dimensions = canvas.unwrap_or([r.u32()?, r.u32()?]);
    ensure!(dimensions.iter().all(|n| (1..=16384).contains(n)), "invalid Unity 5 render dimensions");
    Ok((PlayerIdentity { unity_version: main.unity_version.clone(), company_name, product_name }, dimensions))
}

pub(crate) fn resources(main: &SerializedFile) -> Result<Vec<(String, crate::PPtr)>> {
    use legacy3::{end, manager, rows, string};
    if !main.objects.iter().any(|row| row.class_id == class_id::RESOURCE_MANAGER) {
        return Ok(Vec::new());
    }
    let bytes = manager(main, class_id::RESOURCE_MANAGER)?;
    let mut r = Reader::new(&bytes);
    let names = (0..rows(&mut r, 16, "ResourceManager.m_Container")?)
        .map(|_| Ok((string(&mut r)?.to_ascii_lowercase(), r.pptr64()?)))
        .collect::<Result<_>>()?;
    ensure!(rows(&mut r, 16, "ResourceManager.m_DependentAssets")? == 0,
        "Unity 5 mainData resource dependency preloading unsupported");
    end(&r, "Unity 5 ResourceManager")?;
    Ok(names)
}
