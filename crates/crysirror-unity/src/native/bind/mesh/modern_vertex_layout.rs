// SPDX-License-Identifier: MPL-2.0
//! Exact modern Mesh vertex layout metadata. An imported channel's
//! physical format and offset are not the decoded CPU vector's type.
use super::{CLASS_MESH, buffers, managed_buffer, mesh};
use crate::{
    managed::Fields,
    native::{
        Engine, R, Shared,
        bind::{collections, extras::get_field, managed_utf16, props::mono6},
        gfx::{MeshChannelLayout, MeshChannelSite, MeshChannelSource},
        host,
    },
};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};

const OWNER: &str = "UnityEngine.Mesh";
const DESC: &str = "UnityEngine.Rendering.VertexAttributeDescriptor";
const ATTR: &str = "UnityEngine.Rendering.VertexAttribute";
const FORMAT: &str = "UnityEngine.Rendering.VertexAttributeFormat";
const CONFIGURE: &str = "SetVertexBufferParamsFromArray_Injected";
const CONFIGURE_TRACKED: &str = "SetVertexBufferParamsFromPtr_Injected";

pub(super) fn modern_target(e: &Engine) -> bool {
    matches!(e.build_target, None | Some(24))
        && (e.unity_version.starts_with("2023.") || e.unity_version.starts_with("6000."))
}

pub(super) fn serialized_layout(f: &Fields) -> R<MeshChannelLayout> {
    let vd = f
        .fields("m_VertexData")
        .ok_or_else(|| host("missing mesh vertex metadata"))?;
    let fields = vd
        .array("m_Channels")
        .ok_or_else(|| host("missing mesh channel records"))?;
    if fields.len() > 14 {
        return Err(host("unsupported imported vertex channel count"));
    }
    let mut layout = MeshChannelLayout::default();
    for (i, x) in fields.iter().enumerate() {
        let crate::managed::Value::Struct(x) = x else {
            return Err(host("invalid mesh channel record"));
        };
        let integer = |key| -> R<i32> {
            x.int(key)
                .and_then(|n| i32::try_from(n).ok())
                .ok_or_else(|| host(format!("invalid mesh channel {key}")))
        };
        let dimension = integer("dimension")? & 0x0f;
        if dimension == 0 {
            continue;
        }
        let format = integer("format")?;
        let stream = integer("stream")?;
        let offset = integer("offset")?;
        if !(1..=4).contains(&dimension)
            || !(0..=3).contains(&stream)
            || !(0..=255).contains(&offset)
        {
            return Err(host("unsupported original vertex channel range"));
        }
        let end = offset + buffers::format_size(format)? as i32 * dimension;
        if layout.channels.iter().any(|old: &MeshChannelSite| {
            old.stream == stream
                && old.offset < end
                && offset
                    < old.offset
                        + buffers::format_size(old.format).unwrap_or(0) as i32 * old.dimension
        }) {
            return Err(host("overlapping original vertex channel slots"));
        }
        layout.strides[stream as usize] = layout.strides[stream as usize].max(end);
        layout.channels.push(MeshChannelSite {
            attribute: i as i32,
            format,
            dimension,
            stream,
            offset,
        });
    }
    Ok(layout)
}

fn explicit(attrs: &[buffers::Attr]) -> R<MeshChannelLayout> {
    let mut result = MeshChannelLayout::default();
    if attrs.len() > 14 {
        return Err(host("too many Mesh vertex descriptors"));
    }
    for a in attrs {
        if !(0..=13).contains(&a.attr)
            || !(0..=3).contains(&a.stream)
            || !(1..=4).contains(&a.dim)
            || result.channels.iter().any(|x| x.attribute == a.attr)
        {
            return Err(host("invalid or duplicate Mesh vertex attribute"));
        }
        let size = buffers::format_size(a.format)? as i32 * a.dim;
        if size % 4 != 0 {
            return Err(host("mesh channel is not word-aligned"));
        }
        let offset = &mut result.strides[a.stream as usize];
        result.channels.push(MeshChannelSite {
            attribute: a.attr,
            format: a.format,
            dimension: a.dim,
            stream: a.stream,
            offset: *offset,
        });
        *offset += size;
    }
    // The native attribute index counts populated channels in enum order.
    // Offsets still represent the already configured per-stream byte order.
    result.channels.sort_by_key(|a| a.attribute);
    Ok(result)
}

