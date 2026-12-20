// SPDX-License-Identifier: MPL-2.0
//! Original .555 Win64 Material UV state, without texture reads or rendering.
use super::{CLASS_MATERIAL, Engine, MaterialData, R, Runtime, Shared, TexEnv, Value, Vec2, Vec4};
use super::{declared_property, host, material, text, update_material};
use crate::native::bind::{managed_utf16::typed_referenced_value, props::mono6::matches_call};
use crysirror_dotnet::clr::{TypeHandle, metadata::TypeSig, runtime::MethodKey};

const OWNER: &str = "UnityEngine.Material";
const V2: &str = "UnityEngine.Vector2";
const V4: &str = "UnityEngine.Vector4";
const WIN64_MVID: [u8; 16] = [
    0xd2, 0xa1, 0x61, 0x50, 0xff, 0x0e, 0xa6, 0x40, 0xbe, 0x16, 0xa6, 0xc1, 0x75, 0x23, 0xd8, 0x09,
];

#[derive(Clone, Copy)]
enum Method {
    Get,
    Offset,
    Scale,
}

const SLOTS: [(u32, &str, Method); 3] = [
    (0x06000ca0, "Internal_GetTextureScaleAndOffset", Method::Get),
    (0x06000ca2, "INTERNAL_CALL_SetTextureOffset", Method::Offset),
    (0x06000ca5, "INTERNAL_CALL_SetTextureScale", Method::Scale),
];

fn verified(vm: &Runtime, e: &Engine) -> Option<(TypeHandle, TypeHandle)> {
    if e.unity_version != "5.5.6f1" || e.build_target != Some(19) {
        return None;
    }
    let (asm, module) = vm
        .assemblies()
        .find(|(_, a)| a.name == "UnityEngine" && a.module_version_id == WIN64_MVID)?;
    let material = vm.find_type(asm, OWNER).ok()?;
    let vec2 = vm.find_type(asm, V2).ok()?;
    let vec4 = vm.find_type(asm, V4).ok()?;
    for (token, name, part) in SLOTS {
        let m = module.method(token).ok()?;
        let t = if matches!(part, Method::Get) {
            &vec4
        } else {
            &vec2
        };
        let params = [
            TypeSig::Class(material.token),
            TypeSig::String,
            TypeSig::ByRef(Box::new(TypeSig::ValueType(t.token))),
        ];
        if m.owner != material.token || m.name != name || !matches_call(m, &params, &TypeSig::Void)
        {
            return None;
        }
    }
    Some((vec2, vec4))
}

fn name(vm: &Runtime, v: &Value) -> R<Option<String>> {
    if v.is_null() {
        return Ok(None);
    }
    let mut name = text(vm, v)?;
    if let Some(end) = name.find('\0') {
        name.truncate(end);
    }
    Ok(Some(name))
}

pub(super) fn default_texenv() -> TexEnv {
    TexEnv {
        texture: None,
        scale: Vec2::ONE,
        offset: Vec2::ZERO,
    }
}

pub(super) fn contains_named(data: &MaterialData, name: &str) -> bool {
    data.legacy_material55_transient
        .as_ref()
        .is_some_and(|data| data.named_texenv.contains_key(name))
}

fn read(data: &MaterialData, key: Option<&str>) -> (Vec2, Vec2) {
    let legacy = data.legacy_material55_transient.as_ref();
    let stored = match key {
        Some(key) => legacy
            .and_then(|d| d.named_texenv.get(key))
            .map(|t| (t.scale, t.offset))
            .or_else(|| data.textures.get(key).map(|t| (t.scale, t.offset))),
        None => legacy.and_then(|d| d.null_uv),
    };
    stored.unwrap_or((Vec2::ONE, Vec2::ZERO))
}

fn canonicalize(value: Vec2, default: Vec2) -> Vec2 {
    // Original Win64 2786d0 snaps *the pair* only if both absolute deltas
    // are at most the f32 constant at 0x10588a4. The two unrelated UV pairs
    // each have their own default. Preserve all supplied bits when outside.
    const EPS: f32 = f32::from_bits(0x358637bd);
    let delta = (value - default).abs();
    if delta.x <= EPS && delta.y <= EPS {
        default
    } else {
        value
    }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) -> bool {
    let Some((vec2, vec4)) = verified(vm, e) else {
        return false;
    };
    for (_, method, part) in SLOTS {
        let e = e.clone();
        let byref = if matches!(part, Method::Get) {
            vec4.clone()
        } else {
            vec2.clone()
        };
        let byref_name = if matches!(part, Method::Get) {
            "UnityEngine.Vector4&"
        } else {
            "UnityEngine.Vector2&"
        };
        vm.bind(
            MethodKey::new(OWNER, method, &[OWNER, "System.String", byref_name], true),
            move |vm, args| {
                let [this, property, vector] = args else {
                    return Err(host("Material .555 UV argument count"));
                };
                let id = {
                    let world = e.world()?;
                    let id = world.id(this)?;
                    if world.obj(id)?.class != CLASS_MATERIAL {
                        return Err(host("Material .555 UV requires a live Material"));
                    }
                    id
                };
                let property = name(vm, property)?;
                let data = material(&e, vm, id)?;
                let (mut scale, mut offset) = read(&data, property.as_deref());
                let input = typed_referenced_value(vm, vector, &byref)?;
                if matches!(part, Method::Get) {
                    e.layouts.put_vec4(
                        vm,
                        vector,
                        Vec4::new(scale.x, scale.y, offset.x, offset.y),
                    )?;
                    return Ok(None);
                }
                let value = e.layouts.vec2(vm, &input)?;
                match part {
                    Method::Scale => scale = value,
                    Method::Offset => offset = value,
                    Method::Get => unreachable!(),
                }
                scale = canonicalize(scale, Vec2::ONE);
                offset = canonicalize(offset, Vec2::ZERO);
                let saved = match property.as_deref() {
                    Some(key) => matches!(declared_property(&e, &data, key)?, Some((4, _))),
                    None => false,
                };
                drop(data);
                update_material(&e, vm, id, |data| {
                    if let (true, Some(key)) = (saved, property.as_ref()) {
                        // Declared textures use the ordinary owner-local TexEnv;
                        // update two values without resolving or replacing the texture.
                        let t = data
                            .textures
                            .entry(key.clone())
                            .or_insert_with(TexEnv::default);
                        t.scale = scale;
                        t.offset = offset;
                        if let Some(transient) = data.legacy_material55_transient.as_mut() {
                            transient.named_texenv.remove(key);
                        }
                    } else {
                        // The original temporary runtime sheet accepts arbitrary
                        // names (including non-texture shader properties). The
                        // null ID is distinct from the actual empty string.
                        let t = data
                            .legacy_material55_transient
                            .get_or_insert_with(Default::default);
                        match property {
                            Some(key) => {
                                let slot = t.named_texenv.entry(key).or_insert_with(default_texenv);
                                slot.scale = scale;
                                slot.offset = offset;
                            }
                            None => t.null_uv = Some((scale, offset)),
                        }
                    }
                })?;
                Ok(None)
            },
        );
    }
    true
}

#[cfg(test)]
#[path = "legacy_texture_uv55_tests.rs"]
mod tests;
