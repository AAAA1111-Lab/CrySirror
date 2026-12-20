// SPDX-License-Identifier: MPL-2.0
//! Fresh bind-pose and four-influence BoneWeight arrays. The original
//! managed wrapper owns publication and retires the temporary native copy.
use super::{CLASS_MESH, mesh, modern_triangle_readback::ArrayCapsule};
use crate::native::{
    R, Shared,
    bind::{extras::get_field, managed_utf16::typed_referenced_value, props::mono6},
    host,
};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};

const MESH: &str = "UnityEngine.Mesh";
const CORE: &str = "UnityEngine.CoreModule";
const MATRIX: &str = "UnityEngine.Matrix4x4";
const WEIGHT: &str = "UnityEngine.BoneWeight";
const GET_POSES: &str = "get_bindposes_Injected";
const GET_WEIGHTS: &str = "GetBoneWeightsImpl_Injected";
const COPY_POSES: &str = "GetBindposesNonAllocImpl_Injected";
const COPY_WEIGHTS: &str = "GetBoneWeightsNonAllocImpl_Injected";
const SPAN: &str = "UnityEngine.Bindings.ManagedSpanWrapper";
const WRAPPER: &str = "UnityEngine.Bindings.BlittableArrayWrapper";

#[derive(Clone)]
enum Return {
    Direct,
    Capsule(ArrayCapsule),
    Pinned(TypeHandle, Pin),
}

#[derive(Clone, Copy)]
pub(super) enum Pin {
    Span,
    Array,
    NestedArray,
}

impl Pin {
    pub(super) fn for_version(version: &str) -> Self {
        match version {
            "2023.1.22f1" => Self::Span,
            "6000.5.11f1" | "6000.6.12f1" | "6000.7.0f1" => Self::NestedArray,
            _ => Self::Array,
        }
    }

    pub(super) fn type_name(self) -> &'static str {
        match self {
            Self::Span => SPAN,
            _ => WRAPPER,
        }
    }

    pub(super) fn read(self, vm: &Runtime, out: &Value, ty: &TypeHandle) -> R<(usize, usize)> {
        let out = typed_referenced_value(vm, out, ty)?;
        let (slot, data, size) = match self {
            Self::Span => (out, "begin", "length"),
            Self::Array => {
                if get_field(vm, &out, "updateFlags")?.as_i32()? != 0 {
                    return Err(host("Mesh output is not a caller-owned array"));
                }
                (out, "data", "size")
            }
            Self::NestedArray => {
                let out = get_field(vm, &out, "arrayWrapper")?;
                if get_field(vm, &out, "dataOwner")?.as_i32()? != 0
                    || get_field(vm, &out, "capacity")? != get_field(vm, &out, "size")?
                {
                    return Err(host("Mesh output is not a caller-owned array capsule"));
                }
                (out, "data", "size")
            }
        };
        let address = usize::try_from(get_field(vm, &slot, data)?.as_native_int()?)
            .map_err(|_| host("negative Mesh output address"))?;
        let units = usize::try_from(get_field(vm, &slot, size)?.as_i32()?)
            .map_err(|_| host("negative Mesh output element count"))?;
        Ok((address, units))
    }
}

