// SPDX-License-Identifier: MPL-2.0
//! Exact Linux Mono caller-owned array and byte-span vertex readback.
use super::{
    CLASS_MESH, get_channel, managed_buffer, mesh, modern_array, modern_skin_readback::Pin,
};
use crate::native::{
    R, Shared,
    bind::{managed_utf16, props::mono6},
    host,
};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey, value::ObjectData,
};

const MESH: &str = "UnityEngine.Mesh";
const GET: &str = "GetArrayFromChannelImpl_Injected";
const ATTR: &str = "UnityEngine.Rendering.VertexAttribute";
const FORMAT: &str = "UnityEngine.Rendering.VertexAttributeFormat";

enum Destination {
    Array,
    Span(TypeHandle),
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && mono6::verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let (Ok(owner), Ok(attr), Ok(format), Ok(m)) = (
        vm.find_type(asm, MESH),
        vm.find_type(asm, ATTR),
        vm.find_type(asm, FORMAT),
        vm.find_method(asm, MESH, GET, 5),
    ) else {
        return;
    };
    let Ok(def) = vm.assembly(asm).and_then(|a| a.method(m.token)).cloned() else {
        return;
    };
    let [_, _, _, _, output] = def.signature.params.as_slice() else {
        return;
    };
    let needs_span = matches!(
        e.unity_version.as_str(),
        "6000.5.11f1" | "6000.6.12f1" | "6000.7.0f1"
    );
    let (dest, key) = match output {
        TypeSig::Class(token) if !needs_span => {
            let Ok(t) = vm.resolve_type(asm, *token, &[], &[]) else {
                return;
            };
            if vm.type_name(&t).ok().as_deref() != Some("System.Array") {
                return;
            }
            (Destination::Array, "System.Array")
        }
        TypeSig::ByRef(_) if needs_span => {
            let Some((_, t)) = managed_utf16::parameter(vm, asm, output) else {
                return;
            };
            if !managed_buffer::declared_vertex_span_module(vm, e, asm, &t) {
                return;
            }
            (
                Destination::Span(t),
                "UnityEngine.Bindings.ManagedSpanWrapper&",
            )
        }
        _ => return,
    };
    if !mono6::matches_call(
        &def,
        &[
            TypeSig::I,
            TypeSig::ValueType(attr.token),
            TypeSig::ValueType(format.token),
            TypeSig::I4,
            output.clone(),
        ],
        &TypeSig::Void,
    ) || vm.has_any_binding(MESH, GET, 5, true)
    {
        return;
    }
    super::modern_skin_list::install(
        vm,
        e,
        &[
            "UnityEngine.Vector2",
            "UnityEngine.Vector3",
            "UnityEngine.Vector4",
            "UnityEngine.Color",
            "UnityEngine.Color32",
        ],
    );
    let e = e.clone();
    vm.bind(
        MethodKey::new(
            MESH,
            GET,
            &["System.IntPtr", ATTR, FORMAT, "System.Int32", key],
            true,
        ),
        move |vm, args| {
            let [raw, Value::I32(ch), Value::I32(fmt), Value::I32(dim), out] = args else {
                return Err(host("invalid Mesh caller-owned channel readback arguments"));
            };
            let name = modern_array::element(*ch, *fmt, *dim)
                .ok_or_else(|| host("unsupported Mesh channel readback layout"))?;
            let ty = vm.find_type(asm, name)?;
            let object = mono6::asset_receiver(&e, vm, &owner, CLASS_MESH, raw)?;
            let id = e.world()?.id(&object)?;
            let data = mesh(&e, id)?;
            if data.script_access_disabled {
                return Err(host("Mesh vertex channel is not CPU-accessible"));
            }
            let count = match *ch {
                0 => data.positions.len(),
                1 => data.normals.len(),
                2 => data.tangents.len(),
                3 => data.colors.len(),
                4..=11 => data.uv[(*ch - 4) as usize].len(),
                _ => unreachable!("Mesh channel verified above"),
            };
            if count > crate::MAX_OBJECTS {
                return Err(host("Mesh vertex output exceeds element budget"));
            }
            drop(data);
            let row_width = (*dim as usize) * if *fmt == 2 { 1 } else { 4 };
            let size = count * row_width;
            if vm
                .resource_limits()
                .max_native_allocation_bytes
                .is_some_and(|n| size > n)
            {
                return Err(host("Mesh vertex output exceeds quota"));
            }
            let (declared, rows) = get_channel(&e, vm, id, *ch, *dim as usize, *fmt == 2)?;
            if declared != name || rows.len() != count {
                return Err(host("inconsistent Mesh vertex output channel"));
            }
            match &dest {
                Destination::Array => {
                    let reference = out.as_object()?;
                    let ObjectData::Array {
                        element_type,
                        lengths,
                        lower_bounds,
                        elements,
                        ..
                    } = vm.heap.get(reference)?
                    else {
                        return Err(host("Mesh vertex output is not an array"));
                    };
                    if *element_type != ty
                        || lengths.len() != 1
                        || lower_bounds.as_slice() != [0]
                        || elements.len() < rows.len()
                        || elements.len() > crate::MAX_OBJECTS
                    {
                        return Err(host("invalid typed Mesh vertex output array"));
                    }
                    let values = rows
                        .iter()
                        .map(|r| e.layouts.make(vm, name, r))
                        .collect::<R<Vec<_>>>()?;
                    let ObjectData::Array { elements, .. } = vm.heap.get_mut(reference)? else {
                        unreachable!()
                    };
                    elements.write_range(0, &values)?;
                }
                Destination::Span(span) => {
                    let (at, bytes) = Pin::Span.read(vm, out, span)?;
                    if bytes < size
                        || bytes % row_width != 0
                        || bytes / row_width > crate::MAX_OBJECTS
                    {
                        return Err(host("invalid Mesh channel byte span extent"));
                    }
                    if size != 0 {
                        vm.check_owned_guest_range(at, bytes)?;
                        let mut output = Vec::with_capacity(size);
                        for r in rows {
                            let value = e.layouts.make(vm, name, &r)?;
                            let raw = vm.native_value_image(&ty, &value)?;
                            if raw.len() != row_width {
                                return Err(host("Mesh channel row layout changed"));
                            }
                            output.extend_from_slice(&raw);
                        }
                        vm.write_native(at, &output)?;
                    }
                }
            }
            Ok(None)
        },
    );
}

#[cfg(test)]
#[path = "modern_channel_readback_tests.rs"]
mod tests;
