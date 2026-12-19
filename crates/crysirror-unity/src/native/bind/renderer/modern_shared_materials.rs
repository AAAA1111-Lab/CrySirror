// SPDX-License-Identifier: MPL-2.0
//! Renderer shared material slots: the same ordered references consumed by
//! the CPU draw pipeline, not a managed-only mirror. The instanced/default
//! material path has separate source ownership and is not bound here.
use super::{CLASS_MATERIAL, Engine, R, Shared, host, modern_mono, props, world};
use crate::native::bind::{mesh::modern_skin_list, props::mono6};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey, value::ObjectData,
};

const OWNER: &str = "UnityEngine.Renderer";
const MATERIAL: &str = "UnityEngine.Material";
const ARRAY: &str = "UnityEngine.Material[]";

#[derive(Clone, Copy)]
enum Operation {
    Get,
    Set,
    GetArray,
    SetArray,
    Count,
    Copy,
}

impl Operation {
    fn native(self) -> &'static str {
        use Operation::*;
        match self {
            Get => "GetSharedMaterial_Injected",
            Set => "SetMaterial_Injected",
            GetArray => "GetSharedMaterialArray_Injected",
            SetArray => "SetMaterialArray_Injected",
            Count => "GetMaterialCount_Injected",
            Copy => "CopySharedMaterialArray_Injected",
        }
    }

    fn args(self, arr: &TypeSig) -> (Vec<TypeSig>, &'static [&'static str]) {
        use Operation::*;
        match self {
            Get | GetArray | Count => (vec![TypeSig::I], &["System.IntPtr"]),
            Set => (
                vec![TypeSig::I, TypeSig::I],
                &["System.IntPtr", "System.IntPtr"],
            ),
            SetArray => (
                vec![TypeSig::I, arr.clone(), TypeSig::I4],
                &["System.IntPtr", ARRAY, "System.Int32"],
            ),
            Copy => (vec![TypeSig::I, arr.clone()], &["System.IntPtr", ARRAY]),
        }
    }

    fn output(self, m: &TypeHandle, arr: &TypeSig, raw_return: bool) -> TypeSig {
        use Operation::*;
        match self {
            Get if raw_return => TypeSig::I,
            Get => TypeSig::Class(m.token),
            GetArray => arr.clone(),
            Count => TypeSig::I4,
            Set | SetArray | Copy => TypeSig::Void,
        }
    }
}

fn live_material(
    e: &Engine,
    vm: &mut Runtime,
    material: &TypeHandle,
    value: &Value,
) -> R<Option<i32>> {
    if value.is_null() {
        return Ok(None);
    }
    let pointer = vm.get_field(value.as_object()?, "m_CachedPtr")?;
    let owned = mono6::asset_receiver(e, vm, material, CLASS_MATERIAL, &pointer)?;
    if owned != *value {
        return Err(world::destroyed());
    }
    Ok(Some(e.world()?.id(&owned)?))
}

