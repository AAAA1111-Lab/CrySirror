// SPDX-License-Identifier: MPL-2.0
//! Application scene queries predating the managed SceneManager wrappers.
//! Unity 1.6 calls private internal methods; 2.6–5.2 marks the getters
//! themselves InternalCall. 5.3 retains only get_levelCount as native.
use super::{Runtime, Shared, Value, on};
use crysirror_dotnet::clr::metadata::TypeSig;

const APP: &str = "UnityEngine.Application";

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some(module) = vm
        .assemblies()
        .find(|(_, a)| a.name == "UnityEngine")
        .map(|(id, _)| id)
    else {
        return;
    };
    for (public, internal, result) in [
        (
            "get_loadedLevel",
            "Internal_Get_Custom_PropLoadedLevel",
            TypeSig::I4,
        ),
        (
            "get_loadedLevelName",
            "Internal_Get_Custom_PropLoadedLevelName",
            TypeSig::String,
        ),
        (
            "get_levelCount",
            "Internal_Get_Custom_PropLevelCount",
            TypeSig::I4,
        ),
    ] {
        for name in [public, internal] {
            let Ok(handle) = vm.find_method(module, APP, name, 0) else {
                continue;
            };
            let Ok(m) = vm.assembly(module).and_then(|a| a.method(handle.token)) else {
                continue;
            };
            // Never mask a managed wrapper, even on a mixed-generation DLL.
            if m.body.is_some()
                || m.impl_flags & 0x1000 == 0
                || m.impl_flags & 3 == 3
                || m.flags & 0x0410 != 0x10
                || m.signature.has_this
                || m.signature.generic_arity != 0
                || m.signature.return_type != result
            {
                continue;
            }
            on(vm, e, APP, &[name], 0, true, move |e, vm, _| {
                if public == "get_levelCount" {
                    return Ok(Some(Value::I32(e.build_scenes.len() as i32)));
                }
                let w = e.world()?;
                let scene = w.scene(w.active_scene);
                if public == "get_loadedLevel" {
                    return Ok(Some(Value::I32(scene.map_or(-1, |s| s.build_index))));
                }
                let name = scene.map(|s| s.name.clone());
                drop(w);
                match name {
                    Some(name) => e.string(vm, &name),
                    None => Ok(Some(Value::Null)),
                }
            });
        }
    }
}

#[test]
#[ignore = "set UNITY_FRAMEWORK_DIR and UNITY_FRAMEWORK_VERSION to an original standalone 1.6–5.5 Mono profile"]
fn original_scene_queries() -> anyhow::Result<()> {
    use std::{env, fs, path::PathBuf, sync::Arc};
    let mut vm = Runtime::with_game_config(Default::default());
    let path = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?).join("UnityEngine.dll");
    let module = vm.load_assembly(&fs::read(path)?)?;
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let mut e = crate::native::session::empty_engine(&version, [800, 450]);
    Arc::get_mut(&mut e).unwrap().build_scenes = vec![
        "Assets/Boot.unity".into(),
        "Assets/Other.unity".into(),
        "Assets/広場.unity".into(),
    ];
    crate::native::bind::install(&mut vm, &e);
    let add = |name: &str, index: i32| -> anyhow::Result<i32> {
        let mut w = e.world()?;
        let h = w.new_scene(name, &format!("Assets/{name}.unity"), index);
        w.scene_mut(h).unwrap().loaded = true;
        Ok(h)
    };
    let active = add("広場", 2)?;
    let other = add("Boot", 0)?;
    for (handle, index, name) in [(active, 2, "広場"), (other, 0, "Boot")] {
        e.world()?.active_scene = handle;
        for getter in ["get_loadedLevel", "get_loadedLevelName", "get_levelCount"] {
            let method = vm.find_method(module, APP, getter, 0)?;
            if vm.assembly(module)?.method(method.token)?.body.is_some() {
                assert!(!vm.has_any_binding(APP, getter, 0, true), "masked {getter}");
            }
            let value = vm.invoke(method, &[])?.unwrap();
            match getter {
                "get_loadedLevel" => assert_eq!(value, Value::I32(index)),
                "get_loadedLevelName" => assert_eq!(crate::native::text(&vm, &value)?, name),
                _ => assert_eq!(value, Value::I32(3)),
            }
        }
    }
    Ok(())
}
