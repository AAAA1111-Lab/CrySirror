// SPDX-License-Identifier: MPL-2.0
//! Owned managed-array and tracked NativeArray byte-window Mesh upload.
use super::{CLASS_MESH, buffers};
use crate::native::{
    R, Shared,
    bind::{collections, extras::get_field, managed_utf16, props::mono6},
    host,
};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey, value::ObjectData,
};

const MESH: &str = "UnityEngine.Mesh";
const SET: &str = "InternalSetVertexBufferDataFromArray_Injected";
const FLAGS: &str = "UnityEngine.Rendering.MeshUpdateFlags";
const SET_TRACKED: &str = "InternalSetVertexBufferData_Injected";

enum Source {
    Array,
    Span(TypeHandle),
    Tracked,
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    install_slot(vm, e, SET);
}

pub(super) fn install_tracked(vm: &mut Runtime, e: &Shared) {
    install_slot(vm, e, SET_TRACKED);
}

fn install_slot(vm: &mut Runtime, e: &Shared, slot: &'static str) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && mono6::verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let (Ok(owner), Ok(flags), Ok(m)) = (
        vm.find_type(asm, MESH),
        vm.find_type(asm, FLAGS),
        vm.find_method(asm, MESH, slot, 8),
    ) else {
        return;
    };
    let Ok(def) = vm.assembly(asm).and_then(|a| a.method(m.token)).cloned() else {
        return;
    };
    let src = def.signature.params[2].clone();
    let (source, name) = match &src {
        TypeSig::I if slot == SET_TRACKED => (Source::Tracked, "System.IntPtr"),
        TypeSig::Class(_) if slot == SET => {
            let Ok(array) = vm.signature_type(asm, &src, &[], &[]) else {
                return;
            };
            if vm.type_name(&array).ok().as_deref() != Some("System.Array") {
                return;
            }
            (Source::Array, "System.Array")
        }
        TypeSig::ByRef(_) if slot == SET => {
            let Some((_, span)) = managed_utf16::parameter(vm, asm, &src) else {
                return;
            };
            // Exact late profiles relocated the qualified span wrapper to a
            // companion. Do not accept an arbitrary same-name replacement.
            if !super::managed_buffer::declared_vertex_span_module(vm, e, asm, &span) {
                return;
            }
            (
                Source::Span(span),
                "UnityEngine.Bindings.ManagedSpanWrapper&",
            )
        }
        _ => return,
    };
    if !mono6::matches_call(
        &def,
        &[
            TypeSig::I,
            TypeSig::I4,
            src,
            TypeSig::I4,
            TypeSig::I4,
            TypeSig::I4,
            TypeSig::I4,
            TypeSig::ValueType(flags.token),
        ],
        &TypeSig::Void,
    ) {
        return;
    }
    let e = e.clone();
    vm.bind(
        MethodKey::new(
            MESH,
            slot,
            &[
                "System.IntPtr",
                "System.Int32",
                name,
                "System.Int32",
                "System.Int32",
                "System.Int32",
                "System.Int32",
                FLAGS,
            ],
            true,
        ),
        move |vm, args| {
            let [
                receiver,
                Value::I32(stream),
                data,
                Value::I32(start),
                Value::I32(destination),
                Value::I32(count),
                Value::I32(width),
                Value::I32(0),
            ] = args
            else {
                return Err(host("Mesh byte upload only admits exact Default flags"));
            };
            let object = mono6::asset_receiver(&e, vm, &owner, CLASS_MESH, receiver)?;
            let id = e.world()?.id(&object)?;
            let n =
                |value| usize::try_from(value).map_err(|_| host("negative Mesh byte upload range"));
            let (start, destination, count, width) =
                (n(*start)?, n(*destination)?, n(*count)?, n(*width)?);
            if count == 0 {
                return Ok(None); // Original array and Span<T> paths short-circuit.
            }
            if !(1..=4096).contains(&width) || count > crate::MAX_OBJECTS {
                return Err(host("unsupported Mesh byte upload extent"));
            }
            let quota = vm.resource_limits().max_native_allocation_bytes;
            let offset = |i: usize| {
                i.checked_mul(width)
                    .ok_or_else(|| host("Mesh byte upload overflow"))
            };
            let (first, len, dest) = (offset(start)?, offset(count)?, offset(destination)?);
            let end = first
                .checked_add(len)
                .ok_or_else(|| host("Mesh source range overflow"))?;
            if quota.is_some_and(|n| len > n) {
                return Err(host("Mesh byte upload quota"));
            }
            match &source {
                Source::Tracked => {
                    let payload = collections::read_mesh_source(&e, vm, data, first, len)?;
                    buffers::write_configured_vertex_bytes(&e, id, *stream, dest, &payload, quota)?;
                }
                Source::Array => {
                    let ObjectData::Array {
                        elements,
                        lengths,
                        lower_bounds,
                        ..
                    } = vm.heap.get(data.as_object()?)?
                    else {
                        return Err(host("Mesh upload expects a blittable vector array"));
                    };
                    let packed = elements
                        .packed()
                        .filter(|p| {
                            lengths.len() == 1
                                && lower_bounds.as_slice() == [0]
                                && p.stride() == width
                        })
                        .ok_or_else(|| host("invalid Mesh upload element layout"))?;
                    let payload = packed
                        .bytes()
                        .get(first..end)
                        .ok_or_else(|| host("Mesh byte range exceeds the array"))?;
                    buffers::write_configured_vertex_bytes(&e, id, *stream, dest, payload, quota)?;
                }
                Source::Span(span) => {
                    let ty = managed_utf16::typed_referenced_value(vm, data, span)?;
                    let bytes = n(get_field(vm, &ty, "length")?.as_i32()?)?;
                    if bytes % width != 0 || end > bytes {
                        return Err(host("Mesh byte range exceeds the managed span"));
                    }
                    let base = get_field(vm, &ty, "begin")?.as_native_int()? as usize;
                    vm.check_owned_guest_range(base, bytes)?;
                    let at = base
                        .checked_add(first)
                        .ok_or_else(|| host("Mesh guest offset overflow"))?;
                    let payload = vm.read_native(at, len)?;
                    buffers::write_configured_vertex_bytes(&e, id, *stream, dest, &payload, quota)?;
                }
            }
            Ok(None)
        },
    );
}

#[cfg(test)]
#[path = "modern_vertex_upload_tests.rs"]
mod tests;
