// SPDX-License-Identifier: MPL-2.0
//! Exact Win64 Mono Unity 5.5.6f1 Material scalar/by-ref calls.
//! Dynamic script properties participate in readback and HasProperty.
//! Unlike CopyPropertiesFromMaterial, Material(Material) constructs from
//! saved shader properties rather than copying the runtime parameter sheet.
use super::legacy_material_lists55 as arrays;
use super::*;
use crate::native::gfx::LegacyBlockArrayKind as ArrayLane;
use crysirror_dotnet::clr::{metadata::TypeSig, runtime::MethodKey};
use glam::Mat4;

const OWNER: &str = "UnityEngine.Material";
const COLOR: &str = "UnityEngine.Color";
const MATRIX: &str = "UnityEngine.Matrix4x4";
const WIN64_MVID: [u8; 16] = [
    0xd2, 0xa1, 0x61, 0x50, 0xff, 0x0e, 0xa6, 0x40, 0xbe, 0x16, 0xa6, 0xc1, 0x75, 0x23, 0xd8, 0x09,
];

#[derive(Clone, Copy)]
enum Channel {
    Float,
    Color,
    Matrix,
}

struct Slot {
    token: u32,
    name: &'static str,
    channel: Channel,
    read: bool,
}

const SLOTS: [Slot; 6] = [
    Slot {
        token: 0x06000c94,
        name: "INTERNAL_CALL_SetColor",
        channel: Channel::Color,
        read: false,
    },
    Slot {
        token: 0x06000c97,
        name: "INTERNAL_CALL_GetColor",
        channel: Channel::Color,
        read: true,
    },
    Slot {
        token: 0x06000ca9,
        name: "INTERNAL_CALL_SetMatrix",
        channel: Channel::Matrix,
        read: false,
    },
    Slot {
        token: 0x06000cac,
        name: "INTERNAL_CALL_GetMatrix",
        channel: Channel::Matrix,
        read: true,
    },
    Slot {
        token: 0x06000cae,
        name: "SetFloat",
        channel: Channel::Float,
        read: false,
    },
    Slot {
        token: 0x06000cb0,
        name: "GetFloat",
        channel: Channel::Float,
        read: true,
    },
];

impl Slot {
    fn instance(&self) -> bool {
        matches!(self.channel, Channel::Float)
    }

    fn keys(&self) -> &'static [&'static str] {
        match (self.channel, self.read) {
            (Channel::Float, true) => &["System.Int32"],
            (Channel::Float, false) => &["System.Int32", "System.Single"],
            (Channel::Color, _) => &[OWNER, "System.Int32", "UnityEngine.Color&"],
            (Channel::Matrix, _) => &[OWNER, "System.Int32", "UnityEngine.Matrix4x4&"],
        }
    }

    fn run(&self, e: &Engine, vm: &mut Runtime, a: &[Value]) -> R<Option<Value>> {
        if (self.instance() && a.len() != self.keys().len() + 1)
            || (!self.instance() && a.len() != self.keys().len())
        {
            return Err(host("unexpected original Material scalar call"));
        }
        let id = e.world()?.id(&a[0])?;
        let key = a[1].as_i32()?;
        let name = e
            .gfx()?
            .registered_property_name(key)
            .ok_or_else(|| host("unregistered Shader.PropertyToID key"))?
            .to_owned();
        let data = material(e, vm, id)?;
        match (self.channel, self.read) {
            (Channel::Float, true) => {
                let v = match arrays::values(&data, &name, ArrayLane::Float)
                    .and_then(|v| v.first())
                    .copied()
                    .or_else(|| data.floats.get(&name).copied())
                {
                    Some(v) => v,
                    None => declared_property(e, &data, &name)?
                        .filter(|(ty, _)| matches!(ty, 2 | 3))
                        .map_or(0.0, |(_, d)| d[0]),
                };
                Ok(Some(Value::F32(v)))
            }
            (Channel::Float, false) => {
                let v = f32_arg(&a[2])?;
                let saved =
                    declared_property(e, &data, &name)?.is_some_and(|(ty, _)| matches!(ty, 2 | 3));
                drop(data);
                update_material(e, vm, id, |data| {
                    record_transient(data, &name, FLOAT, saved);
                    arrays::update_array_head(data, &name, ArrayLane::Float, &[v]);
                    data.floats.insert(name, v);
                })?;
                Ok(None)
            }
            (Channel::Color, true) => {
                let v = match arrays::values(&data, &name, ArrayLane::Vector)
                    .and_then(|v| v.get(..4))
                    .and_then(|v| <[f32; 4]>::try_from(v).ok())
                    .or_else(|| data.colors.get(&name).map(|v| v.to_array()))
                {
                    Some(v) => v,
                    None => declared_property(e, &data, &name)?
                        .filter(|(ty, _)| matches!(ty, 0 | 1))
                        .map_or([0.0; 4], |(_, d)| d),
                };
                e.layouts.put_color(vm, &a[2], v)?;
                Ok(None)
            }
            (Channel::Color, false) => {
                let v = Vec4::from_array(e.layouts.color(vm, &a[2])?);
                let saved =
                    declared_property(e, &data, &name)?.is_some_and(|(ty, _)| matches!(ty, 0 | 1));
                drop(data);
                update_material(e, vm, id, |data| {
                    record_transient(data, &name, COLOR_LANE, saved);
                    arrays::update_array_head(data, &name, ArrayLane::Vector, &v.to_array());
                    data.colors.insert(name, v);
                })?;
                Ok(None)
            }
            (Channel::Matrix, true) => {
                let v = arrays::values(&data, &name, ArrayLane::Matrix)
                    .and_then(|v| v.get(..16))
                    .map(Mat4::from_cols_slice)
                    .or_else(|| data.matrices.get(&name).copied())
                    .unwrap_or(Mat4::IDENTITY);
                e.layouts.put_mat4(vm, &a[2], v)?;
                Ok(None)
            }
            (Channel::Matrix, false) => {
                let v = e.layouts.mat4(vm, &a[2])?;
                drop(data);
                update_material(e, vm, id, |data| {
                    arrays::update_array_head(data, &name, ArrayLane::Matrix, &v.to_cols_array());
                    data.matrices.insert(name, v);
                })?;
                Ok(None)
            }
        }
    }
}

