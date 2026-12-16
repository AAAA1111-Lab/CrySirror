// SPDX-License-Identifier: MPL-2.0
//! Unity 2017.4 in-place remap of same-CAB manifest bundles. The older Mono
//! namespace and persistent-object ownership are distinct from Unity 2018.
use super::*;

const VERSION: &str = "2017.4.24f1";
const UTILITY: &str = "UnityEngine.AssetBundleUtility";

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if e.unity_version == VERSION {
        on(vm, e, UTILITY, &["PatchAssetBundles"], 2, true, replace);
    }
}

pub(super) fn enumerate(e: &Engine) -> R<Vec<Value>> {
    let b = e.bundles()?;
    if e.unity_version != VERSION || b.patched_2017_wrappers.is_empty() {
        return Ok(b.live.keys().map(|o| Value::Object(*o)).collect());
    }
    let mut roots: HashMap<&str, ObjectRef> = b
        .live
        .values()
        .map(|bundle| (bundle.name.as_str(), bundle.wrapper.object()))
        .collect();
    roots.extend(
        b.patched_2017_wrappers
            .iter()
            .map(|(name, r)| (name.as_str(), r.object())),
    );
    Ok(roots.into_values().map(Value::Object).collect())
}

fn manifest_pair(file: &crate::SerializedFile) -> Option<(i64, i64)> {
    if file.objects.len() != 2 {
        return None;
    }
    Some((
        file.objects.iter().find(|o| o.class_id == 142)?.path_id,
        file.objects.iter().find(|o| o.class_id == 290)?.path_id,
    ))
}