fn words(vm: &mut Runtime, ty: &TypeHandle, values: &[Value], stride: usize) -> R<Vec<i32>> {
    let mut data = Vec::with_capacity(values.len() * stride);
    for value in values {
        let encoded = vm.native_value_image(ty, value)?;
        if encoded.len() != 4 * stride {
            return Err(host("Mesh skin readback element width changed"));
        }
        data.extend(
            encoded
                .chunks_exact(4)
                .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        );
    }
    Ok(data)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared, capsule: Option<&ArrayCapsule>) {
    let Some((asm, _)) = vm
        .assemblies()
        .find(|(_, a)| a.name == CORE && mono6::verified_linux_core(e, a.module_version_id))
    else {
        return;
    };
    super::modern_skin_list::install(vm, e, &[MATRIX, WEIGHT]);
    let Ok(owner) = vm.find_type(asm, MESH) else {
        return;
    };
    for (name, key_type, pose, stride, pinned) in [
        (GET_POSES, MATRIX, true, 16, false),
        (GET_WEIGHTS, WEIGHT, false, 8, false),
        (COPY_POSES, MATRIX, true, 16, true),
        (COPY_WEIGHTS, WEIGHT, false, 8, true),
    ] {
        let Ok(element) = vm.find_type(asm, key_type) else {
            continue;
        };
        let direct = !pinned && e.unity_version == "2023.1.22f1";
        let arity = if direct { 1 } else { 2 };
        let Ok(def) = vm
            .find_method(asm, MESH, name, arity)
            .and_then(|h| vm.assembly(asm)?.method(h.token))
            .cloned()
        else {
            continue;
        };
        let mut ps = vec![TypeSig::I];
        let mut keys = vec!["System.IntPtr"];
        let (mode, ret) = if direct {
            (
                Return::Direct,
                TypeSig::SzArray(Box::new(TypeSig::ValueType(element.token))),
            )
        } else {
            let [_, capsule_ref @ TypeSig::ByRef(inner)] = def.signature.params.as_slice() else {
                continue;
            };
            let Ok(ty) = vm.signature_type(asm, inner, &[], &[]) else {
                continue;
            };
            let mode = if pinned {
                let carrier = Pin::for_version(&e.unity_version);
                if vm.type_name(&ty).ok().as_deref() != Some(carrier.type_name()) {
                    continue;
                }
                keys.push(match carrier {
                    Pin::Span => "UnityEngine.Bindings.ManagedSpanWrapper&",
                    _ => "UnityEngine.Bindings.BlittableArrayWrapper&",
                });
                Return::Pinned(ty, carrier)
            } else if let Some(c) = capsule.filter(|c| c.ty == ty) {
                keys.push("UnityEngine.Bindings.BlittableArrayWrapper&");
                Return::Capsule(c.clone())
            } else {
                continue;
            };
            ps.push(capsule_ref.clone());
            (mode, TypeSig::Void)
        };
        if !mono6::matches_call(&def, &ps, &ret) || vm.has_any_binding(MESH, name, arity, true) {
            continue;
        }
        let (e, owner) = (e.clone(), owner.clone());
        vm.bind(MethodKey::new(MESH, name, &keys, true), move |vm, args| {
            let [receiver, tail @ ..] = args else {
                return Err(host("missing Mesh readback receiver"));
            };
            let object = mono6::asset_receiver(&e, vm, &owner, CLASS_MESH, receiver)?;
            let id = e.world()?.id(&object)?;
            let data = mesh(&e, id)?;
            if data.script_access_disabled {
                return Err(host("Mesh skin readback is not CPU-accessible"));
            }
            let mut values = Vec::new();
            if let Some(s) = data.skin.as_deref() {
                if pose {
                    if s.bind_poses.len() > crate::MAX_OBJECTS {
                        return Err(host("Mesh bindpose array exceeds output budget"));
                    }
                    for p in &s.bind_poses {
                        values.push(e.layouts.make(vm, MATRIX, p)?);
                    }
                } else {
                    if s.weights.len() != s.joints.len() || s.weights.len() > crate::MAX_OBJECTS {
                        return Err(host("Mesh skin weight arrays disagree"));
                    }
                    for (weights, joints) in s.weights.iter().zip(&s.joints) {
                        let [a, b, c, d] = *weights;
                        let [x, y, z, w] = joints.map(f32::from);
                        values.push(e.layouts.make(vm, WEIGHT, &[a, b, c, d, x, y, z, w])?);
                    }
                }
            }
            match (&mode, tail) {
                (Return::Direct, []) => {
                    Ok(Some(Value::Object(vm.new_array(element.clone(), values)?)))
                }
                (Return::Capsule(c), [out]) => {
                    let items = words(vm, &element, &values, stride)?;
                    c.write_words(vm, out, stride, &items)?;
                    Ok(None)
                }
                (Return::Pinned(ty, carrier), [out]) => {
                    let (address, units) = carrier.read(vm, out, ty)?;
                    if units < values.len() || units > crate::MAX_OBJECTS {
                        return Err(host("insufficient existing Mesh skin output capacity"));
                    }
                    let data = words(vm, &element, &values, stride)?;
                    if !data.is_empty() {
                        let len = data
                            .len()
                            .checked_mul(4)
                            .ok_or_else(|| host("Mesh skin output size overflow"))?;
                        vm.check_owned_guest_range(address, len)?;
                        let image: Vec<u8> = data.into_iter().flat_map(i32::to_le_bytes).collect();
                        vm.write_native(address, &image)?;
                    }
                    Ok(None)
                }
                _ => Err(host("wrong Mesh skin array readback arguments")),
            }
        });
    }
}

#[cfg(test)]
#[path = "modern_skin_readback_tests.rs"]
mod tests;
