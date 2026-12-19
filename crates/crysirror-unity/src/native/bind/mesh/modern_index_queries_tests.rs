// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use crysirror_dotnet::clr::{MethodHandle, value::ManagedByRef};
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires the exact original modern Linux Mono CoreModule and companions"]
fn original_mesh_submesh_index_queries_reuse_typed_lists_and_apply_base_vertex()
-> anyhow::Result<()> {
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
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let engine = session::empty_engine_for_target(&v, [640, 480], Some(24));
    bind::install(&mut vm, &engine);
    let mesh_ty = vm.find_type(asm, MESH)?;
    let desc = vm.find_type(asm, "UnityEngine.Rendering.SubMeshDescriptor")?;
    let i32t = vm.builtin(INT);
    let bt = vm.builtin(BOOL);
    let sample = Value::Object(vm.new_object(&mesh_ty)?);
    let _sample = vm.root(sample.as_object()?)?;
    let ctor = vm.find_method(asm, MESH, ".ctor", 0)?;
    vm.invoke(ctor, std::slice::from_ref(&sample))?;
    let vec3 = vm.find_type(asm, "UnityEngine.Vector3")?;
    let points = (0..8)
        .map(|i| {
            engine.layouts.make(
                &mut vm,
                "UnityEngine.Vector3",
                &[i as f32, (i % 2) as f32, 0.],
            )
        })
        .collect::<R<_>>()?;
    let points = Value::Object(vm.new_array(vec3, points)?);
    let position = vm.find_method(asm, MESH, "set_vertices", 1)?;
    vm.invoke(position, &[sample.clone(), points])?;
    let set_index = vm.find_method(asm, MESH, "SetIndexBufferParams", 2)?;
    vm.invoke(set_index, &[sample.clone(), Value::I32(9), Value::I32(1)])?;
    let upload = {
        let module = vm.assembly(asm)?;
        let found: Vec<_> = module
            .type_def(mesh_ty.token)?
            .methods
            .iter()
            .copied()
            .filter(|k| {
                module.method(*k).is_ok_and(|f| {
                    f.name == "SetIndexBufferData"
                        && f.body.is_some()
                        && f.signature.generic_arity == 1
                        && matches!(f.signature.params.first(), Some(TypeSig::SzArray(_)))
                })
            })
            .collect();
        let [token] = found.as_slice() else {
            anyhow::bail!("missing exact managed-array SetIndexBufferData");
        };
        let mut m = MethodHandle::new(asm, *token);
        m.method_args = vec![vm.builtin("System.UInt32")].into();
        m
    };
    let ints = vm.builtin("System.UInt32");
    let indices = Value::Object(
        vm.new_array(
            ints,
            [7, 0, 2, 1, 7, 2, 1, 0, 7]
                .into_iter()
                .map(Value::I32)
                .collect(),
        )?,
    );
    vm.invoke(
        upload,
        &[
            sample.clone(),
            indices,
            Value::I32(0),
            Value::I32(0),
            Value::I32(9),
            Value::I32(0),
        ],
    )?;
    let count = vm.find_method(asm, MESH, "set_subMeshCount", 1)?;
    vm.invoke(count, &[sample.clone(), Value::I32(2)])?;
    let topology = vm.find_type(asm, "UnityEngine.MeshTopology")?;
    let init =
        vm.find_method_by_signature(&desc, ".ctor", &[i32t.clone(), i32t.clone(), topology])?;
    let base = vm.find_method(
        asm,
        "UnityEngine.Rendering.SubMeshDescriptor",
        "set_baseVertex",
        1,
    )?;
    let assign = vm.find_method(asm, MESH, "SetSubMesh", 3)?;
    for (which, offset, bias) in [(0, 1, 0), (1, 5, 3)] {
        let default = vm.default_value(&desc)?;
        let cell = vm.new_array(desc.clone(), vec![default])?;
        let _cell = vm.root(cell)?;
        let r = ManagedByRef::ArrayElement {
            array: cell,
            index: 0,
        };
        vm.invoke(
            init.clone(),
            &[
                Value::ByRef(r.clone()),
                Value::I32(offset),
                Value::I32(3),
                Value::I32(0),
            ],
        )?;
        vm.invoke(base.clone(), &[Value::ByRef(r.clone()), Value::I32(bias)])?;
        let desc = vm.read_byref(&r)?;
        vm.invoke(
            assign.clone(),
            &[sample.clone(), Value::I32(which), desc, Value::I32(0)],
        )?;
    }

    for name in ["GetIndices", "GetTriangles"] {
        let array_get = vm.find_method_by_signature(&mesh_ty, name, &[i32t.clone(), bt.clone()])?;
        assert!(vm.assembly(asm)?.method(array_get.token)?.body.is_some());
        for (b, raw) in [(false, [2, 1, 0]), (true, [5, 4, 3])] {
            let actual = vm
                .invoke(
                    array_get.clone(),
                    &[sample.clone(), Value::I32(1), Value::I32(i32::from(b))],
                )?
                .context("original selected submesh array")?;
            let values: Vec<_> = raw.into_iter().map(Value::I32).collect();
            assert_eq!(vm.array_values(&actual)?, values, "{name}");
            for element in ["System.Int32", "System.UInt16"] {
                let mut list_ty = vm.builtin("System.Collections.Generic.List`1");
                list_ty.generic_args = vec![vm.builtin(element)].into();
                let list = vm.new_list(&list_ty, vec![Value::I32(77); 8])?;
                let _list = vm.root(list)?;
                let (original, _) = vm.list_backing(list)?;
                let _original = vm.root(original)?;
                let fill = vm.find_method_by_signature(
                    &mesh_ty,
                    name,
                    &[list_ty, i32t.clone(), bt.clone()],
                )?;
                assert!(vm.assembly(asm)?.method(fill.token)?.body.is_some());
                vm.invoke(
                    fill,
                    &[
                        sample.clone(),
                        Value::Object(list),
                        Value::I32(1),
                        Value::I32(i32::from(b)),
                    ],
                )?;
                let (back, len) = vm.list_backing(list)?;
                assert_eq!(back, original);
                assert_eq!(len, 3);
                assert_eq!(
                    &vm.array_values(&Value::Object(back))?[..len],
                    values.as_slice()
                );
            }
        }
    }
    let triangles = vm.find_method(asm, MESH, "get_triangles", 0)?;
    let full = vm
        .invoke(triangles, &[sample.clone()])?
        .context("original aggregate triangles")?;
    assert_eq!(
        vm.array_values(&full)?,
        [0, 2, 1, 5, 4, 3]
            .into_iter()
            .map(Value::I32)
            .collect::<Vec<_>>()
    );
    println!(
        "{v}: original per-submesh index and triangle arrays plus Int32/UInt16 lists use correct base vertex and reuse caller backing"
    );
    Ok(())
}
