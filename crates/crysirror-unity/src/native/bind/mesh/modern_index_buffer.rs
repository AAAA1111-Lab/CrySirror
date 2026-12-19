// SPDX-License-Identifier: MPL-2.0
//! Original Mono low-level index buffers for the exact supported Linux
//! profiles. The staged bytes and published CPU submeshes share one owner.
use super::{CLASS_MESH, buffers, managed_buffer, mesh};
use crate::native::{
    Engine, R, Shared,
    bind::{collections, managed_utf16, props::mono6},
    host, math,
};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey, value::ObjectData,
};

const MESH: &str = "UnityEngine.Mesh";
const FORMAT: &str = "UnityEngine.Rendering.IndexFormat";
const FLAGS: &str = "UnityEngine.Rendering.MeshUpdateFlags";
const DESC: &str = "UnityEngine.Rendering.SubMeshDescriptor";
const CONFIG: &str = "SetIndexBufferParams_Injected";
const MANAGED: &str = "InternalSetIndexBufferDataFromArray_Injected";
const TRACKED: &str = "InternalSetIndexBufferData_Injected";
const SET: &str = "SetSubMesh_Injected";
const GET: &str = "GetSubMesh_Injected";
const INT: &str = "System.Int32";
const PTR: &str = "System.IntPtr";

fn profile(vm: &Runtime, e: &Engine) -> Option<usize> {
    vm.assemblies()
        .find(|(_, a)| {
            a.name == "UnityEngine.CoreModule" && mono6::verified_linux_core(e, a.module_version_id)
        })
        .map(|(asm, _)| asm)
}

fn slot(vm: &Runtime, asm: usize, name: &str, args: &[TypeSig]) -> bool {
    vm.find_method(asm, MESH, name, args.len())
        .and_then(|m| vm.assembly(asm)?.method(m.token))
        .is_ok_and(|def| mono6::matches_call(def, args, &TypeSig::Void))
        && !vm.has_any_binding(MESH, name, args.len(), true)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some(asm) = profile(vm, e) else {
        return;
    };
    if let (Ok(owner), Ok(format)) = (vm.find_type(asm, MESH), vm.find_type(asm, FORMAT)) {
        if slot(
            vm,
            asm,
            CONFIG,
            &[TypeSig::I, TypeSig::I4, TypeSig::ValueType(format.token)],
        ) {
            let engine = e.clone();
            vm.bind(
                MethodKey::new(MESH, CONFIG, &[PTR, INT, FORMAT], true),
                move |vm, a| {
                    let [raw, Value::I32(count), Value::I32(format)] = a else {
                        return Err(host("unexpected Mesh index buffer configuration"));
                    };
                    let count =
                        usize::try_from(*count).map_err(|_| host("negative Mesh index count"))?;
                    let value = mono6::asset_receiver(&engine, vm, &owner, CLASS_MESH, raw)?;
                    let id = engine.world()?.id(&value)?;
                    buffers::allocate_index_buffer(&engine, vm, id, count, *format, true)?;
                    Ok(None)
                },
            );
        }
    }
    install_upload(vm, e, asm, MANAGED);
    install_submesh(vm, e, asm);
}

pub(super) fn install_tracked(vm: &mut Runtime, e: &Shared) {
    if let Some(asm) = profile(vm, e) {
        install_upload(vm, e, asm, TRACKED);
    }
}

enum Source {
    Array,
    Span(TypeHandle),
    Tracked,
}

