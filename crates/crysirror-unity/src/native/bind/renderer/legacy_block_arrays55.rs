// SPDX-License-Identifier: MPL-2.0
//! Windows x64 .555 MaterialPropertyBlock stores distinct array types even
//! under the same name. Its scalar operations share an existing array's head
//! but an existing scalar never changes to an array.
use super::*;
use crate::native::gfx::LegacyBlockArrayKind as Array;
use crysirror_dotnet::clr::{TypeHandle, metadata::TypeSig, value::ObjectData};

const OWNER: &str = "UnityEngine.MaterialPropertyBlock";

#[derive(Clone, Copy)]
struct Slot {
    kind: Array,
    element: &'static str,
    width: usize,
    tokens: [u32; 4],
    methods: [&'static str; 4], // get array, fill list, set array, set list
}

const SLOTS: [Slot; 3] = [
    Slot {
        kind: Array::Float,
        element: "System.Single",
        width: 1,
        tokens: [0x060005ef, 0x060005ed, 0x06000600, 0x06000601],
        methods: [
            "GetFloatArray",
            "GetFloatArrayImplList",
            "SetFloatArrayImpl",
            "SetFloatArrayImplList",
        ],
    },
    Slot {
        kind: Array::Vector,
        element: "UnityEngine.Vector4",
        width: 4,
        tokens: [0x060005f4, 0x060005f2, 0x06000606, 0x06000607],
        methods: [
            "GetVectorArray",
            "GetVectorArrayImplList",
            "SetVectorArrayImpl",
            "SetVectorArrayImplList",
        ],
    },
    Slot {
        kind: Array::Matrix,
        element: "UnityEngine.Matrix4x4",
        width: 16,
        tokens: [0x060005f9, 0x060005f7, 0x0600060c, 0x0600060d],
        methods: [
            "GetMatrixArray",
            "GetMatrixArrayImplList",
            "SetMatrixArrayImpl",
            "SetMatrixArrayImplList",
        ],
    },
];

pub(super) fn verified(vm: &Runtime, e: &Engine) -> bool {
    if e.unity_version != "5.5.6f1" || !legacy_property_block::verified(vm, e) {
        return false;
    }
    let Some((id, asm)) = vm.assemblies().find(|(_, m)| m.name == "UnityEngine") else {
        return false;
    };
    let Ok(owner) = vm.find_type(id, OWNER) else {
        return false;
    };
    SLOTS.into_iter().all(|slot| {
        let element = if slot.kind == Array::Float {
            TypeSig::R4
        } else {
            let Ok(ty) = vm.find_type(id, slot.element) else {
                return false;
            };
            TypeSig::ValueType(ty.token)
        };
        let arr = TypeSig::SzArray(Box::new(element));
        let list = [TypeSig::I4, TypeSig::Object];
        let direct = [TypeSig::I4, arr.clone()];
        [
            (&[TypeSig::I4][..], &arr),
            (&list[..], &TypeSig::Void),
            (&direct[..], &TypeSig::Void),
            (&list[..], &TypeSig::Void),
        ]
        .into_iter()
        .enumerate()
        .all(|(i, (params, result))| {
            asm.method(slot.tokens[i]).is_ok_and(|m| {
                let s = &m.signature;
                m.owner == owner.token
                    && m.name == slot.methods[i]
                    && m.body.is_none()
                    && m.flags & (0x10 | 0x400 | 0x2000) == 0
                    && m.impl_flags == 0x1000
                    && s.has_this
                    && !s.explicit_this
                    && s.generic_arity == 0
                    && s.sentinel.is_none()
                    && s.calling_convention == 0
                    && s.params == params
                    && &s.return_type == result
            })
        })
    })
}

fn values<'a>(data: &'a MaterialData, name: &str, kind: Array) -> Option<&'a [f32]> {
    Some(
        data.legacy_block_arrays
            .get(name)?
            .values
            .get(&kind)?
            .as_slice(),
    )
}

fn set_first(data: &mut MaterialData, name: &str, kind: Array, first: &[f32]) {
    let Some(group) = data.legacy_block_arrays.get_mut(name) else {
        return;
    };
    let Some(array) = group.values.get_mut(&kind) else {
        return;
    };
    let Some(head) = array.get_mut(..first.len()) else {
        return;
    };
    head.copy_from_slice(first);
    // Leave the renderer's existing flattened view consistent with whichever
    // kind the last array write projected. CPU readback always uses the kind.
    if group.projected == Some(kind)
        && let Some(projected) = data.arrays.get_mut(name)
        && let Some(head) = projected.get_mut(..first.len())
    {
        head.copy_from_slice(first);
    }
}

pub(super) fn first_float(data: &MaterialData, name: &str) -> Option<f32> {
    values(data, name, Array::Float)?.first().copied()
}

pub(super) fn set_first_float(data: &mut MaterialData, name: &str, value: f32) {
    set_first(data, name, Array::Float, &[value]);
}

pub(super) fn first_vector(data: &MaterialData, name: &str) -> Option<Vec4> {
    let lanes: &[f32; 4] = values(data, name, Array::Vector)?
        .get(..4)?
        .try_into()
        .ok()?;
    Some(Vec4::from_array(*lanes))
}

