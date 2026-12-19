// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact original recent Linux Mono Unity framework"]
fn original_mesh_vertex_descriptors_resize_and_reuse_typed_lists() -> anyhow::Result<()> {
    let v = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for name in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ManagedKernelModule.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        if dir.join(name).is_file() {
            vm.load_assembly(&fs::read(dir.join(name))?)?;
        }
    }
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e0 = session::empty_engine_for_target(&v, [320, 180], Some(19));
    bind::install(&mut vm, &e0);
    assert!(!vm.has_any_binding(MESH, SLOT, 2, true));
    let e = session::empty_engine_for_target(&v, [320, 180], Some(24));
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(MESH, SLOT, 2, true));
    let owner = vm.find_type(core, MESH)?;
    let ty = vm.find_type(core, DESC)?;
    let mesh = Value::Object(vm.new_object(&owner)?);
    let _mesh = vm.root(mesh.as_object()?)?;
    let ctor = vm.find_method(core, MESH, ".ctor", 0)?;
    vm.invoke(ctor, std::slice::from_ref(&mesh))?;
    let int = vm.builtin("System.Int32");
    let array = vm.signature_type(
        core,
        &TypeSig::SzArray(Box::new(TypeSig::ValueType(ty.token))),
        &[],
        &[],
    )?;
    let set = vm.find_method_by_signature(&owner, "SetVertexBufferParams", &[int, array])?;
    let mut list_ty = vm.builtin("System.Collections.Generic.List`1");
    list_ty.generic_args = vec![ty.clone()].into();
    let get = vm.find_method_by_signature(&owner, "GetVertexAttributes", &[list_ty.clone()])?;
    assert!(vm.assembly(core)?.method(get.token)?.body.is_some());
    let expected = [[0., 0., 3., 0.], [3., 2., 4., 1.], [4., 1., 2., 1.]];
    let values = expected
        .iter()
        .map(|x| e.layouts.make(&mut vm, DESC, x))
        .collect::<R<Vec<_>>>()?;
    let array = Value::Object(vm.new_array(ty.clone(), values)?);
    vm.invoke(set.clone(), &[mesh.clone(), Value::I32(4), array])?;
    let mut lists = Vec::new();
    for initial in [8, 0, 1] {
        let seed = vm.default_value(&ty)?;
        let list = vm.new_list(&list_ty, vec![seed; initial])?;
        let _list = vm.root(list)?;
        let (old, _) = vm.list_backing(list)?;
        let _old = vm.root(old)?;
        let bytes = vm.resource_usage()?.native_buffer_bytes;
        assert_eq!(
            vm.invoke(get.clone(), &[mesh.clone(), Value::Object(list)])
                .with_context(|| format!("original descriptor List from {initial} capacity"))?,
            Some(Value::I32(3))
        );
        let (now, n) = vm.list_backing(list)?;
        assert_eq!(n, 3);
        if initial >= n {
            assert_eq!(now, old);
        } else {
            assert_ne!(now, old);
        }
        let values = vm.array_values(&Value::Object(now))?;
        for (actual, expected) in values.iter().zip(expected) {
            assert_eq!(e.layouts.read(&mut vm, DESC, actual)?, expected);
        }
        assert_eq!(vm.resource_usage()?.native_buffer_bytes, bytes);
        lists.push(_list);
    }
    let first = e.layouts.make(&mut vm, DESC, &expected[0])?;
    let array = Value::Object(vm.new_array(ty, vec![first])?);
    vm.invoke(set, &[mesh.clone(), Value::I32(4), array])?;
    for list in &lists {
        let list = list.object();
        let (old, _) = vm.list_backing(list)?;
        assert_eq!(
            vm.invoke(get.clone(), &[mesh.clone(), Value::Object(list)])?,
            Some(Value::I32(1))
        );
        assert_eq!(vm.list_backing(list)?, (old, 1));
    }
    println!(
        "{v}: original GetVertexAttributes List grows from zero/short capacity, reuses sufficient backing, then shrinks without leaking native copies"
    );
    Ok(())
}
