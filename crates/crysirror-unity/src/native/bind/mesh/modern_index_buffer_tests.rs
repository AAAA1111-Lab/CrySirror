// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use crysirror_dotnet::clr::{MethodHandle, value::ManagedByRef};
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact original standalone Unity Mono assemblies"]
fn original_mesh_index_buffer_publishes_two_real_submeshes() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    let mut kernel = None;
    for name in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ManagedKernelModule.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        if dir.join(name).is_file() {
            let imported = vm.load_assembly(&fs::read(dir.join(name))?)?;
            if name == "UnityEngine.ManagedKernelModule.dll" {
                kernel = Some(imported);
            }
        }
    }
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let imports = if version == "6000.7.0f1" {
        kernel.context("missing exact original ManagedKernelModule")?
    } else {
        asm
    };
    let wrong = session::empty_engine_for_target(&version, [640, 480], Some(19));
    bind::install(&mut vm, &wrong);
    for (name, n) in [(CONFIG, 3), (MANAGED, 7), (TRACKED, 7), (SET, 4), (GET, 3)] {
        assert!(
            !vm.has_any_binding(MESH, name, n, true),
            "wrong-target Mesh slot: {name}"
        );
    }

    let engine = session::empty_engine_for_target(&version, [640, 480], Some(24));
    bind::install(&mut vm, &engine);
    for (name, n) in [(CONFIG, 3), (MANAGED, 7), (TRACKED, 7), (SET, 4), (GET, 3)] {
        assert!(
            vm.has_any_binding(MESH, name, n, true),
            "missing Mesh slot: {name}"
        );
    }
    let owner = vm.find_type(asm, MESH)?;
    let desc = vm.find_type(asm, DESC)?;
    let i32t = vm.builtin(INT);
    let ctor = vm.find_method(asm, MESH, ".ctor", 0)?;
    let write_positions = vm.find_method(asm, MESH, "set_vertices", 1)?;
    let index_config = vm.find_method(asm, MESH, "SetIndexBufferParams", 2)?;
    let submesh_count_set = vm.find_method(asm, MESH, "set_subMeshCount", 1)?;
    let submesh_count_get = vm.find_method(asm, MESH, "get_subMeshCount", 0)?;
    let desc_constructor = vm.find_method_by_signature(
        &desc,
        ".ctor",
        &[
            i32t.clone(),
            i32t.clone(),
            vm.find_type(asm, "UnityEngine.MeshTopology")?,
        ],
    )?;
    let desc_set_base = vm.find_method(asm, DESC, "set_baseVertex", 1)?;
    let submesh_set = vm.find_method(asm, MESH, "SetSubMesh", 3)?;
    let submesh_get = vm.find_method(asm, MESH, "GetSubMesh", 1)?;
    let triangles = vm.find_method(asm, MESH, "get_triangles", 0)?;
    let first_vertex = vm.find_method(asm, DESC, "get_firstVertex", 0)?;
    let vertex_count = vm.find_method(asm, DESC, "get_vertexCount", 0)?;
    for m in [&index_config, &submesh_set, &submesh_get] {
        assert!(vm.assembly(asm)?.method(m.token)?.body.is_some());
    }
    let upload_method =
        |vm: &Runtime, shape: bool, element: TypeHandle| -> anyhow::Result<MethodHandle> {
            let m = vm.assembly(asm)?;
            let tokens: Vec<_> = m
                .type_def(owner.token)?
                .methods
                .iter()
                .copied()
                .filter(|token| {
                    m.method(*token).is_ok_and(|f| {
                        f.name == "SetIndexBufferData"
                            && f.signature.generic_arity == 1
                            && f.body.is_some()
                            && if shape {
                                matches!(
                                    f.signature.params.first(),
                                    Some(TypeSig::GenericInst {
                                        is_value_type: true,
                                        ..
                                    })
                                )
                            } else {
                                matches!(f.signature.params.first(), Some(TypeSig::SzArray(_)))
                            }
                    })
                })
                .collect();
            let [token] = tokens.as_slice() else {
                anyhow::bail!("not one original public IndexBufferData overload");
            };
            let mut out = MethodHandle::new(asm, *token);
            out.method_args = vec![element].into();
            Ok(out)
        };

    for (format, width, name) in [(0, 2, "System.UInt16"), (1, 4, "System.UInt32")] {
        let mesh_value = Value::Object(vm.new_object(&owner)?);
        let _root = vm.root(mesh_value.as_object()?)?;
        vm.invoke(ctor.clone(), std::slice::from_ref(&mesh_value))?;
        let id = engine.world()?.id(&mesh_value)?;
        let vector = vm.find_type(asm, "UnityEngine.Vector3")?;
        let positions = (0..10)
            .map(|i| {
                engine.layouts.make(
                    &mut vm,
                    "UnityEngine.Vector3",
                    &[i as f32, (i % 3) as f32, 0.],
                )
            })
            .collect::<R<Vec<_>>>()?;
        let pos_array = Value::Object(vm.new_array(vector, positions)?);
        vm.invoke(write_positions.clone(), &[mesh_value.clone(), pos_array])?;
        let configuration = [mesh_value.clone(), Value::I32(9), Value::I32(format)];
        vm.invoke(index_config.clone(), &configuration)?;
        let element = vm.builtin(name);
        let array_upload = upload_method(&vm, false, element.clone())?;
        let native_upload = upload_method(&vm, true, element.clone())?;
        let source = Value::Object(vm.new_array(
            element.clone(),
            [8, 2, 4, 1, 8].into_iter().map(Value::I32).collect(),
        )?);
        vm.invoke(
            array_upload.clone(),
            &[
                mesh_value.clone(),
                source,
                Value::I32(1),
                Value::I32(1),
                Value::I32(3),
                Value::I32(0),
            ],
        )
        .context("original packed array Mesh.SetIndexBufferData")?;

        let mut native = vm.find_type(imports, "Unity.Collections.NativeArray`1")?;
        native.generic_args = vec![element.clone()].into();
        let new = vm.find_method_by_signature(
            &native,
            ".ctor",
            &[
                i32t.clone(),
                vm.find_type(imports, "Unity.Collections.Allocator")?,
                vm.find_type(imports, "Unity.Collections.NativeArrayOptions")?,
            ],
        )?;
        let set_item =
            vm.find_method_by_signature(&native, "set_Item", &[i32t.clone(), element])?;
        let dispose = vm.find_method_by_signature(&native, "Dispose", &[])?;
        let value = vm.default_value(&native)?;
        let carrier = vm.new_array(native, vec![value])?;
        let _carrier = vm.root(carrier)?;
        let byref = ManagedByRef::ArrayElement {
            array: carrier,
            index: 0,
        };
        let reference = Value::ByRef(byref.clone());
        vm.invoke(
            new,
            &[
                reference.clone(),
                Value::I32(5),
                Value::I32(4),
                Value::I32(1),
            ],
        )?;
        for (i, v) in [7, 8, 3, 6, 0].into_iter().enumerate() {
            vm.invoke(
                set_item.clone(),
                &[reference.clone(), Value::I32(i as i32), Value::I32(v)],
            )?;
        }
        let data = vm.read_byref(&byref)?;
        let raw = crate::native::bind::extras::get_field(&mut vm, &data, "m_Buffer")?;
        vm.invoke(
            native_upload,
            &[
                mesh_value.clone(),
                data,
                Value::I32(2),
                Value::I32(5),
                Value::I32(3),
                Value::I32(0),
            ],
        )
        .context("original Persistent NativeArray Mesh.SetIndexBufferData")?;

        // The documented public call order fills the index buffer before
        // changing subMeshCount; this must not erase those staged bytes.
        vm.invoke(
            submesh_count_set.clone(),
            &[mesh_value.clone(), Value::I32(2)],
        )?;
        let witness = [(1, 0, vec![2, 4, 1], 1, 4), (5, 1, vec![3, 6, 0], 1, 7)];
        for (index, (start, base, expected, first, vertices)) in witness.iter().enumerate() {
            let value = vm.default_value(&desc)?;
            let carrier = vm.new_array(desc.clone(), vec![value])?;
            let _carrier = vm.root(carrier)?;
            let byref = ManagedByRef::ArrayElement {
                array: carrier,
                index: 0,
            };
            let d = Value::ByRef(byref.clone());
            vm.invoke(
                desc_constructor.clone(),
                &[d.clone(), Value::I32(*start), Value::I32(3), Value::I32(0)],
            )?;
            vm.invoke(desc_set_base.clone(), &[d, Value::I32(*base)])?;
            let args = [
                mesh_value.clone(),
                Value::I32(index as i32),
                vm.read_byref(&byref)?,
                Value::I32(0),
            ];
            vm.invoke(submesh_set.clone(), &args)?;
            let result = vm
                .invoke(submesh_get.clone(), &args[..2])?
                .context("real GetSubMesh descriptor")?;
            vm.write_byref(&byref, result)?;
            let d = Value::ByRef(byref);
            assert_eq!(
                vm.invoke(first_vertex.clone(), &[d.clone()])?.unwrap(),
                Value::I32(*first)
            );
            assert_eq!(
                vm.invoke(vertex_count.clone(), &[d])?.unwrap(),
                Value::I32(*vertices)
            );
            let snapshot = mesh(&engine, id)?;
            assert_eq!(&snapshot.submeshes[index].indices, expected);
            assert_eq!(snapshot.submeshes[index].base_vertex, *base as u32);
        }
        let public_triangles = vm
            .invoke(triangles.clone(), std::slice::from_ref(&mesh_value))?
            .context("original aggregate Mesh.triangles getter")?;
        assert_eq!(
            super::super::ints(&vm, &public_triangles, 0, 6)?,
            vec![2, 4, 1, 4, 7, 1],
        );
        let snapshot = mesh(&engine, id)?;
        let revision = snapshot.revision;
        drop(snapshot);
        vm.invoke(index_config.clone(), &configuration)?;
        assert_eq!(
            vm.invoke(submesh_count_get.clone(), &[mesh_value.clone()])?
                .unwrap(),
            Value::I32(2)
        );
        assert_eq!(
            mesh(&engine, id)?.revision,
            revision,
            "same format/count must not discard index state"
        );

        let test_upload = vm.find_method(asm, MESH, TRACKED, 7)?;
        for (offset, dest, shape) in [(0, 8, width), (4, 0, width), (0, 1, 8)] {
            assert!(
                vm.invoke(
                    test_upload.clone(),
                    &[
                        Value::NativeInt(id as isize),
                        raw.clone(),
                        Value::I32(offset),
                        Value::I32(dest),
                        Value::I32(3),
                        Value::I32(shape),
                        Value::I32(0),
                    ]
                )
                .is_err()
            );
            assert_eq!(mesh(&engine, id)?.revision, revision);
        }
        vm.invoke(dispose, &[reference])?;
        assert!(
            vm.invoke(
                test_upload,
                &[
                    Value::NativeInt(id as isize),
                    raw,
                    Value::I32(0),
                    Value::I32(0),
                    Value::I32(3),
                    Value::I32(width),
                    Value::I32(0),
                ]
            )
            .is_err()
        );
        assert_eq!(mesh(&engine, id)?.revision, revision);
        vm.invoke(
            index_config.clone(),
            &[mesh_value.clone(), Value::I32(3), Value::I32(1 - format)],
        )?;
        assert_eq!(
            vm.invoke(submesh_count_get.clone(), &[mesh_value])?
                .unwrap(),
            Value::I32(1)
        );
        assert!(mesh(&engine, id)?.submeshes[0].indices.is_empty());
    }
    println!(
        "{version}: genuine index-buffer array and Persistent NativeArray writes publish two CPU triangles across submesh resize/firstVertex/baseVertex, UInt16 and UInt32"
    );
    Ok(())
}
