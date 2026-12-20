// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind::core::create_game_object, session};
use crysirror_dotnet::clr::value::ManagedByRef;

const SC: &str = "UnityEngine.SceneManagement.Scene";
const SM: &str = "UnityEngine.SceneManagement.SceneManager";
const SH: &str = "UnityEngine.SceneManagement.SceneHandle";

#[test]
#[ignore = "requires original Unity Mono Player framework assemblies"]
fn installed_scene_handle_state_follows_original_cil() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("UNITY_FRAMEWORK_DIR")?);
    let version = std::env::var("UNITY_FRAMEWORK_VERSION")?;
    let mut vm = Runtime::with_game_config(Default::default());
    for name in ["mscorlib.dll", "Unity.Scripting.dll"] {
        let dep = std::env::var_os("UNITY_SUPPORT_DIR")
            .map(std::path::PathBuf::from)
            .map(|p| p.join(name))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| dir.join(name));
        if dep.is_file() {
            vm.load_assembly(&std::fs::read(dep)?)?;
        }
    }
    let a = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine(&version, [1280, 720]);
    crate::native::bind::install(&mut vm, &e);
    let (first, next) = {
        let mut w = e.world()?;
        let first = w.new_scene("A", "A.unity", 5);
        let next = w.new_scene("B", "B.unity", 7);
        w.scene_mut(first).unwrap().loaded = true;
        w.active_scene = first;
        (first, next)
    };
    let parent = create_game_object(&e, &mut vm, None, "Root", false)?;
    let sub = create_game_object(&e, &mut vm, None, "Sub", false)?;
    let p = e.world()?.transform_of(parent)?;
    let c = e.world()?.transform_of(sub)?;
    e.world()?.set_parent(c, Some(p), false)?;
    let test_call = |vm: &mut Runtime,
                     class: &str,
                     name: &str,
                     is_instance: bool,
                     args: &[Value]|
     -> anyhow::Result<Value> {
        let m = vm.find_method(a, class, name, args.len() - usize::from(is_instance))?;
        assert!(
            vm.assembly(a)?.method(m.token)?.body.is_some(),
            "{class}::{name} is not original CIL"
        );
        Ok(vm.invoke(m, args)?.unwrap())
    };
    let active = test_call(&mut vm, SM, "GetActiveScene", false, &[])?;
    let verify = |vm: &mut Runtime,
                  scene: &Value,
                  valid: i32,
                  loaded: i32,
                  state: i32,
                  build_index: i32,
                  root_count: i32|
     -> anyhow::Result<()> {
        for (name, value) in [
            ("IsValid", valid),
            ("get_isLoaded", loaded),
            ("get_loadingState", state),
            ("get_buildIndex", build_index),
            ("get_rootCount", root_count),
        ] {
            assert_eq!(
                test_call(vm, SC, name, true, std::slice::from_ref(scene))?.as_i32()?,
                value,
                "{version} {name}"
            );
        }
        Ok(())
    };
    verify(&mut vm, &active, 1, 1, 2, 5, 1)?;
    let pending = test_call(&mut vm, SM, "GetSceneAt", false, &[Value::I32(1)])?;
    verify(&mut vm, &pending, 1, 0, 0, 7, 0)?;
    assert_eq!(
        test_call(&mut vm, SM, "SetActiveScene", false, &[pending.clone()])?,
        Value::I32(0)
    );
    assert_eq!(e.world()?.active_scene, first);
    e.world()?.scene_mut(next).unwrap().loaded = true;
    assert_eq!(
        test_call(&mut vm, SM, "SetActiveScene", false, &[pending.clone()])?,
        Value::I32(1)
    );
    // Same original Scene struct kept by the guest now sees the loaded state.
    verify(&mut vm, &pending, 1, 1, 2, 7, 0)?;
    assert_eq!(e.world()?.active_scene, next);
    let before_remove = test_call(&mut vm, SM, "GetActiveScene", false, &[])?;
    assert_eq!(
        test_call(
            &mut vm,
            SC,
            "op_Equality",
            false,
            &[pending.clone(), before_remove]
        )?,
        Value::I32(1)
    );

    if let Ok(sh) = vm.find_type(a, SH) {
        let token = vm.find_method(a, SC, "get_handle", 0)?;
        let returned = vm.invoke(token, std::slice::from_ref(&pending))?.unwrap();
        let i32_ty = vm.builtin("System.Int32");
        let implicit = vm.find_method_by_signature(&sh, "op_Implicit", &[i32_ty])?;
        let official = vm.invoke(implicit, &[Value::I32(next)])?.unwrap();
        assert_eq!(
            returned, official,
            "{version} handle matches original int->SceneHandle conversion"
        );

        let native = vm.find_method(a, SC, "IsValidInternal_Injected", 1)?;
        assert!(vm.invoke(native.clone(), &[official.clone()]).is_err());
        let vector = vm.find_type(a, "UnityEngine.Vector3")?;
        let zero = e.layouts.new_vec3(&mut vm, glam::Vec3::ZERO)?;
        let arr = vm.new_array(vector, vec![zero])?;
        let _root = vm.root(arr)?;
        let v = Value::ByRef(ManagedByRef::ArrayElement {
            array: arr,
            index: 0,
        });
        assert!(vm.invoke(native.clone(), &[v]).is_err());
        if let Ok(from_raw) = vm.find_method(a, SH, "FromRawData", 1) {
            let contaminated = vm
                .invoke(from_raw, &[Value::I64((1i64 << 40) | i64::from(next))])?
                .unwrap();
            // 6000.4's original FromRawData truncates inside managed CIL.
            // 6000.5+ preserves all bits and must not alias this adapter id.
            let already_narrowed = contaminated == official;
            let arr = vm.new_array(sh, vec![contaminated])?;
            let _root = vm.root(arr)?;
            let handle = Value::ByRef(ManagedByRef::ArrayElement {
                array: arr,
                index: 0,
            });
            assert_eq!(
                vm.invoke(native, &[handle])?,
                Some(Value::I32(i32::from(already_narrowed))),
                "{version} retain the entire raw handle received from original CIL"
            );
        }
    } else {
        let returned = test_call(
            &mut vm,
            SC,
            "get_handle",
            true,
            std::slice::from_ref(&pending),
        )?;
        assert_eq!(returned, Value::I32(next));
    }

    let doomed = create_game_object(&e, &mut vm, None, "Unloaded root", false)?;
    verify(&mut vm, &pending, 1, 1, 2, 7, 1)?;
    // Queue through the real adapter's request path; the public 6.x
    // AsyncOperation pointer-return wrapper is not part of this change.
    let op = request_unload(&e, &mut vm, next, false)?.unwrap();
    let id = op_id(&e, &mut vm, &op)?;
    assert!(!e.with_op(id, |op| op.done)?);
    verify(&mut vm, &pending, 1, 1, 3, 7, 1)?;
    process_requests(&e, &mut vm)?;
    assert!(e.with_op(id, |op| op.done)?);
    assert!(e.world()?.obj(doomed).is_err());
    assert!(e.world()?.obj(parent).is_ok());
    verify(&mut vm, &pending, 0, 0, 0, -1, 0)?;
    assert_eq!(
        test_call(&mut vm, SM, "SetActiveScene", false, &[pending])?,
        Value::I32(0)
    );
    assert_eq!(e.world()?.active_scene, first);
    let invalid = test_call(&mut vm, SM, "GetSceneAt", false, &[Value::I32(99)])?;
    verify(&mut vm, &invalid, 0, 0, 0, -1, 0)?;
    println!(
        "scene-state\t{version}\toriginal scene CIL, active switch, queued world teardown and opaque handle negatives"
    );
    Ok(())
}
