// SPDX-License-Identifier: MPL-2.0
//! Bounded historical script field reads from Dot's original format-8
//! implementation. The admitted players walk parent fields before this
//! class's metadata fields. The 3.0.0f5 and 3.1.0f4 readers are at
//! 0x58b4e0 and 0x58b6c0. The 3.5.7f6 Win64 reader at 0x1402061c0
//! and 4.7.2f1 Win64 command queue at 0x14026a950 have the same field order.
//! Each admitted I4/R4 selector advances by a word. Bool (Mono 0x02) is
//! one byte then stream alignment. String (0x0e) is a UTF-8 byte count
//! and bytes, then original stream alignment before any next field.

use super::{Engine, R, Runtime, TypeHandle, Value, anyhow_err, host};
use crate::player::legacy3::original_main_data_engine;
use crysirror_dotnet::clr::{metadata::TypeSig, value::FieldHandle};

const MAX_SCALARS: usize = 64;
const MAX_STRING_BYTES: usize = 16 << 10;

pub(super) enum Scalar {
    Fixed(Value),
    Text(String),
}

pub(super) type RestoreFields = Vec<(FieldHandle, Scalar)>;

impl Scalar {
    pub(super) fn materialize(self, vm: &mut Runtime) -> R<Value> {
        match self {
            Self::Fixed(value) => Ok(value),
            Self::Text(text) => Ok(Value::Object(vm.string(&text)?)),
        }
    }
}

pub(super) fn read(e: &Engine, vm: &mut Runtime, ty: &TypeHandle, data: &[u8]) -> R<RestoreFields> {
    let module = original_main_data_engine(vm, &e.unity_version)
        .ok_or_else(|| host("Unity legacy scalar script needs the original UnityEngine module"))?;
    let root = vm.find_type(module, "UnityEngine.MonoBehaviour")?;
    let mut chain = Vec::new();
    let mut owner = ty.clone();
    while owner != root {
        if owner.is_builtin()
            || owner.assembly == module
            || !owner.generic_args.is_empty()
            || chain.len() >= 64
            || chain.contains(&owner)
        {
            return Err(host(
                "non-ordinary Unity legacy scalar MonoBehaviour ancestry",
            ));
        }
        let a = vm.assembly(owner.assembly)?;
        if a.has_custom_attribute(owner.token, "UnityEngine.SerializePrivateVariables")? {
            return Err(host(
                "Unity legacy class-wide private serialization is outside the scalar lane",
            ));
        }
        let parent = a
            .type_def(owner.token)?
            .extends
            .ok_or_else(|| host("Unity legacy scalar script does not derive from MonoBehaviour"))?;
        let next = vm.resolve_type(owner.assembly, parent, &[], &[])?;
        chain.push(owner);
        owner = next;
    }
    let mut expected = Vec::new();
    for owner in chain.into_iter().rev() {
        let a = vm.assembly(owner.assembly)?;
        for &token in &a.type_def(owner.token)?.fields {
            let field = a.field(token)?;
            // Original reader: reject Static | InitOnly | NotSerialized
            // before looking at attributes or selecting a type.
            if field.flags & 0xb0 != 0 {
                continue;
            }
            if a.has_custom_attribute(token, "UnityEngine.SerializeField")? {
                return Err(host(format!(
                    "Unity legacy attributed scalar {} is not admitted",
                    field.name
                )));
            }
            match field.flags & 0xf {
                1 | 3 | 4 | 5 => continue, // not serialized without an attribute
                6 => {}
                _ => return Err(host("unsupported Unity legacy scalar field visibility")),
            }
            if !matches!(
                field.ty,
                TypeSig::I4 | TypeSig::R4 | TypeSig::Bool | TypeSig::String
            ) || expected.len() >= MAX_SCALARS
            {
                return Err(host(format!(
                    "unsupported Unity legacy scalar field {} ({:?})",
                    field.name, field.ty,
                )));
            }
            expected.push((
                FieldHandle::new(owner.assembly, token, owner.clone()),
                field.ty.clone(),
            ));
        }
    }
    // All slots consume at least a word; strings start with their byte
    // count. Keep the fixed-only check exact and validate variable tails below.
    let min_len = 4 * expected.len();
    let has_text = expected.iter().any(|(_, ty)| matches!(ty, TypeSig::String));
    if !has_text && data.len() != min_len {
        return Err(host(format!(
            "Unity legacy scalar field payload length: expected {} B, got {} B",
            min_len,
            data.len(),
        )));
    }
    if data.len() < min_len {
        return Err(host(format!(
            "Unity legacy scalar field payload length: expected at least {min_len} B, got {} B",
            data.len(),
        )));
    }
    let mut r = crate::Reader::new(data);
    let mut values = Vec::with_capacity(expected.len());
    for (field, primitive) in expected {
        let value = match primitive {
            TypeSig::I4 => Scalar::Fixed(Value::I32(r.i32().map_err(anyhow_err)?)),
            TypeSig::R4 => Scalar::Fixed(Value::F32(r.f32().map_err(anyhow_err)?)),
            TypeSig::Bool => {
                let value = r.u8().map_err(anyhow_err)?;
                if value > 1 {
                    return Err(host("invalid Unity legacy serialized boolean"));
                }
                // Original writer pads with zero. Its reader only advances
                // the stream cursor; padding is never interpreted as the value.
                r.take(3).map_err(anyhow_err)?;
                Scalar::Fixed(Value::I32(i32::from(value)))
            }
            TypeSig::String => {
                let size = r.u32().map_err(anyhow_err)? as usize;
                if size > MAX_STRING_BYTES {
                    return Err(host("Unity legacy string byte count exceeds bound"));
                }
                let raw = r
                    .take(size)
                    .map_err(|_| host("truncated Unity legacy string body"))?;
                let pad = (4 - r.position() % 4) % 4;
                r.take(pad)
                    .map_err(|_| host("truncated Unity legacy string padding"))?;
                // Original writer's length excludes the C terminator. Only
                // the canonical valid UTF-8 written by that route is admitted.
                if raw.contains(&0) {
                    return Err(host("embedded NUL in Unity legacy string"));
                }
                let text = std::str::from_utf8(raw)
                    .map_err(|_| host("invalid UTF-8 in Unity legacy string"))?;
                // Keep validated text outside the CLR heap while queued;
                // construct the managed string only as its field is installed.
                Scalar::Text(text.to_owned())
            }
            _ => unreachable!(),
        };
        values.push((field, value));
    }
    if r.remaining() != 0 {
        return Err(host(format!(
            "unexpected Unity legacy scalar payload tail: {} B",
            r.remaining()
        )));
    }
    Ok(values)
}
