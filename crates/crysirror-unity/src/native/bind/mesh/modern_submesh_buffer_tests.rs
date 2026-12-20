// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use crysirror_dotnet::clr::{MethodHandle, value::ManagedByRef};
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact original standalone Unity Mono assemblies"]
fn original_bulk_mesh_submeshes_publish_atomically_and_keep_total_indices() -> anyhow::Result<()> {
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
            let m = vm.load_assembly(&fs::read(dir.join(name))?)?;
            if name == "UnityEngine.ManagedKernelModule.dll" {
                kernel = Some(m);
            }
        }
    }
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let imports = if version == "6000.7.0f1" {
        kernel.context("exact original ManagedKernelModule")?
    } else {
        asm
    };
    let wrong = session::empty_engine_for_target(&version, [640, 480], Some(19));
    bind::install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(MESH, ARRAY, 5, true));

    let e = session::empty_engine_for_target(&version, [640, 480], Some(24));
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(MESH, ARRAY, 5, true));
    assert!(vm.has_any_binding(MESH, TRACKED, 5, true));
    assert!(vm.has_any_binding(MESH, TOTAL, 1, true));
    let mesh_ty = vm.find_type(asm, MESH)?;
    let mesh = Value::Object(vm.new_object(&mesh_ty)?);
    let _mesh = vm.root(mesh.as_object()?)?;
    let constructor = vm.find_method(asm, MESH, ".ctor", 0)?;
    vm.invoke(constructor, std::slice::from_ref(&mesh))?;
    let id = e.world()?.id(&mesh)?;
    let vector = vm.find_type(asm, "UnityEngine.Vector3")?;
    let vertices = (0..8)
        .map(|x| {
            e.layouts.make(
                &mut vm,
                "UnityEngine.Vector3",
                &[x as f32, (x % 3) as f32, 0.],
            )
        })
        .collect::<R<Vec<_>>>()?;
    let vertices = Value::Object(vm.new_array(vector, vertices)?);
    let positions = vm.find_method(asm, MESH, "set_vertices", 1)?;
    vm.invoke(positions, &[mesh.clone(), vertices])?;
    let configure = vm.find_method(asm, MESH, "SetIndexBufferParams", 2)?;
    vm.invoke(configure, &[mesh.clone(), Value::I32(9), Value::I32(0)])?;
    let index = vm.builtin("System.UInt16");
    let values = Value::Object(
        vm.new_array(
            index.clone(),
            [7, 2, 4, 1, 7, 3, 6, 0, 7]
                .into_iter()
                .map(Value::I32)
                .collect(),
        )?,
    );
    let generic = |vm: &Runtime,
                   name: &str,
                   arg: TypeHandle,
                   arity: usize,
                   is_array: bool|
     -> anyhow::Result<MethodHandle> {
        let m = vm.assembly(asm)?;
        let terms = m
            .type_def(mesh_ty.token)?
            .methods
            .iter()
            .filter_map(|t| m.method(*t).ok())
            .filter(|p| {
                p.name == name
                    && p.signature.generic_arity == 1
                    && p.signature.params.len() == arity
                    && p.body.is_some()
                    && if is_array {
                        matches!(p.signature.params.first(), Some(TypeSig::SzArray(_)))
                    } else {
                        matches!(
                            p.signature.params.first(),
                            Some(TypeSig::GenericInst {
                                is_value_type: true,
                                ..
                            })
                        )
                    }
            })
            .collect::<Vec<_>>();
        let [term] = terms.as_slice() else {
            anyhow::bail!("ambiguous original generic Mesh method")
        };
        let mut method = MethodHandle::new(asm, term.token);
        method.method_args = vec![arg].into();
        Ok(method)
    };
    let upload = generic(&vm, "SetIndexBufferData", index, 5, true)?;
    vm.invoke(
        upload,
        &[
            mesh.clone(),
            values,
            Value::I32(0),
            Value::I32(0),
            Value::I32(9),
            Value::I32(0),
        ],
    )?;

    let descriptor = vm.find_type(asm, DESC)?;
    let i32t = vm.builtin("System.Int32");
    let typ = vm.find_type(asm, "UnityEngine.MeshTopology")?;
    let new =
        vm.find_method_by_signature(&descriptor, ".ctor", &[i32t.clone(), i32t.clone(), typ])?;
    let base_set = vm.find_method(asm, DESC, "set_baseVertex", 1)?;
    let mut rows = Vec::new();
    let mut row_roots = Vec::new();
    for (first, base) in [(8, 0), (5, 1), (1, 0)] {
        let out = vm.default_value(&descriptor)?;
        let array = vm.new_array(descriptor.clone(), vec![out])?;
        row_roots.push(vm.root(array)?);
        let entry = ManagedByRef::ArrayElement { array, index: 0 };
        let target = Value::ByRef(entry.clone());
        vm.invoke(
            new.clone(),
            &[
                target.clone(),
                Value::I32(first),
                Value::I32(3),
                Value::I32(0),
            ],
        )?;
        vm.invoke(base_set.clone(), &[target, Value::I32(base)])?;
        rows.push(vm.read_byref(&entry)?);
    }
    let array_type = vm.sz_array_type(&descriptor)?;
    let flags = vm.find_type(asm, FLAGS)?;
    let public_array = vm.find_method_by_signature(
        &mesh_ty,
        "SetSubMeshes",
        &[array_type, i32t.clone(), i32t.clone(), flags],
    )?;
    let original_total = vm.find_method(asm, MESH, "GetTotalIndexCount", 0)?;
    if !matches!(
        version.as_str(),
        "2023.1.22f1" | "2023.2.22f1" | "6000.0.85f2" | "6000.1.17f1"
    ) {
        let active = vm.find_method(asm, MESH, "get_isLodSelectionActive", 0)?;
        assert!(vm.assembly(asm)?.method(active.token)?.body.is_some());
        assert_eq!(
            vm.invoke(active, std::slice::from_ref(&mesh))?.unwrap(),
            Value::I32(0)
        );
    }
    let triangles = vm.find_method(asm, MESH, "get_triangles", 0)?;
    assert!(vm.assembly(asm)?.method(public_array.token)?.body.is_some());
    let data = Value::Object(vm.new_array(descriptor.clone(), rows.clone())?);
    let _array = vm.root(data.as_object()?)?;
    vm.invoke(
        public_array.clone(),
        &[
            mesh.clone(),
            data.clone(),
            Value::I32(1),
            Value::I32(2),
            Value::I32(0),
        ],
    )?;
    let actual = vm
        .invoke(triangles.clone(), std::slice::from_ref(&mesh))?
        .context("original aggregate triangles")?;
    assert_eq!(super::super::ints(&vm, &actual, 0, 6)?, [4, 7, 1, 2, 4, 1]);
    assert_eq!(
        vm.invoke(original_total.clone(), std::slice::from_ref(&mesh))?
            .unwrap(),
        Value::I32(9)
    );
    let revision = super::super::mesh(&e, id)?.revision;
    // First row is fine; second has an out-of-range index interval.
    let invalid =
        Value::Object(vm.new_array(descriptor.clone(), vec![rows[1].clone(), rows[0].clone()])?);
    assert!(
        vm.invoke(
            public_array.clone(),
            &[
                mesh.clone(),
                invalid,
                Value::I32(0),
                Value::I32(2),
                Value::I32(0)
            ]
        )
        .is_err()
    );
    assert_eq!(super::super::mesh(&e, id)?.revision, revision);
    assert_eq!(super::super::mesh(&e, id)?.submeshes.len(), 2);

    let mut native_array = vm.find_type(imports, "Unity.Collections.NativeArray`1")?;
    native_array.generic_args = vec![descriptor.clone()].into();
    let new = vm.find_method_by_signature(
        &native_array,
        ".ctor",
        &[
            i32t.clone(),
            vm.find_type(imports, "Unity.Collections.Allocator")?,
            vm.find_type(imports, "Unity.Collections.NativeArrayOptions")?,
        ],
    )?;
    let set =
        vm.find_method_by_signature(&native_array, "set_Item", &[i32t, descriptor.clone()])?;
    let dispose = vm.find_method_by_signature(&native_array, "Dispose", &[])?;
    let initial = vm.default_value(&native_array)?;
    let local = vm.new_array(native_array, vec![initial])?;
    let _local = vm.root(local)?;
    let native_ref = ManagedByRef::ArrayElement {
        array: local,
        index: 0,
    };
    let byref = Value::ByRef(native_ref.clone());
    vm.invoke(
        new,
        &[byref.clone(), Value::I32(3), Value::I32(4), Value::I32(1)],
    )?;
    for (i, r) in [0, 2, 1].into_iter().enumerate() {
        vm.invoke(
            set.clone(),
            &[byref.clone(), Value::I32(i as i32), rows[r].clone()],
        )?;
    }
    let public_native = generic(&vm, "SetSubMeshes", descriptor, 4, false)?;
    let raw_data = vm.read_byref(&native_ref)?;
    let pointer = crate::native::bind::extras::get_field(&mut vm, &raw_data, "m_Buffer")?;
    vm.invoke(
        public_native,
        &[
            mesh.clone(),
            raw_data,
            Value::I32(1),
            Value::I32(2),
            Value::I32(0),
        ],
    )?;
    let actual = vm
        .invoke(triangles, std::slice::from_ref(&mesh))?
        .context("original aggregate triangles")?;
    assert_eq!(super::super::ints(&vm, &actual, 0, 6)?, [2, 4, 1, 4, 7, 1]);
    assert_eq!(
        vm.invoke(original_total, std::slice::from_ref(&mesh))?
            .unwrap(),
        Value::I32(9)
    );
    let revision = super::super::mesh(&e, id)?.revision;
    vm.invoke(dispose, &[byref])?;
    let expired = vm.find_method(asm, MESH, TRACKED, 5)?;
    assert!(
        vm.invoke(
            expired,
            &[
                Value::NativeInt(id as isize),
                pointer,
                Value::I32(1),
                Value::I32(2),
                Value::I32(0)
            ]
        )
        .is_err()
    );
    assert_eq!(super::super::mesh(&e, id)?.revision, revision);
    assert_eq!(super::super::mesh(&e, id)?.submeshes.len(), 2);
    println!(
        "{version}: original bulk array and NativeArray descriptor slices publish two actual triangles atomically; total physical indices stay nine"
    );
    Ok(())
}