fn install_upload(vm: &mut Runtime, e: &Shared, asm: usize, name: &'static str) {
    let (Ok(owner), Ok(flags), Ok(handle)) = (
        vm.find_type(asm, MESH),
        vm.find_type(asm, FLAGS),
        vm.find_method(asm, MESH, name, 7),
    ) else {
        return;
    };
    let Ok(def) = vm
        .assembly(asm)
        .and_then(|a| a.method(handle.token))
        .cloned()
    else {
        return;
    };
    let sig = def.signature.params[1].clone();
    let (source, key) = match &sig {
        TypeSig::I if name == TRACKED => (Source::Tracked, PTR),
        TypeSig::Class(_) if name == MANAGED => {
            let Ok(t) = vm.signature_type(asm, &sig, &[], &[]) else {
                return;
            };
            if vm.type_name(&t).ok().as_deref() != Some("System.Array") {
                return;
            }
            (Source::Array, "System.Array")
        }
        TypeSig::ByRef(_) if name == MANAGED => {
            let Some((_, t)) = managed_utf16::parameter(vm, asm, &sig) else {
                return;
            };
            if !managed_buffer::declared_vertex_span_module(vm, e, asm, &t) {
                return;
            }
            (Source::Span(t), "UnityEngine.Bindings.ManagedSpanWrapper&")
        }
        _ => return,
    };
    let params = [
        TypeSig::I,
        sig,
        TypeSig::I4,
        TypeSig::I4,
        TypeSig::I4,
        TypeSig::I4,
        TypeSig::ValueType(flags.token),
    ];
    if !slot(vm, asm, name, &params) {
        return;
    }
    let engine = e.clone();
    vm.bind(
        MethodKey::new(MESH, name, &[PTR, key, INT, INT, INT, INT, FLAGS], true),
        move |vm, a| {
            let [
                raw,
                data,
                Value::I32(start),
                Value::I32(dest),
                Value::I32(count),
                Value::I32(width),
                Value::I32(0),
            ] = a
            else {
                return Err(host("unexpected or unverified Mesh index upload arguments"));
            };
            let object = mono6::asset_receiver(&engine, vm, &owner, CLASS_MESH, raw)?;
            let id = engine.world()?.id(&object)?;
            let to_size =
                |v: i32| usize::try_from(v).map_err(|_| host("negative Mesh index upload range"));
            let (start, dst, count, width) = (
                to_size(*start)?,
                to_size(*dest)?,
                to_size(*count)?,
                to_size(*width)?,
            );
            // Original empty uploads return without touching storage. Typed
            // game wrappers have already checked their source bounds.
            if count == 0 {
                return Ok(None);
            }
            let format_width = match mesh(&engine, id)?.index_format {
                0 => 2,
                1 => 4,
                _ => return Err(host("unverified Mesh index format")),
            };
            // Original byte offsets multiply element size, not format width.
            // Only matching 16-bit/32-bit record formats are validated here.
            if width != format_width
                || dst
                    .checked_add(count)
                    .zip(buffers::explicit_index_capacity(&engine, id)?)
                    .is_none_or(|(end, capacity)| end > capacity)
                || start
                    .checked_add(count)
                    .is_none_or(|end| end > crate::MAX_OBJECTS)
            {
                return Err(host(
                    "invalid index data extent or element/format-width mismatch",
                ));
            }
            let current = mesh(&engine, id)?;
            if current.script_access_disabled {
                return Err(host("inaccessible Mesh index data"));
            }
            let vertices = current.positions.len();
            drop(current);
            let values = if width == 2 {
                read_values::<2>(vm, &engine, data, &source, start, count, |v| {
                    u16::from_le_bytes(v) as u32
                })?
            } else {
                read_values::<4>(vm, &engine, data, &source, start, count, u32::from_le_bytes)?
            };
            if values.iter().any(|&index| index as usize >= vertices) {
                return Err(host("Mesh index exceeds the vertex buffer"));
            }
            buffers::set_index_data(&engine, id, values, *dest)?;
            Ok(None)
        },
    );
}

