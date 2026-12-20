// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use crysirror_dotnet::clr::value::ManagedByRef;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact original standalone Unity Mono managed assemblies"]
fn original_native_array_descriptors_configure_live_mesh_layout() -> anyhow::Result<()> {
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
            let asm = vm.load_assembly(&fs::read(dir.join(name))?)?;
            if name == "UnityEngine.ManagedKernelModule.dll" {
                kernel = Some(asm);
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
    assert!(!vm.has_any_binding(OWNER, CONFIGURE_TRACKED, 4, true));

    let e = session::empty_engine_for_target(&version, [640, 480], Some(24));
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(OWNER, CONFIGURE_TRACKED, 4, true));
    let owner = vm.find_type(asm, OWNER)?;
    let mesh_value = Value::Object(vm.new_object(&owner)?);
    let _mesh_root = vm.root(mesh_value.as_object()?)?;
    let ctor = vm.find_method(asm, OWNER, ".ctor", 0)?;
    vm.invoke(ctor, std::slice::from_ref(&mesh_value))?;
    let id = e.world()?.id(&mesh_value)?;

    let desc = vm.find_type(asm, DESC)?;
    let mut array = vm.find_type(imports, "Unity.Collections.NativeArray`1")?;
    array.generic_args = vec![desc.clone()].into();
    let allocator = vm.find_type(imports, "Unity.Collections.Allocator")?;
    let options = vm.find_type(imports, "Unity.Collections.NativeArrayOptions")?;
    let i32t = vm.builtin("System.Int32");
    let new = vm.find_method_by_signature(&array, ".ctor", &[i32t.clone(), allocator, options])?;
    let set = vm.find_method_by_signature(&array, "set_Item", &[i32t.clone(), desc])?;
    let dispose = vm.find_method_by_signature(&array, "Dispose", &[])?;
    let configure =
        vm.find_method_by_signature(&owner, "SetVertexBufferParams", &[i32t, array.clone()])?;
    assert!(vm.assembly(asm)?.method(configure.token)?.body.is_some());
    let initial = vm.default_value(&array)?;
    let carrier = vm.new_array(array, vec![initial])?;
    let _carrier = vm.root(carrier)?;
    let by_ref = ManagedByRef::ArrayElement {
        array: carrier,
        index: 0,
    };
    let a = Value::ByRef(by_ref.clone());
    vm.invoke(
        new,
        &[a.clone(), Value::I32(2), Value::I32(4), Value::I32(1)],
    )?;
    // Out-of-order UV0 and Position, same stream. The original ABI's length
    // is descriptors, not byte length or element size.
    let uv = e.layouts.make(&mut vm, DESC, &[4., 0., 2., 0.])?;
    let xyz = e.layouts.make(&mut vm, DESC, &[0., 0., 3., 0.])?;
    vm.invoke(set.clone(), &[a.clone(), Value::I32(0), uv])?;
    vm.invoke(set, &[a.clone(), Value::I32(1), xyz])?;
    let value = vm.read_byref(&by_ref)?;
    let raw = get_field(&mut vm, &value, "m_Buffer")?;
    vm.invoke(configure, &[mesh_value, Value::I32(5), value])
        .context("original public Mesh.SetVertexBufferParams(NativeArray<descriptor>)")?;
    let state = mesh(&e, id)?;
    let revision = state.revision;
    assert_eq!(state.positions.len(), 5);
    assert_eq!(state.uv[0].len(), 5);
    drop(state);
    let layout = reported(&e, id)?;
    assert_eq!(layout.strides, [20, 0, 0, 0]);
    assert_eq!(
        layout
            .channels
            .iter()
            .map(|c| (c.attribute, c.offset, c.dimension))
            .collect::<Vec<_>>(),
        vec![(0, 0, 3), (4, 12, 2)],
    );

    let native = vm.find_method(asm, OWNER, CONFIGURE_TRACKED, 4)?;
    let detached = vm.allocate_domain_storage(32, 16)?;
    for (pointer, n) in [
        (raw.clone(), 3),
        (Value::NativeInt(detached as isize), 2),
        (raw.clone(), -1),
    ] {
        assert!(
            vm.invoke(
                native.clone(),
                &[
                    Value::NativeInt(id as isize),
                    Value::I32(6),
                    pointer,
                    Value::I32(n)
                ],
            )
            .is_err()
        );
        assert_eq!(mesh(&e, id)?.revision, revision);
    }
    vm.release_domain_storage(detached)?;
    vm.invoke(dispose, &[a])?;
    assert!(
        vm.invoke(
            native,
            &[
                Value::NativeInt(id as isize),
                Value::I32(6),
                raw,
                Value::I32(2)
            ],
        )
        .is_err()
    );
    assert_eq!(mesh(&e, id)?.revision, revision);
    println!(
        "{version}: original NativeArray vertex descriptors configured five positions and UV0, preserving the Mesh on rejected ranges and retirement"
    );
    Ok(())
}
