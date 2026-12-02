// SPDX-License-Identifier: MPL-2.0
//! Standalone SceneUtility queries address the ordered paths in BuildSettings.
use crysirror_dotnet::clr::{Runtime, Value, runtime::MethodKey};
use std::sync::Arc;

const TYPE: &str = "UnityEngine.SceneManagement.SceneUtility";

fn without_extension(path: &str) -> &str {
    let filename = path.rsplit('/').next().unwrap_or(path);
    match filename.rfind('.') {
        Some(dot) => &path[..path.len() - filename.len() + dot],
        None => path,
    }
}

// AI-Syoujyo UnityPlayer RVA 0x4c4720 searches full paths first, then a
// project-relative path without its extension. A name with no slash uses
// the filename stem. All three comparisons use the ASCII fold at 0x5570d0.
fn index_of(levels: &[String], query: &str) -> i32 {
    let found = if query.contains('/') {
        levels
            .iter()
            .position(|path| path.eq_ignore_ascii_case(query))
            .or_else(|| {
                levels.iter().position(|path| {
                    let stem = without_extension(path);
                    let relative = stem
                        .split_once('/')
                        .filter(|(dir, _)| dir.eq_ignore_ascii_case("Assets"))
                        .map_or(stem, |(_, tail)| tail);
                    relative.eq_ignore_ascii_case(query)
                })
            })
    } else {
        levels.iter().position(|path| {
            let filename = path.rsplit('/').next().unwrap_or(path);
            without_extension(filename).eq_ignore_ascii_case(query)
        })
    };
    found.and_then(|i| i32::try_from(i).ok()).unwrap_or(-1)
}

pub fn install(vm: &mut Runtime, levels: Vec<String>) {
    let levels: Arc<[String]> = levels.into();
    let by_index = levels.clone();
    vm.bind(
        MethodKey::new(TYPE, "GetScenePathByBuildIndex", &["System.Int32"], true),
        move |vm, args| {
            let path = usize::try_from(args[0].as_i32()?)
                .ok()
                .and_then(|i| by_index.get(i))
                .map_or("", String::as_str);
            Ok(Some(Value::Object(vm.string(path)?)))
        },
    );
    vm.bind(
        MethodKey::new(TYPE, "GetBuildIndexByScenePath", &["System.String"], true),
        move |vm, args| {
            // The null native string marshals to an empty path.
            let path = if args[0].is_null() {
                String::new()
            } else {
                String::from_utf16_lossy(&vm.string_value(&args[0])?)
            };
            Ok(Some(Value::I32(index_of(&levels, &path))))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_list_order_case_extensions_and_path_precedence() {
        let levels = [
            "Assets/World/Foo.unity",
            "Assets/Other/Foo.unity",
            "Packages/Extra/Lobby.unity",
            "World/Foo",
            "Assets/World/Čaj.unity",
        ]
        .map(str::to_owned);
        for (query, index) in [
            ("foo", 0),
            ("ASSETS/other/FoO.Unity", 1),
            ("Other/Foo", 1),
            ("World/Foo", 3),
            ("Packages/Extra/Lobby", 2),
            ("World/Čaj", 4),
            ("World/čaj", -1),
            ("Other/Foo.unity", -1),
            ("Foo.unity", -1),
            ("", -1),
            ("missing", -1),
        ] {
            assert_eq!(index_of(&levels, query), index, "{query}");
        }
    }

    #[test]
    #[ignore = "set UNITY_DATA to an installed standalone Mono player data folder"]
    fn installed_assembly_queries_its_actual_build_settings() -> anyhow::Result<()> {
        use crate::{SerializedFile, class_id, classes::build_levels};
        use anyhow::Context;
        use crysirror_core::service::MemoryAssetReader;
        use std::{fs, path::PathBuf};
        let dir = PathBuf::from(std::env::var_os("UNITY_DATA").context("UNITY_DATA")?);
        let managers = SerializedFile::open(Arc::new(MemoryAssetReader(
            fs::read(dir.join("globalgamemanagers"))?.into(),
        )))?;
        let build = managers
            .objects
            .iter()
            .find(|i| i.class_id == class_id::BUILD_SETTINGS)
            .context("BuildSettings")?;
        let levels = build_levels(&managers.bytes(build)?)?;
        assert!(levels.len() >= 2);
        let mut vm = Runtime::new();
        let id = vm.load_assembly(&fs::read(dir.join("Managed/UnityEngine.CoreModule.dll"))?)?;
        install(&mut vm, levels.clone());
        for (i, path) in levels.iter().enumerate() {
            let result = vm
                .invoke_static(
                    id,
                    TYPE,
                    "GetScenePathByBuildIndex",
                    &[Value::I32(i as i32)],
                )?
                .unwrap();
            assert_eq!(
                vm.string_value(&result)?,
                path.encode_utf16().collect::<Vec<_>>()
            );
            let index = vm.invoke_static(id, TYPE, "GetBuildIndexByScenePath", &[result])?;
            assert_eq!(
                index,
                Some(Value::I32(
                    levels
                        .iter()
                        .position(|p| p.eq_ignore_ascii_case(path))
                        .unwrap() as i32
                ))
            );
        }
        for i in [-1, levels.len() as i32] {
            let empty = vm
                .invoke_static(id, TYPE, "GetScenePathByBuildIndex", &[Value::I32(i)])?
                .unwrap();
            assert!(vm.string_value(&empty)?.is_empty());
        }
        let missing = Value::Object(vm.string("Assets/NOT_A_SHIPPED_SCENE_1234.unity")?);
        for path in [missing, Value::Null] {
            assert_eq!(
                vm.invoke_static(id, TYPE, "GetBuildIndexByScenePath", &[path])?,
                Some(Value::I32(-1))
            );
        }
        eprintln!(
            "{}: {} build scene paths; index 1 = {}",
            managers.unity_version,
            levels.len(),
            levels[1]
        );
        Ok(())
    }
}
