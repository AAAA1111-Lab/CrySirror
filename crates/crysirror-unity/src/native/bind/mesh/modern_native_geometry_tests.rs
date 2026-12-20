// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use crysirror_dotnet::clr::{
    MethodHandle,
    value::{ManagedByRef, ObjectRef},
};
use glam::Vec3;
use std::{env, fs, path::PathBuf};

fn original_generic(
    vm: &Runtime,
    asm: usize,
    owner: &TypeHandle,
    name: &str,
    arity: usize,
    element: TypeHandle,
) -> anyhow::Result<MethodHandle> {
    let module = vm.assembly(asm)?;
    let hits =
        module
            .type_def(owner.token)?
            .methods
            .iter()
            .copied()
            .filter(|t| {
                module.method(*t).is_ok_and(|m| {
            m.name == name && m.body.is_some() && m.signature.generic_arity == 1
                && m.signature.params.len() == arity
                && matches!(m.signature.params.first(), Some(TypeSig::GenericInst { args, .. })
                    if args.as_slice() == [TypeSig::MVar(0)])
        })
            })
            .collect::<Vec<_>>();
    let [token] = hits.as_slice() else {
        anyhow::bail!("missing exact CIL Mesh::{name}/{arity}, candidates={hits:?}");
    };
    let mut h = MethodHandle::new(asm, *token);
    h.method_args = vec![element].into();
    Ok(h)
}

fn tracked(
    vm: &mut Runtime,
    imports: usize,
    ty: TypeHandle,
    values: Vec<Value>,
) -> anyhow::Result<(ObjectRef, ManagedByRef, MethodHandle)> {
    let mut array = vm.find_type(imports, "Unity.Collections.NativeArray`1")?;
    array.generic_args = vec![ty.clone()].into();
    let allocator = vm.find_type(imports, "Unity.Collections.Allocator")?;
    let options = vm.find_type(imports, "Unity.Collections.NativeArrayOptions")?;
    let int = vm.builtin(INT);
    let ctor = vm.find_method_by_signature(&array, ".ctor", &[int.clone(), allocator, options])?;
    let setter = vm.find_method_by_signature(&array, "set_Item", &[int, ty])?;
    let dispose = vm.find_method_by_signature(&array, "Dispose", &[])?;
    let init = vm.default_value(&array)?;
    let cell = vm.new_array(array, vec![init])?;
    let _cell = vm.root(cell)?;
    let r = ManagedByRef::ArrayElement {
        array: cell,
        index: 0,
    };
    let ar = Value::ByRef(r.clone());
    vm.invoke(
        ctor,
        &[
            ar.clone(),
            Value::I32(values.len() as i32),
            Value::I32(4),
            Value::I32(1),
        ],
    )?;
    for (i, v) in values.into_iter().enumerate() {
        vm.invoke(setter.clone(), &[ar.clone(), Value::I32(i as i32), v])?;
    }
    Ok((cell, r, dispose))
}