pub(super) fn reported(e: &Engine, id: i32) -> R<MeshChannelLayout> {
    if let Some(attrs) = buffers::explicit_layout(e, id)? {
        return explicit(&attrs);
    }
    let data = mesh(e, id)?;
    match &data.channel_source {
        MeshChannelSource::Serialized(metadata) => Ok(metadata.clone()),
        MeshChannelSource::UnverifiedSerialized => Err(host(
            "original packed vertex record is unavailable after mutation",
        )),
        MeshChannelSource::RuntimeOwned => {
            if !data.colors.is_empty()
                || data.uv.iter().any(|v| !v.is_empty())
                || data.skin.is_some()
            {
                // The legacy high-level CPU representation no longer records
                // the authored color/UV/skin format when no layout was set.
                return Err(host(
                    "vertex metadata needs an explicit layout for packed array writes",
                ));
            }
            explicit(&buffers::layout(e, id)?)
        }
    }
}

fn configure_descriptors(e: &Engine, vm: &Runtime, id: i32, count: usize, payload: &[u8]) -> R<()> {
    if count > crate::MAX_OBJECTS
        || !(16..=14 * 16).contains(&payload.len())
        || payload.len() % 16 != 0
        || mesh(e, id)?.script_access_disabled
    {
        return Err(host(
            "unsupported vertex descriptor payload or inaccessible Mesh",
        ));
    }
    let mut attrs: Vec<_> = payload
        .chunks_exact(16)
        .map(|row| {
            let i =
                |n| i32::from_le_bytes(row[n..n + 4].try_into().expect("descriptor field width"));
            buffers::Attr {
                attr: i(0),
                format: i(4),
                dim: i(8),
                stream: i(12),
            }
        })
        .collect();
    if !attrs.iter().any(|a| a.attr == 0) {
        return Err(host("mesh layout requires a position channel"));
    }
    // Native declared channel order is fixed within a stream.
    attrs.sort_by_key(|v| (v.stream, v.attr));
    let layout = explicit(&attrs)?;
    let bytes = (layout.channels.len() + 1)
        .checked_mul(16)
        .and_then(|x| x.checked_mul(count))
        .ok_or_else(|| host("vertex allocation overflow"))?;
    if vm
        .resource_limits()
        .max_native_allocation_bytes
        .is_some_and(|limit| bytes > limit)
    {
        return Err(host("mesh vertex allocation quota"));
    }
    buffers::set_layout(e, id, count, attrs)?;
    Ok(())
}

// This raw entry is installed only after the original collection allocator
// was independently identified. A NativeArray cannot pass arbitrary memory.
pub(super) fn install_tracked(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && mono6::verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let (Ok(owner), Ok(handle)) = (
        vm.find_type(asm, OWNER),
        vm.find_method(asm, OWNER, CONFIGURE_TRACKED, 4),
    ) else {
        return;
    };
    let Ok(def) = vm.assembly(asm).and_then(|a| a.method(handle.token)) else {
        return;
    };
    let params = [TypeSig::I, TypeSig::I4, TypeSig::I, TypeSig::I4];
    if !mono6::matches_call(def, &params, &TypeSig::Void)
        || vm.has_any_binding(OWNER, CONFIGURE_TRACKED, 4, true)
    {
        return;
    }
    let e = e.clone();
    vm.bind(
        MethodKey::new(
            OWNER,
            CONFIGURE_TRACKED,
            &[
                "System.IntPtr",
                "System.Int32",
                "System.IntPtr",
                "System.Int32",
            ],
            true,
        ),
        move |vm, args| {
            let [
                receiver,
                Value::I32(vertices),
                pointer,
                Value::I32(descriptors),
            ] = args
            else {
                return Err(host("unexpected tracked Mesh descriptor arguments"));
            };
            let count = usize::try_from(*vertices)
                .ok()
                .filter(|n| *n <= crate::MAX_OBJECTS)
                .ok_or_else(|| host("invalid Mesh vertex count"))?;
            let n = usize::try_from(*descriptors)
                .ok()
                .filter(|n| (1..=14).contains(n))
                .ok_or_else(|| host("invalid tracked Mesh descriptor count"))?;
            let owned = mono6::asset_receiver(&e, vm, &owner, CLASS_MESH, receiver)?;
            let id = e.world()?.id(&owned)?;
            let payload = collections::read_mesh_source(&e, vm, pointer, 0, n * 16)?;
            configure_descriptors(&e, vm, id, count, &payload)?;
            Ok(None)
        },
    );
}

