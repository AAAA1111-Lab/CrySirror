// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use crysirror_dotnet::clr::MethodHandle;
use glam::Vec3;
use std::{env, fs, path::PathBuf};

fn array_upload(
    vm: &Runtime,
    core: usize,
    owner: &TypeHandle,
    primitive: TypeSig,
) -> anyhow::Result<MethodHandle> {
    let m = vm.assembly(core)?;
    let methods = m
        .type_def(owner.token)?
        .methods
        .iter()
        .copied()
        .filter(|token| {
            m.method(*token).is_ok_and(|f| {
                f.name == "SetIndices"
                    && f.body.is_some()
                    && f.signature.generic_arity == 0
                    && matches!(f.signature.params.as_slice(), [
                    TypeSig::SzArray(elem), TypeSig::I4, TypeSig::I4, TypeSig::ValueType(_),
                    TypeSig::I4, TypeSig::Bool, TypeSig::I4
                ] if **elem == primitive)
            })
        })
        .collect::<Vec<_>>();
    let [token] = methods.as_slice() else {
        anyhow::bail!("missing original ranged managed Mesh.SetIndices overload: {primitive:?}");
    };
    Ok(MethodHandle::new(core, *token))
}

#[test]
#[ignore = "requires exact original recent Linux Mono player modules"]
fn original_mesh_managed_index_slices_publish_only_requested_submesh() -> anyhow::Result<()> {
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
    let e = session::empty_engine_for_target(&v, [640, 480], Some(24));
    bind::install(&mut vm, &e);
    let owner = vm.find_type(core, MESH)?;
    let obj = Value::Object(vm.new_object(&owner)?);
    let _obj = vm.root(obj.as_object()?)?;
    let ctor = vm.find_method(core, MESH, ".ctor", 0)?;
    vm.invoke(ctor, std::slice::from_ref(&obj))?;
    let id = e.world()?.id(&obj)?;
    let vec3 = vm.find_type(core, "UnityEngine.Vector3")?;
    let points = (0..6)
        .map(|i| {
            e.layouts
                .new_vec3(&mut vm, Vec3::new(i as f32, i as f32 % 2., 0.))
        })
        .collect::<R<Vec<_>>>()?;
    let vertices = Value::Object(vm.new_array(vec3, points)?);
    let write = vm.find_method(core, MESH, "set_vertices", 1)?;
    vm.invoke(write, &[obj.clone(), vertices])?;
    let sub_count = vm.find_method(core, MESH, "set_subMeshCount", 1)?;
    vm.invoke(sub_count, &[obj.clone(), Value::I32(2)])?;
    let int = vm.builtin("System.Int32");
    let boolean = vm.builtin("System.Boolean");
    let get = vm.find_method_by_signature(&owner, "GetIndices", &[int.clone(), boolean.clone()])?;
    let whole = vm.find_method(core, MESH, "get_triangles", 0)?;
    for (sub, name, primitive, base, indices, expected) in [
        (
            0,
            "System.Int32",
            TypeSig::I4,
            0,
            [17, 0, 1, 2, 55],
            [0, 1, 2],
        ),
        (
            1,
            "System.UInt16",
            TypeSig::U2,
            3,
            [19, 2, 1, 0, 32],
            [5, 4, 3],
        ),
    ] {
        let ty = vm.builtin(name);
        let array = vm.new_array(ty, indices.map(Value::I32).to_vec())?;
        let _array = vm.root(array)?;
        let setter = array_upload(&vm, core, &owner, primitive)?;
        let args = |offset, base| {
            [
                obj.clone(),
                Value::Object(array),
                Value::I32(offset),
                Value::I32(3),
                Value::I32(0),
                Value::I32(sub),
                Value::I32(1),
                Value::I32(base),
            ]
        };
        vm.invoke(setter.clone(), &args(1, base))
            .with_context(|| format!("original ranged Mesh.SetIndices({name}[])"))?;
        let live = mesh(&e, id)?.revision;
        assert!(vm.invoke(setter.clone(), &args(1, 77)).is_err());
        assert_eq!(mesh(&e, id)?.revision, live);
        let value = vm
            .invoke(get.clone(), &[obj.clone(), Value::I32(sub), Value::I32(1)])?
            .context("original per-submesh readback")?;
        assert_eq!(vm.array_values(&value)?, expected.map(Value::I32));
    }
    let mut list_ty = vm.builtin("System.Collections.Generic.List`1");
    list_ty.generic_args = vec![int.clone()].into();
    let list = vm.new_list(&list_ty, [1, 2, 0].map(Value::I32).to_vec())?;
    let _list = vm.root(list)?;
    let set_list = vm.find_method_by_signature(
        &owner,
        "SetTriangles",
        &[list_ty, int.clone(), boolean, int],
    )?;
    assert!(vm.assembly(core)?.method(set_list.token)?.body.is_some());
    vm.invoke(
        set_list,
        &[
            obj.clone(),
            Value::Object(list),
            Value::I32(0),
            Value::I32(0),
            Value::I32(0),
        ],
    )
    .context("original managed List<Int32> SetTriangles")?;
    let result = vm
        .invoke(whole, &[obj])?
        .context("whole-mesh triangle readback")?;
    assert_eq!(
        vm.array_values(&result)?,
        [1, 2, 0, 5, 4, 3].map(Value::I32)
    );
    println!(
        "{v}: original UInt16 and Int32 managed index ranges plus List<Int32> triangles update just the selected CPU submesh"
    );
    Ok(())
}