fn references(e: &Engine, vm: &mut Runtime, renderer: i32, material: &TypeHandle) -> R<Vec<Value>> {
    let ids = super::shared_materials(e, vm, renderer)?;
    let values: Vec<_> = {
        let world = e.world()?;
        ids.iter().map(|&id| world.wrapper_opt(id)).collect()
    };
    for value in &values {
        live_material(e, vm, material, value)?;
    }
    Ok(values)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && mono6::verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let (Ok(owner), Ok(material)) = (vm.find_type(asm, OWNER), vm.find_type(asm, MATERIAL)) else {
        return;
    };
    let Ok(array) = vm.sz_array_type(&material) else {
        return;
    };
    let arr = TypeSig::SzArray(Box::new(TypeSig::Class(material.token)));
    let raw_return = e.unity_version != "2023.1.22f1";
    if raw_return && !mono6::install_owned_handle_marshaller(vm, e) {
        return;
    }
    modern_skin_list::install(vm, e, &[MATERIAL]);
    for op in [
        Operation::Get,
        Operation::Set,
        Operation::GetArray,
        Operation::SetArray,
        Operation::Count,
        Operation::Copy,
    ] {
        let (params, keys) = op.args(&arr);
        let ret = op.output(&material, &arr, raw_return);
        let name = op.native();
        if !vm
            .find_method(asm, OWNER, name, params.len())
            .and_then(|method| vm.assembly(asm)?.method(method.token))
            .is_ok_and(|def| def.owner == owner.token && mono6::matches_call(def, &params, &ret))
            || vm.has_any_binding(OWNER, name, params.len(), true)
        {
            continue;
        }
        let (engine, owner, material, array) =
            (e.clone(), owner.clone(), material.clone(), array.clone());
        vm.bind(MethodKey::new(OWNER, name, keys, true), move |vm, args| {
            let [receiver, args @ ..] = args else {
                return Err(host("missing original Renderer receiver"));
            };
            let e = &engine;
            let r = modern_mono::receiver(e, vm, &owner, receiver)?;
            if !matches!(
                e.world()?.obj(r)?.class,
                23 | super::CLASS_SKINNED_MESH_RENDERER
            ) {
                return Err(host(
                    "shared materials require a verified MeshRenderer or SkinnedMeshRenderer",
                ));
            }
            match (op, args) {
                (Operation::Get, []) => {
                    let id = super::shared_materials(e, vm, r)?
                        .first()
                        .copied()
                        .flatten();
                    let value = e.world()?.wrapper_opt(id);
                    let id = live_material(e, vm, &material, &value)?;
                    if !raw_return {
                        return Ok(Some(value));
                    }
                    let handle = match id {
                        Some(id) => e.world()?.marshal_handle(vm, id)?,
                        None => 0,
                    };
                    Ok(Some(Value::NativeInt(handle)))
                }
                (Operation::Set, [Value::NativeInt(raw)]) => {
                    let id = if *raw == 0 {
                        None
                    } else {
                        let value =
                            mono6::asset_receiver(e, vm, &material, CLASS_MATERIAL, &args[0])?;
                        Some(e.world()?.id(&value)?)
                    };
                    let mut slots = super::shared_materials(e, vm, r)?;
                    if slots.is_empty() {
                        slots.push(id);
                    } else {
                        slots[0] = id;
                    }
                    super::set_shared(e, r, &slots)?;
                    Ok(None)
                }
                (Operation::GetArray, []) => {
                    let values = references(e, vm, r, &material)?;
                    Ok(Some(Value::Object(vm.new_array(material.clone(), values)?)))
                }
                (Operation::SetArray, [input, Value::I32(count)]) => {
                    if vm.runtime_type(input)? != array {
                        return Err(host("expected exact Material[] input"));
                    }
                    let values = vm.array_values(input)?;
                    let count = usize::try_from(*count)
                        .ok()
                        .filter(|&n| n <= values.len() && n <= crate::MAX_OBJECTS)
                        .ok_or_else(|| host("Renderer material slice exceeds managed array"))?;
                    let slots = values[..count]
                        .iter()
                        .map(|v| live_material(e, vm, &material, v))
                        .collect::<R<Vec<_>>>()?;
                    super::set_shared(e, r, &slots)?;
                    super::modern_property_blocks::truncate_slots(e, r, slots.len())?;
                    Ok(None)
                }
                (Operation::Count, []) => {
                    let len = props::with_fields(e, r, |f, _| {
                        f.array("m_Materials").map_or(0, |m| m.len())
                    })?;
                    let count = i32::try_from(len).map_err(|_| host("Renderer material count"))?;
                    Ok(Some(Value::I32(count)))
                }
                (Operation::Copy, [output]) => {
                    if vm.runtime_type(output)? != array {
                        return Err(host("expected exact Material[] output"));
                    }
                    let values = references(e, vm, r, &material)?;
                    let ObjectData::Array { elements, .. } =
                        vm.heap.get_mut(output.as_object()?)?
                    else {
                        return Err(host("Renderer material output is not an array"));
                    };
                    if values.len() > elements.len() {
                        return Err(host("Renderer material output has insufficient capacity"));
                    }
                    for (i, value) in values.into_iter().enumerate() {
                        elements.set(i, value)?;
                    }
                    Ok(None)
                }
                _ => Err(host("unexpected Renderer shared material ABI")),
            }
        });
    }
}