#[test]
#[ignore = "requires exact recent original Unity Linux Mono assemblies"]
fn original_native_array_geometry_upload_preserves_submeshes_and_owned_bytes() -> anyhow::Result<()>
{
    let v = env::var("UNITY_FRAMEWORK_VERSION")?;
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
            let index = vm.load_assembly(&fs::read(dir.join(name))?)?;
            if name == "UnityEngine.ManagedKernelModule.dll" {
                kernel = Some(index);
            }
        }
    }
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let imports = if v == "6000.7.0f1" {
        kernel.context("official ManagedKernelModule")?
    } else {
        asm
    };
    let late = !matches!(
        v.as_str(),
        "2023.1.22f1" | "2023.2.22f1" | "6000.0.85f2" | "6000.1.17f1"
    );
    let index_arity = if late { 10 } else { 9 };
    let foreign_target = session::empty_engine_for_target(&v, [640, 480], Some(19));
    bind::install(&mut vm, &foreign_target);
    assert!(!vm.has_any_binding(MESH, SET_VERTEX, 9, true));
    assert!(!vm.has_any_binding(MESH, SET_INDICES, index_arity, true));
    let e = session::empty_engine_for_target(&v, [640, 480], Some(24));
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(MESH, SET_VERTEX, 9, true));
    assert!(vm.has_any_binding(MESH, SET_INDICES, index_arity, true));
    let ty = vm.find_type(asm, MESH)?;
    let obj = Value::Object(vm.new_object(&ty)?);
    let _obj = vm.root(obj.as_object()?)?;
    let ctor = vm.find_method(asm, MESH, ".ctor", 0)?;
    vm.invoke(ctor, std::slice::from_ref(&obj))?;
    let id = e.world()?.id(&obj)?;
    let raw = vm.get_field(obj.as_object()?, "m_CachedPtr")?;
    if late {
        let get_lod = vm.find_method(asm, MESH, "get_lodCount", 0)?;
        assert_eq!(
            vm.invoke(get_lod.clone(), &[obj.clone()])?,
            Some(Value::I32(1))
        );
        // A wrapper over data without constructor/staging provenance must
        // still reject instead of treating an unknown asset as one LOD.
        let fresh = mesh(&e, id)?.as_ref().clone();
        let mut unverified = fresh.clone();
        unverified.verified_procedural_lod = false;
        e.gfx()?.store_mesh(id, unverified);
        assert!(vm.invoke(get_lod, &[obj.clone()]).is_err());
        e.gfx()?.store_mesh(id, fresh);
    }
    let vec = vm.find_type(asm, "UnityEngine.Vector3")?;
    let expected = [
        Vec3::ZERO,
        Vec3::X,
        Vec3::Y,
        Vec3::Z,
        Vec3::X + Vec3::Z,
        Vec3::Y + Vec3::Z,
    ];
    let pts = std::iter::once(Vec3::splat(99.))
        .chain(expected)
        .chain(std::iter::once(Vec3::splat(-42.)))
        .map(|p| e.layouts.new_vec3(&mut vm, p))
        .collect::<R<Vec<_>>>()?;
    let (p, r, finish) = tracked(&mut vm, imports, vec.clone(), pts)?;
    let _p = vm.root(p)?;
    let vis = vm.read_byref(&r)?;
    let ptr = bind::extras::get_field(&mut vm, &vis, "m_Buffer")?;
    let upload = original_generic(&vm, asm, &ty, "SetVertices", 4, vec)?;
    vm.invoke(
        upload,
        &[
            obj.clone(),
            vis,
            Value::I32(1),
            Value::I32(6),
            Value::I32(0),
        ],
    )
    .context("original NativeArray vertex slice")?;
    assert_eq!(mesh(&e, id)?.positions.as_slice(), expected);
    let leaf = vm.find_method(asm, MESH, SET_VERTEX, 9)?;
    let rev = mesh(&e, id)?.revision;
    // The requested six vertices would fit, but the declared nine do not.
    let vertex = |p: Value, declared| {
        vec![
            raw.clone(),
            Value::I32(0),
            Value::I32(0),
            Value::I32(3),
            p,
            Value::I32(declared),
            Value::I32(1),
            Value::I32(6),
            Value::I32(0),
        ]
    };
    assert!(vm.invoke(leaf.clone(), &vertex(ptr.clone(), 9)).is_err());
    let foreign = vm.allocate_domain_storage(8 * 12, 16)?;
    assert!(
        vm.invoke(leaf.clone(), &vertex(Value::NativeInt(foreign as isize), 8))
            .is_err()
    );
    vm.release_domain_storage(foreign)?;
    vm.invoke(finish, &[Value::ByRef(r)])?;
    assert!(vm.invoke(leaf, &vertex(ptr, 8)).is_err());
    assert_eq!(mesh(&e, id)?.revision, rev);

    let count = vm.find_method(asm, MESH, "set_subMeshCount", 1)?;
    vm.invoke(count, &[obj.clone(), Value::I32(2)])?;
    for (sub, name, bias, rows) in [
        (0, "System.UInt16", 0, [98, 0, 1, 2, 77]),
        (1, "System.Int32", 3, [97, 2, 1, 0, 70]),
    ] {
        let elem = vm.builtin(name);
        let (arr, r, dispose) = tracked(
            &mut vm,
            imports,
            elem.clone(),
            rows.into_iter().map(Value::I32).collect(),
        )?;
        let _arr = vm.root(arr)?;
        let value = vm.read_byref(&r)?;
        let ptr = bind::extras::get_field(&mut vm, &value, "m_Buffer")?;
        let format = i32::from(name == "System.Int32");
        let original = original_generic(&vm, asm, &ty, "SetIndices", 7, elem)?;
        vm.invoke(
            original,
            &[
                obj.clone(),
                value,
                Value::I32(1),
                Value::I32(3),
                Value::I32(0),
                Value::I32(sub),
                Value::I32(1),
                Value::I32(bias),
            ],
        )
        .with_context(|| format!("original NativeArray index slice: {name}"))?;
        let leaf = vm.find_method(asm, MESH, SET_INDICES, index_arity)?;
        let args = |pointer: Value, start: i32, base: i32, lod: i32| {
            let mut a = vec![
                raw.clone(),
                Value::I32(sub),
                Value::I32(0),
                Value::I32(format),
                pointer,
                Value::I32(start),
                Value::I32(3),
                Value::I32(1),
                Value::I32(base),
            ];
            if late {
                a.push(Value::I32(lod));
            }
            a
        };
        let prior = mesh(&e, id)?.revision;
        assert!(
            vm.invoke(leaf.clone(), &args(ptr.clone(), 99, bias, 0))
                .is_err()
        );
        assert!(
            vm.invoke(leaf.clone(), &args(ptr.clone(), 1, 99, 0))
                .is_err()
        );
        if late {
            assert!(
                vm.invoke(leaf.clone(), &args(ptr.clone(), 1, bias, 1))
                    .is_err()
            );
        }
        vm.invoke(dispose, &[Value::ByRef(r)])?;
        assert!(vm.invoke(leaf, &args(ptr, 1, bias, 0)).is_err());
        assert_eq!(mesh(&e, id)?.revision, prior);
    }

    let int = vm.builtin(INT);
    let boolean = vm.builtin("System.Boolean");
    let get = vm.find_method_by_signature(&ty, "GetIndices", &[int, boolean])?;
    for (sub, expected) in [(0, [0, 1, 2]), (1, [5, 4, 3])] {
        let out = vm
            .invoke(get.clone(), &[obj.clone(), Value::I32(sub), Value::I32(1)])?
            .context("original Mesh index readback after NativeArray.Dispose")?;
        assert_eq!(vm.array_values(&out)?, expected.map(Value::I32));
    }
    let actual = mesh(&e, id)?;
    assert_eq!(actual.positions.as_slice(), expected);
    assert_eq!(actual.bounds, (Vec3::splat(0.5), Vec3::splat(0.5)));
    let get_positions = vm.find_method(asm, MESH, "get_vertices", 0)?;
    let positions = vm
        .invoke(get_positions, &[obj])?
        .context("owned positions after NativeArray.Dispose")?;
    let values = vm.array_values(&positions)?;
    assert_eq!(values.len(), expected.len());
    for (found, point) in values.iter().zip(expected) {
        assert_eq!(
            e.layouts.read(&mut vm, "UnityEngine.Vector3", found)?,
            point.to_array()
        );
    }
    println!(
        "{v}: original tracked vertex and UInt16/Int32 index slice uploads own their bytes across Dispose; both CPU submeshes persist and invalid inputs do not publish"
    );
    Ok(())
}