pub(super) fn set_first_vector(data: &mut MaterialData, name: &str, value: Vec4) {
    set_first(data, name, Array::Vector, &value.to_array());
}

pub(super) fn first_matrix(data: &MaterialData, name: &str) -> Option<Mat4> {
    let lanes: &[f32; 16] = values(data, name, Array::Matrix)?
        .get(..16)?
        .try_into()
        .ok()?;
    Some(Mat4::from_cols_array(lanes))
}

pub(super) fn set_first_matrix(data: &mut MaterialData, name: &str, value: Mat4) {
    set_first(data, name, Array::Matrix, &value.to_cols_array());
}

fn existing_scalar(data: &MaterialData, name: &str, kind: Array) -> bool {
    match kind {
        Array::Float => data.floats.contains_key(name),
        Array::Vector => data.colors.contains_key(name),
        Array::Matrix => data.matrices.contains_key(name),
    }
}

impl Slot {
    fn element_type(self, e: &Engine, vm: &mut Runtime) -> R<TypeHandle> {
        if self.kind == Array::Float {
            Ok(vm.builtin(self.element))
        } else {
            e.managed_type(vm, self.element)
        }
    }

    fn read(self, e: &Engine, vm: &mut Runtime, args: &[Value], list: bool) -> R<Option<Value>> {
        let name = prop_name(e, &args[1])?;
        let (_, data) = block(e, vm, &args[0])?;
        let lanes = values(&data, &name, self.kind).unwrap_or_default();
        if lanes.is_empty() && !list {
            return Ok(Some(Value::Null));
        }
        let values = lanes
            .chunks_exact(self.width)
            .map(|v| {
                if self.kind == Array::Float {
                    Ok(Value::F32(v[0]))
                } else {
                    e.layouts.make(vm, self.element, v)
                }
            })
            .collect::<R<Vec<_>>>()?;
        if list {
            vm.list_assign(args[2].as_object()?, values)?;
            Ok(None)
        } else {
            let ty = self.element_type(e, vm)?;
            Ok(Some(Value::Object(vm.new_array(ty, values)?)))
        }
    }

    fn write(self, e: &Engine, vm: &mut Runtime, args: &[Value], list: bool) -> R<Option<Value>> {
        let name = prop_name(e, &args[1])?;
        let (index, mut data) = block(e, vm, &args[0])?;
        let argument = args[2].as_object()?;
        let (array, count) = if list {
            let (backing, count) = vm.list_backing(argument)?;
            (backing, Some(count))
        } else {
            (argument, None)
        };
        let old = values(&data, &name, self.kind);
        let max_count = old
            .map(|v| v.len() / self.width)
            .or_else(|| existing_scalar(&data, &name, self.kind).then_some(0));
        let (incoming, picked) = {
            let ObjectData::Array { elements, .. } = vm.heap.get(array)? else {
                return Err(host("expected typed array or List backing array"));
            };
            let incoming = count.unwrap_or(elements.len());
            if incoming == 0 || incoming > elements.len() {
                return Err(host("invalid material property array count"));
            }
            let limit = max_count.map_or(incoming, |n| n.min(incoming));
            (
                incoming,
                elements
                    .iter()
                    .take(limit)
                    .map(|v| v.clone())
                    .collect::<Vec<Value>>(),
            )
        };
        if let Some(max) = max_count
            && incoming > max
        {
            e.warn(format!("Property ({name}) exceeds previous array size ({incoming} vs {max}). Cap to previous size."));
        }
        if picked.is_empty() {
            return Ok(None);
        }
        let size = picked
            .len()
            .checked_mul(self.width)
            .ok_or_else(|| host("property array too large"))?;
        let mut flat = Vec::with_capacity(size);
        for v in picked {
            if self.kind == Array::Float {
                flat.push(f32_arg(&v)?);
            } else {
                flat.extend(e.layouts.read(vm, self.element, &v)?);
            }
        }
        if let Some(old) = old {
            material::fix_array_length(&mut flat, old);
        }
        let group = data.legacy_block_arrays.entry(name.clone()).or_default();
        group.values.insert(self.kind, flat.clone());
        group.projected = Some(self.kind);
        data.arrays.insert(name, flat);
        e.native_set(index, NativeValue::Block(data))?;
        Ok(None)
    }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    for slot in SLOTS {
        on(
            vm,
            e,
            OWNER,
            &[slot.methods[0]],
            1,
            false,
            move |e, vm, a| slot.read(e, vm, a, false),
        );
        on(
            vm,
            e,
            OWNER,
            &[slot.methods[1]],
            2,
            false,
            move |e, vm, a| slot.read(e, vm, a, true),
        );
        on(
            vm,
            e,
            OWNER,
            &[slot.methods[2]],
            2,
            false,
            move |e, vm, a| slot.write(e, vm, a, false),
        );
        on(
            vm,
            e,
            OWNER,
            &[slot.methods[3]],
            2,
            false,
            move |e, vm, a| slot.write(e, vm, a, true),
        );
    }
}

#[cfg(test)]
#[path = "legacy_block_arrays55_tests.rs"]
mod tests;
