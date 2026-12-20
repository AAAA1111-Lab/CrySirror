// SPDX-License-Identifier: MPL-2.0
//! Exact Renderer lightmap association and atlas UV transform on scoped
//! Linux Mono frameworks. No new baking or realtime GI solver.
use super::{Shared, host, modern_mono, props};
use crate::managed::Value as Field;
use crate::native::bind::props::mono6::{matches_call, valid_reference, verified_linux_core};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};
use glam::Vec4;

const OWNER: &str = "UnityEngine.Renderer";
const KIND: &str = "UnityEngineInternal.LightmapType";
const VECTOR: &str = "UnityEngine.Vector4";
const GET_INDEX: &str = "GetLightmapIndex_Injected";
const SET_INDEX: &str = "SetLightmapIndex_Injected";
const GET_ST: &str = "GetLightmapST_Injected";
const SET_ST: &str = "SetLightmapST_Injected";
const SET_STATIC_ST: &str = "SetStaticLightmapST_Injected";

const SLOTS: [(&str, &str); 2] = [
    ("m_LightmapIndex", "m_LightmapTilingOffset"),
    ("m_LightmapIndexDynamic", "m_LightmapTilingOffsetDynamic"),
];

fn tokens(e: &super::Engine) -> Option<(u32, u32)> {
    match e.unity_version.as_str() {
        "2023.2.22f1" => Some((0x0600_0ffe, 0x0600_0fbc)),
        "6000.0.85f2" => Some((0x0600_10dc, 0x0600_1095)),
        "6000.7.0f1" => Some((0x0600_117a, 0x0600_112d)),
        _ => None,
    }
}

const IDENTITY_ST: [f32; 4] = [1., 1., 0., 0.];

fn st_field(f: &super::Fields, key: &str) -> [f32; 4] {
    f.components(key)
        .and_then(|v| <[f32; 4]>::try_from(v).ok())
        .unwrap_or(IDENTITY_ST)
}