#[derive(Clone, Copy)]
enum Query {
    Configure,
    All,
    Count,
    At,
    Has,
    Dimension,
    Format,
    Stream,
    Offset,
    Stride,
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && mono6::verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let (Ok(owner), Ok(desc), Ok(attr), Ok(format)) = (
        vm.find_type(asm, OWNER),
        vm.find_type(asm, DESC),
        vm.find_type(asm, ATTR),
        vm.find_type(asm, FORMAT),
    ) else {
        return;
    };
    // 6000.6/.7 moved this value type to UnityEngine.ScriptingModule.
    // Resolve the exact TypeRef from the setter. Query bindings must not
    // depend on loading the setter's companion module.
    let declared_span = vm.find_method(asm, OWNER, CONFIGURE, 3).ok().and_then(|m| {
        vm.assembly(asm)
            .ok()?
            .method(m.token)
            .ok()?
            .signature
            .params
            .get(2)
            .cloned()
    });
    let span = declared_span
        .as_ref()
        .and_then(|sig| managed_utf16::parameter(vm, asm, sig))
        .filter(|(_, ty)| managed_buffer::declared_vertex_span_module(vm, e, asm, ty));
    let configure = span
        .as_ref()
        .map(|(sig, _)| [TypeSig::I, TypeSig::I4, sig.clone()]);
    for (native, q) in [
        (CONFIGURE, Query::Configure),
        ("GetVertexAttributesAlloc_Injected", Query::All),
        ("GetVertexAttributeCountImpl_Injected", Query::Count),
        ("GetVertexAttribute_Injected", Query::At),
        ("HasVertexAttribute_Injected", Query::Has),
        ("GetVertexAttributeDimension_Injected", Query::Dimension),
        ("GetVertexAttributeFormat_Injected", Query::Format),
        ("GetVertexAttributeStream_Injected", Query::Stream),
        ("GetVertexAttributeOffset_Injected", Query::Offset),
        ("GetVertexBufferStride_Injected", Query::Stride),
    ] {
        let short = [TypeSig::I, TypeSig::I4];
        let attr_params = [TypeSig::I, TypeSig::ValueType(attr.token)];
        let slot = [
            TypeSig::I,
            TypeSig::I4,
            TypeSig::ByRef(Box::new(TypeSig::ValueType(desc.token))),
        ];
        let (p, names, ret): (&[TypeSig], &[&str], TypeSig) = match q {
            Query::All => (&[TypeSig::I], &["System.IntPtr"], TypeSig::Void), // separately resolve System.Array below
            Query::Count => (&[TypeSig::I], &["System.IntPtr"], TypeSig::I4),
            Query::Stride => (&short, &["System.IntPtr", "System.Int32"], TypeSig::I4),
            Query::At => (
                &slot,
                &[
                    "System.IntPtr",
                    "System.Int32",
                    "UnityEngine.Rendering.VertexAttributeDescriptor&",
                ],
                TypeSig::Void,
            ),
            Query::Configure => (
                match configure.as_ref() {
                    Some(args) => args,
                    None => continue,
                },
                &[
                    "System.IntPtr",
                    "System.Int32",
                    "UnityEngine.Bindings.ManagedSpanWrapper&",
                ],
                TypeSig::Void,
            ),
            Query::Has => (&attr_params, &["System.IntPtr", ATTR], TypeSig::Bool),
            Query::Format => (
                &attr_params,
                &["System.IntPtr", ATTR],
                TypeSig::ValueType(format.token),
            ),
            _ => (&attr_params, &["System.IntPtr", ATTR], TypeSig::I4),
        };
        let Ok(h) = vm.find_method(asm, OWNER, native, p.len()) else {
            continue;
        };
        let Ok(def) = vm.assembly(asm).and_then(|a| a.method(h.token)).cloned() else {
            continue;
        };
        let ret = if matches!(q, Query::All) {
            let actual = &def.signature.return_type;
            if !matches!(actual, TypeSig::Class(_)) {
                continue;
            }
            let Ok(ty) = vm.signature_type(asm, actual, &[], &[]) else {
                continue;
            };
            if vm.type_name(&ty).ok().as_deref() != Some("System.Array") {
                continue;
            }
            actual.clone()
        } else {
            ret
        };
        if !mono6::matches_call(&def, p, &ret)
            || vm.has_any_binding(OWNER, native, names.len(), true)
        {
            continue;
        }
        let (e, owner, desc, span) = (
            e.clone(),
            owner.clone(),
            desc.clone(),
            span.as_ref().map(|(_, ty)| ty.clone()),
        );
        vm.bind(
            MethodKey::new(OWNER, native, names, true),
            move |vm, a| -> R<Option<Value>> {
                let (raw, tail) = a
                    .split_first()
                    .ok_or_else(|| host("missing Mesh vertex layout receiver"))?;
                let owned = mono6::asset_receiver(&e, vm, &owner, CLASS_MESH, raw)?;
                let id = e.world()?.id(&owned)?;
                if let (Query::Configure, [Value::I32(count), record]) = (q, tail) {
                    let count =
                        usize::try_from(*count).map_err(|_| host("invalid vertex count"))?;
                    let span = span
                        .as_ref()
                        .ok_or_else(|| host("missing exact Mesh descriptor span module"))?;
                    let parsed = managed_utf16::typed_referenced_value(vm, record, span)?;
                    // The real public binding passes Span<VertexAttributeDescriptor>.Length,
                    // not a Span<byte>.Length as used by the vertex data upload entrypoint.
                    // Only the bounded, VM-owned payload is readable here.
                    let n = usize::try_from(get_field(vm, &parsed, "length")?.as_i32()?)
                        .map_err(|_| host("negative vertex descriptor count"))?;
                    if n > 14
                        || n == 0
                        || count > crate::MAX_OBJECTS
                        || mesh(&e, id)?.script_access_disabled
                    {
                        return Err(host(
                            "unsupported vertex descriptor span or inaccessible Mesh",
                        ));
                    }
                    let begin = get_field(vm, &parsed, "begin")?.as_native_int()? as usize;
                    let bytes = n * 16;
                    vm.check_owned_guest_range(begin, bytes)?;
                    let payload = vm.read_native(begin, bytes)?;
                    configure_descriptors(&e, vm, id, count, &payload)?;
                    return Ok(None);
                }

                let v = reported(&e, id)?;
                let make = |vm: &mut Runtime, x: &MeshChannelSite| {
                    e.layouts.make(
                        vm,
                        DESC,
                        &[
                            x.attribute as f32,
                            x.format as f32,
                            x.dimension as f32,
                            x.stream as f32,
                        ],
                    )
                };
                match (q, tail) {
                    (Query::All, []) => {
                        let all: Vec<_> =
                            v.channels.iter().map(|x| make(vm, x)).collect::<R<_>>()?;
                        Ok(Some(Value::Object(vm.new_array(desc.clone(), all)?)))
                    }
                    (Query::Count, []) => Ok(Some(Value::I32(v.channels.len() as i32))),
                    (Query::Stride, [Value::I32(stream)]) => {
                        let stride = usize::try_from(*stream)
                            .ok()
                            .and_then(|i| v.strides.get(i))
                            .copied()
                            .unwrap_or(0);
                        Ok(Some(Value::I32(stride)))
                    }
                    (Query::At, [Value::I32(i), out]) => {
                        if !mono6::valid_reference(vm, out, Some(&desc))? {
                            return Err(host("mesh needs a typed vertex descriptor output"));
                        }
                        let x = usize::try_from(*i)
                            .ok()
                            .and_then(|i| v.channels.get(i))
                            .ok_or_else(|| host("Mesh vertex descriptor index out of range"))?;
                        let x = make(vm, x)?;
                        crate::native::math::put(vm, out, x)?;
                        Ok(None)
                    }
                    (
                        Query::Has
                        | Query::Dimension
                        | Query::Format
                        | Query::Stream
                        | Query::Offset,
                        [Value::I32(k)],
                    ) => {
                        let channel = v.channels.iter().find(|x| x.attribute == *k);
                        let n = match q {
                            Query::Has => i32::from(channel.is_some()),
                            Query::Dimension => channel.map_or(0, |x| x.dimension),
                            Query::Format => channel.map_or(0, |x| x.format),
                            Query::Stream => channel.map_or(-1, |x| x.stream),
                            Query::Offset => channel.map_or(-1, |x| x.offset),
                            _ => unreachable!(),
                        };
                        Ok(Some(Value::I32(n)))
                    }
                    _ => Err(host("unexpected Mesh vertex layout call shape")),
                }
            },
        );
    }
}

#[cfg(test)]
#[path = "modern_vertex_layout_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "modern_vertex_layout_tracked_tests.rs"]
mod tracked_tests;