const FLOAT: u8 = 1;
const COLOR_LANE: u8 = 2;

fn record_transient(data: &mut MaterialData, name: &str, lane: u8, saved: bool) {
    if saved {
        if let Some(transient) = data.legacy_material55_transient.as_mut() {
            if let Some(value) = transient.lanes.get_mut(name) {
                *value &= !lane;
                if *value == 0 {
                    transient.lanes.remove(name);
                }
            }
        }
    } else {
        let transient = data
            .legacy_material55_transient
            .get_or_insert_with(Default::default);
        *transient.lanes.entry(name.to_owned()).or_default() |= lane;
    }
}

pub(super) fn saved_copy(source: &MaterialData) -> MaterialData {
    let mut data = source.clone();
    if let Some(transient) = data.legacy_material55_transient.take() {
        for name in transient.arrays.keys() {
            data.arrays.remove(name);
        }
        for (name, lanes) in transient.lanes {
            if lanes & FLOAT != 0 {
                data.floats.remove(&name);
            }
            if lanes & COLOR_LANE != 0 {
                data.colors.remove(&name);
            }
        }
    }
    data.matrices.clear();
    data
}

pub(super) fn contains_scalar(m: &MaterialData, name: &str) -> bool {
    m.floats.contains_key(name) || m.colors.contains_key(name) || m.matrices.contains_key(name)
}

fn verified(vm: &Runtime, e: &Engine) -> bool {
    if e.unity_version != "5.5.6f1" || e.build_target != Some(19) {
        return false;
    }
    let Some((asm, module)) = vm
        .assemblies()
        .find(|(_, a)| a.name == "UnityEngine" && a.module_version_id == WIN64_MVID)
    else {
        return false;
    };
    let (Ok(m), Ok(c), Ok(x)) = (
        vm.find_type(asm, OWNER),
        vm.find_type(asm, COLOR),
        vm.find_type(asm, MATRIX),
    ) else {
        return false;
    };
    let byref = |t| TypeSig::ByRef(Box::new(TypeSig::ValueType(t)));
    let check = |token, name, instance, params: &[TypeSig], result: TypeSig| {
        module.method(token).is_ok_and(|d| {
            let s = &d.signature;
            d.name == name
                && d.owner == m.token
                && d.body.is_none()
                && (d.flags & 0x10 == 0) == instance
                && d.flags & (0x400 | 0x2000) == 0
                && d.impl_flags == 0x1000
                && s.has_this == instance
                && !s.explicit_this
                && s.generic_arity == 0
                && s.calling_convention == 0
                && s.sentinel.is_none()
                && s.return_type == result
                && s.params == params
        })
    };
    SLOTS.iter().all(|slot| {
        let (params, result) = match (slot.channel, slot.read) {
            (Channel::Float, true) => (vec![TypeSig::I4], TypeSig::R4),
            (Channel::Float, false) => (vec![TypeSig::I4, TypeSig::R4], TypeSig::Void),
            (Channel::Color, _) => (
                vec![TypeSig::Class(m.token), TypeSig::I4, byref(c.token)],
                TypeSig::Void,
            ),
            (Channel::Matrix, _) => (
                vec![TypeSig::Class(m.token), TypeSig::I4, byref(x.token)],
                TypeSig::Void,
            ),
        };
        check(slot.token, slot.name, slot.instance(), &params, result)
    }) && check(
        0x06000ce9,
        "HasProperty",
        true,
        &[TypeSig::I4],
        TypeSig::Bool,
    ) && check(
        0x06000cf7,
        "Internal_CreateWithMaterial",
        false,
        &[TypeSig::Class(m.token), TypeSig::Class(m.token)],
        TypeSig::Void,
    )
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) -> bool {
    if !verified(vm, e) {
        return false;
    }
    // The exact old instance array family is separate from Shader globals.
    let profile = vm.assemblies().find_map(|(asm, m)| {
        (m.name == "UnityEngine" && m.module_version_id == WIN64_MVID).then_some(asm)
    });
    if let Some(asm) = profile {
        arrays::install(vm, e, asm);
    }
    for slot in &SLOTS {
        let e = e.clone();
        vm.bind(
            MethodKey::new(OWNER, slot.name, slot.keys(), !slot.instance()),
            move |vm, a| slot.run(&e, vm, a),
        );
    }
    true
}

#[cfg(test)]
#[path = "legacy_scalar55_tests.rs"]
mod tests;