/// Owned Renderer atlas coordinates. A verified static batch already has
/// its atlas transform in lightmap UVs. Its public property can still
/// change, but applying it again during drawing double-offsets the mesh.
pub(crate) fn baked_atlas_st(e: &super::Engine, vm: &Runtime, f: &super::Fields) -> [f32; 4] {
    if super::static_batch_range(f).is_some()
        && tokens(e).is_some()
        && vm.assemblies().any(|(_, a)| {
            a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
        })
    {
        return IDENTITY_ST;
    }
    st_field(f, SLOTS[0].1)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((first, static_token)) = tokens(e) else {
        return;
    };
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let (Ok(renderer), Ok(kind), Ok(vec)) = (
        vm.find_type(asm, OWNER),
        vm.find_type(asm, KIND),
        vm.find_type(asm, VECTOR),
    ) else {
        return;
    };
    let kind_type = TypeSig::ValueType(kind.token);
    let vec_ref = TypeSig::ByRef(Box::new(TypeSig::ValueType(vec.token)));
    for (index, (name, sig, key, ret)) in [
        (
            GET_INDEX,
            vec![TypeSig::I, kind_type.clone()],
            &["System.IntPtr", KIND][..],
            TypeSig::I4,
        ),
        (
            SET_INDEX,
            vec![TypeSig::I, TypeSig::I4, kind_type.clone()],
            &["System.IntPtr", "System.Int32", KIND][..],
            TypeSig::Void,
        ),
        (
            GET_ST,
            vec![TypeSig::I, kind_type.clone(), vec_ref.clone()],
            &["System.IntPtr", KIND, "UnityEngine.Vector4&"][..],
            TypeSig::Void,
        ),
        (
            SET_ST,
            vec![TypeSig::I, vec_ref.clone(), kind_type],
            &["System.IntPtr", "UnityEngine.Vector4&", KIND][..],
            TypeSig::Void,
        ),
        (
            SET_STATIC_ST,
            vec![TypeSig::I, vec_ref],
            &["System.IntPtr", "UnityEngine.Vector4&"][..],
            TypeSig::Void,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let token = if index == 4 {
            static_token
        } else {
            first + index as u32
        };
        if !vm
            .find_method(asm, OWNER, name, sig.len())
            .and_then(|h| vm.assembly(asm)?.method(h.token))
            .is_ok_and(|d| {
                d.owner == renderer.token && d.token == token && matches_call(d, &sig, &ret)
            })
            || vm.has_any_binding(OWNER, name, sig.len(), true)
        {
            continue;
        }
        let (engine, renderer, vec) = (e.clone(), renderer.clone(), vec.clone());
        vm.bind(
            MethodKey::new(OWNER, name, key, true),
            move |vm, arguments| {
                let Some((raw, rest)) = arguments.split_first() else {
                    return Err(host("missing Renderer lightmap receiver"));
                };
                let id = modern_mono::receiver(&engine, vm, &renderer, raw)?;
                let slot = |tag: &Value| {
                    let index = usize::try_from(tag.as_i32()?)
                        .map_err(|_| host("invalid lightmap type"))?;
                    SLOTS
                        .get(index)
                        .copied()
                        .ok_or_else(|| host("invalid lightmap type"))
                };
                let write_st = |vm: &mut Runtime, input: &Value, field: &str, static_call: bool| -> super::R<Option<Value>> {
                    if !valid_reference(vm, input, Some(&vec))? {
                        return Err(host("Renderer lightmap requires a typed Vector4 input"));
                    }
                    let st = engine.layouts.vec4(vm, input)?;
                    if !st.is_finite() {
                        return Err(host("nonfinite Renderer lightmap UV transform not supported"));
                    }
                    if static_call && props::with_fields(&engine, id, |f, _| {
                        super::static_batch_range(f).is_some()
                    })? {
                        let name = {
                            let w = engine.world()?;
                            w.obj(w.owner(id)?)?.name.clone()
                        };
                        engine.warn(format!(
                            "The renderer {name} is a part of a static batch. Setting the lightmap scale and offset will not affect the rendering. The scale and offset is already burnt into the lightmapping UVs in the static batch."
                        ));
                    }
                    let old = props::with_fields(&engine, id, |f, _| st_field(f, field))?;
                    if old != st.to_array() {
                        props::update_fields(&engine, id, |f| {
                            props::set_field(f, field, Field::Floats(st.to_array().to_vec()));
                        })?;
                    }
                    Ok(None)
                };
                match (index, rest) {
                    (0, [tag]) => {
                        let (field, _) = slot(tag)?;
                        let n =
                            props::with_fields(&engine, id, |f, _| f.int(field).unwrap_or(0xffff))?;
                        let n = u16::try_from(n).unwrap_or(u16::MAX);
                        Ok(Some(Value::I32(if n == u16::MAX {
                            -1
                        } else {
                            i32::from(n)
                        })))
                    }
                    (1, [Value::I32(n), tag]) => {
                        let (field, _) = slot(tag)?;
                        let value = if *n == -1 {
                            u16::MAX
                        } else if let Ok(n) = u16::try_from(*n) {
                            n
                        } else {
                            engine.warn("Lightmap index must be less than 65535");
                            u16::MAX
                        };
                        props::update_fields(&engine, id, |f| {
                            props::set_field(f, field, Field::Int(i64::from(value)));
                        })?;
                        Ok(None)
                    }
                    (2, [tag, out]) => {
                        let (_, field) = slot(tag)?;
                        if !valid_reference(vm, out, Some(&vec))? {
                            return Err(host("Renderer lightmap requires a typed Vector4 output"));
                        }
                        let st = props::with_fields(&engine, id, |f, _| st_field(f, field))?;
                        engine.layouts.put_vec4(vm, out, Vec4::from_array(st))?;
                        Ok(None)
                    }
                    (3, [input, tag]) => {
                        let (_, field) = slot(tag)?;
                        write_st(vm, input, field, false)
                    }
                    (4, [input]) => write_st(vm, input, SLOTS[0].1, true),
                    _ => Err(host("unexpected Renderer lightmap ABI")),
                }
            },
        );
    }
}