/// Installed RVA B44230 -> 8C7150. The original preserves cold PPtrs to a
/// replaced CAB but invalidates resident objects. The managed AssetBundle
/// wrapper also dies rather than becoming a handle to the replacement.
fn replace(e: &Engine, vm: &mut Runtime, args: &[Value]) -> R<Option<Value>> {
    let targets = vm.array_values(&args[0])?;
    let names = vm.array_values(&args[1])?;
    if targets.len() != names.len() {
        e.warn(format!(
            "Incorrect number of patch bundles. {} asset bundles were provided, but {} patch bundles were",
            targets.len(),
            names.len()
        ));
        return Ok(None);
    }
    if targets.is_empty() {
        return Ok(None);
    }
    if targets.len() != 1 {
        return Err(host(
            "Unity 2017 manifest patch supports one bundle per transaction",
        ));
    }
    let target = targets[0].as_object()?;
    let old = bundle_of(&*e.bundles()?, &targets[0])?.index;
    let name = guest_asset(&text(vm, &names[0])?)?;
    let Some(archive) = prepare_file(e, &name, 0, 0)? else {
        // Preserve the archive rather than reproduce a retail native failure.
        return Ok(None);
    };
    let (file, next, pair) = {
        let mut fs = e.files()?;
        let [file] = fs.bundles[old].files.as_slice() else {
            return Err(host("Unity 2017 patch requires one manifest CAB"));
        };
        let file = *file;
        let original = &fs.files[file];
        let pair = manifest_pair(&original.file)
            .ok_or_else(|| host("Unity 2017 patch requires a manifest-only bundle"))?;
        let platform = original.file.platform;
        let cab = original.name.clone();
        let nodes: Vec<_> = archive.nodes.iter().filter(|n| n.flags & 4 != 0).collect();
        if nodes.len() != 1 || crate::native::assets::key(&nodes[0].path) != cab {
            return Err(host("Unity 2017 patch requires an unchanged CAB identity"));
        }
        let checkpoint = fs.patch_snapshot();
        fs.unload_bundle(old);
        let next = fs.open_bundle_validated(&name, archive, |_, sf| {
            anyhow::ensure!(
                sf.unity_version == VERSION
                    && sf.platform == platform
                    && manifest_pair(sf) == Some(pair),
                "Unity 2017 patch manifest identity or platform differs"
            );
            Ok(())
        });
        match next {
            Ok(index) => {
                let new_file = fs.bundles[index].files[0];
                if let Err(err) = fs.decode(Source {
                    file: new_file,
                    path_id: pair.1,
                }) {
                    fs.restore_patch(checkpoint, &[old]);
                    return Err(anyhow_err(err));
                }
                fs.invalidate_external_targets(&[old]);
                (file, new_file, pair)
            }
            Err(err) => {
                fs.restore_patch(checkpoint, &[old]);
                return Err(anyhow_err(err));
            }
        }
    };
    if let Some(id) = e
        .loaded
        .lock()
        .map_err(|_| host("loaded lock"))?
        .remove(&Source {
            file,
            path_id: pair.1,
        })
    {
        // A resident manifest has a persistent instance slot in the player.
        // Retail destroys its wrapper; resolving that warm slot yields null.
        e.world()?.forget(vm, id)?;
        e.files()?.unavailable_after_patch.insert(Source {
            file: next,
            path_id: pair.1,
        });
    }
    let mut b = e.bundles()?;
    let previous = b
        .live
        .remove(&target)
        .ok_or_else(|| host("patch target expired"))?;
    vm.set_field(target, "m_CachedPtr", Value::NativeInt(0))?;
    b.patched_2017_wrappers
        .insert(previous.name, previous.wrapper);
    Ok(None)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::native::{bind, session};
    use anyhow::Context;
    use crysirror_core::service::ClientStorage;
    use std::{env, fs, path::PathBuf, sync::Arc};

    struct FixtureStorage(PathBuf);
    impl ClientStorage for FixtureStorage {
        fn read(&self, path: &VfsPath) -> crysirror_core::Result<Vec<u8>> {
            let Some(name) = path.relative().strip_prefix("patch-fixtures/") else {
                return Err(crysirror_core::Error::NotFound);
            };
            fs::read(self.0.join(name)).map_err(|_| crysirror_core::Error::NotFound)
        }
        fn write_atomic(&self, _: &VfsPath, _: &[u8]) -> crysirror_core::Result<()> {
            Err(crysirror_core::Error::ReadOnly)
        }
        fn remove(&self, _: &VfsPath) -> crysirror_core::Result<()> {
            Err(crysirror_core::Error::ReadOnly)
        }
        fn list(&self, _: Mount, _: &str) -> crysirror_core::Result<Vec<String>> {
            Ok(vec![])
        }
    }

    #[test]
    #[ignore = "requires original installed EC assemblies and the disposable stock patch fixture"]
    fn ec2017_asset_bundle_patch_remaps_cold_manifest_and_invalidates_warm() -> anyhow::Result<()> {
        const BUNDLE: &str = "UnityEngine.AssetBundle";
        const MANIFEST: &str = "UnityEngine.AssetBundleManifest";
        let md = PathBuf::from(env::var_os("UNITY_MODULES_2017").context("Unity assemblies")?);
        let fixture = PathBuf::from(
            env::var_os("UNITY_2017_PATCH_FIXTURE").context("stock fixture directory")?,
        );
        let cold_ref = fs::read_to_string(fixture.join("stock-dependentCold.txt"))?;
        let warm_ref = fs::read_to_string(fixture.join("stock-dependentWarm.txt"))?;
        let mismatch_ref = fs::read_to_string(fixture.join("stock-mismatch.txt"))?;
        assert!(cold_ref.contains("dependent after 16292:adv/77.unity3d"));
        assert!(warm_ref.contains("dependent after null"));
        assert!(mismatch_ref.contains("sameWrapper True arrNull False"));

        for warm in [false, true] {
            let mut e = session::empty_engine(VERSION, [32, 16]);
            Arc::get_mut(&mut e).unwrap().storage = Arc::new(FixtureStorage(fixture.clone()));
            let mut vm = Runtime::with_game_config(Default::default());
            let mscorlib = vm.load_assembly(&fs::read(md.join("mscorlib.dll"))?)?;
            let core = vm.load_assembly(&fs::read(md.join("UnityEngine.CoreModule.dll"))?)?;
            let ab = vm.load_assembly(&fs::read(md.join("UnityEngine.AssetBundleModule.dll"))?)?;
            bind::install(&mut vm, &e);
            let load = vm.find_method(core, BUNDLE, "LoadAsset_Internal", 2)?;
            let names = vm.find_method(core, MANIFEST, "GetAllAssetBundles", 0)?;
            let lists = vm.find_method(core, BUNDLE, "GetAllLoadedAssetBundles_Internal", 0)?;
            let patch = vm.find_method(ab, UTILITY, "PatchAssetBundles", 2)?;
            let bundle_ty = vm.find_type(core, BUNDLE)?;
            let string_ty = vm.find_type(mscorlib, "System.String")?;
            let manifest_ty = vm.find_type(core, MANIFEST)?;
            let manifest_type = Value::Object(vm.type_object(&manifest_ty)?);
            let key = Value::Object(vm.string("assetbundlemanifest")?);
            let open = |vm: &mut Runtime, n: &str| -> anyhow::Result<Value> {
                let path = Value::Object(vm.string(&format!("patch-fixtures/{n}"))?);
                Ok(vm
                    .invoke_static(core, BUNDLE, "LoadFromFile", &[path])?
                    .unwrap())
            };
            let asset = |vm: &mut Runtime, b: &Value| -> anyhow::Result<Value> {
                Ok(vm
                    .invoke(
                        load.clone(),
                        &[b.clone(), key.clone(), manifest_type.clone()],
                    )?
                    .unwrap())
            };
            let asset_names = |vm: &mut Runtime, v: &Value| -> anyhow::Result<Vec<String>> {
                let list = vm.invoke(names.clone(), &[v.clone()])?.unwrap();
                vm.array_values(&list)?
                    .iter()
                    .map(|x| Ok(text(vm, x)?))
                    .collect()
            };
            let original = open(&mut vm, "old")?;
            let dependent = open(&mut vm, "dependent")?;
            let targets = Value::Object(vm.new_array(bundle_ty.clone(), vec![original.clone()])?);
            let blank = Value::Object(vm.new_array(string_ty.clone(), vec![])?);
            let before = if warm {
                let v = asset(&mut vm, &dependent)?;
                assert_eq!(asset_names(&mut vm, &v)?[0], "adv/11.unity3d");
                v
            } else {
                Value::Null
            };
            let alive = |vm: &mut Runtime, v: &Value| -> anyhow::Result<bool> {
                Ok(vm
                    .get_field(v.as_object()?, "m_CachedPtr")?
                    .as_native_int()?
                    != 0)
            };
            vm.invoke(patch.clone(), &[targets.clone(), blank])?;
            assert!(alive(&mut vm, &original)?);
            let replacement = Value::Object(vm.string("patch-fixtures/new")?);
            let paths = Value::Object(vm.new_array(string_ty, vec![replacement])?);
            vm.invoke(patch, &[targets.clone(), paths])?;
            assert_eq!(vm.array_values(&targets)?, vec![original.clone()]);
            assert!(!alive(&mut vm, &original)?);
            assert!(alive(&mut vm, &dependent)?);
            let error = asset(&mut vm, &original).unwrap_err();
            assert!(format!("{error:#}").contains("System.NullReferenceException"));
            let after = asset(&mut vm, &dependent)?;
            if warm {
                assert!(after.is_null());
                assert!(!alive(&mut vm, &before)?);
            } else {
                assert_eq!(
                    asset_names(&mut vm, &after)?,
                    [
                        "adv/77.unity3d",
                        "adv/info/11.unity3d",
                        "adv/thumb/11.unity3d"
                    ]
                );
            }
            assert!(open(&mut vm, "new")?.is_null());
            let values = vm.invoke(lists, &[])?.unwrap();
            assert_eq!(vm.array_values(&values)?, vec![original.clone()]);
            assert_eq!(e.files()?.unavailable_after_patch.len(), usize::from(warm));
        }
        Ok(())
    }
}