fn read_values<const WIDTH: usize>(
    vm: &mut Runtime,
    e: &Engine,
    data: &Value,
    source: &Source,
    start: usize,
    count: usize,
    decode: impl Fn([u8; WIDTH]) -> u32,
) -> R<Vec<u32>> {
    let bytes = count
        .checked_mul(WIDTH)
        .ok_or_else(|| host("Mesh index byte length overflow"))?;
    if vm
        .resource_limits()
        .max_native_allocation_bytes
        .is_some_and(|quota| bytes > quota)
    {
        return Err(host("Mesh index upload quota"));
    }
    let first = start
        .checked_mul(WIDTH)
        .ok_or_else(|| host("Mesh index byte offset overflow"))?;
    let end = first
        .checked_add(bytes)
        .ok_or_else(|| host("Mesh index byte extent overflow"))?;
    let unpack = |data: &[u8]| {
        data.chunks_exact(WIDTH)
            .map(|row| decode(row.try_into().expect("validated Mesh index record width")))
            .collect()
    };
    match source {
        Source::Span(ty) => {
            managed_buffer::read(vm, data, ty, None, start, count, |row| Ok(decode(row)))
        }
        Source::Tracked => Ok(unpack(&collections::read_mesh_source(
            e, vm, data, first, bytes,
        )?)),
        Source::Array => {
            let ObjectData::Array {
                elements,
                lengths,
                lower_bounds,
                ..
            } = vm.heap.get(data.as_object()?)?
            else {
                return Err(host("Mesh index upload expects a packed array"));
            };
            let packed = elements
                .packed()
                .filter(|p| {
                    lengths.len() == 1 && lower_bounds.as_slice() == [0] && p.stride() == WIDTH
                })
                .ok_or_else(|| host("invalid packed Mesh index element width"))?;
            let data = packed
                .bytes()
                .get(first..end)
                .ok_or_else(|| host("Mesh byte extent exceeds the index array"))?;
            Ok(unpack(data))
        }
    }
}

fn install_submesh(vm: &mut Runtime, e: &Shared, asm: usize) {
    let (Ok(owner), Ok(desc), Ok(flags)) = (
        vm.find_type(asm, MESH),
        vm.find_type(asm, DESC),
        vm.find_type(asm, FLAGS),
    ) else {
        return;
    };
    let mut args = vec![
        TypeSig::I,
        TypeSig::I4,
        TypeSig::ByRef(Box::new(TypeSig::ValueType(desc.token))),
    ];
    if slot(vm, asm, GET, &args) {
        let (engine, owner, desc) = (e.clone(), owner.clone(), desc.clone());
        vm.bind(
            MethodKey::new(
                MESH,
                GET,
                &[PTR, INT, "UnityEngine.Rendering.SubMeshDescriptor&"],
                true,
            ),
            move |vm, a| {
                let [raw, Value::I32(index), output] = a else {
                    return Err(host("unexpected Mesh descriptor output"));
                };
                managed_utf16::typed_referenced_value(vm, output, &desc)?;
                let object = mono6::asset_receiver(&engine, vm, &owner, CLASS_MESH, raw)?;
                let id = engine.world()?.id(&object)?;
                let result = buffers::read_submesh_descriptor(&engine, vm, id, *index)?;
                math::put(vm, output, result)?;
                Ok(None)
            },
        );
    }
    args.push(TypeSig::ValueType(flags.token));
    if slot(vm, asm, SET, &args) {
        let engine = e.clone();
        vm.bind(
            MethodKey::new(
                MESH,
                SET,
                &[PTR, INT, "UnityEngine.Rendering.SubMeshDescriptor&", FLAGS],
                true,
            ),
            move |vm, a| {
                let [raw, Value::I32(index), value, Value::I32(flags)] = a else {
                    return Err(host("unexpected Mesh descriptor update"));
                };
                managed_utf16::typed_referenced_value(vm, value, &desc)?;
                let object = mono6::asset_receiver(&engine, vm, &owner, CLASS_MESH, raw)?;
                let id = engine.world()?.id(&object)?;
                buffers::set_submesh_from_staged_indices(
                    &engine, vm, id, *index, value, *flags, true,
                )?;
                Ok(None)
            },
        );
    }
}

#[cfg(test)]
#[path = "modern_index_buffer_tests.rs"]
mod tests;
