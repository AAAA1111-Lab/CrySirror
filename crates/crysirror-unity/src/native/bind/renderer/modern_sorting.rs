// SPDX-License-Identifier: MPL-2.0
//! Native Renderer sorting order and layer ID on exact Linux Mono layouts.
//! The live serialized fields are consumed by the existing sprite draw pass.
use super::modern_mono;
use crate::managed::Value as Field;
use crate::native::{
    Shared,
    bind::props,
    bind::props::mono6::{matches_call, verified_linux_core},
    host,
};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};

const OWNER: &str = "UnityEngine.Renderer";
const ORDER: &str = "m_SortingOrder";
const LAYER: &str = "m_SortingLayerID";
const INVALID_LAYER: &str = "Invalid layer id. Please use the unique id of the layer (which is not the same as its index in the list).";

#[derive(Clone, Copy)]
enum FieldKind {
    Order,
    Layer,
}

impl FieldKind {
    fn key(self) -> &'static str {
        match self {
            Self::Order => ORDER,
            Self::Layer => LAYER,
        }
    }
}

pub(super) fn install(vm: &mut Runtime, engine: &Shared) {
    // 2023.2's layer getter reads a different slot from the one its setter
    // updates. Only its independently verified signed order is enabled here.
    let (token, layer) = match engine.unity_version.as_str() {
        "2023.2.22f1" => (0x0600_0FE9, None),
        "6000.0.85f2" => (0x0600_10C6, Some(0x0600_10C4)),
        "6000.7.0f1" => (0x0600_1160, Some(0x0600_115E)),
        _ => return,
    };
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(engine, a.module_version_id)
    }) else {
        return;
    };
    let Ok(renderer) = vm.find_type(asm, OWNER) else {
        return;
    };
    for (kind, first, names) in [
        (
            FieldKind::Order,
            Some(token),
            ["get_sortingOrder_Injected", "set_sortingOrder_Injected"],
        ),
        (
            FieldKind::Layer,
            layer,
            ["get_sortingLayerID_Injected", "set_sortingLayerID_Injected"],
        ),
    ] {
        let Some(first) = first else { continue };
        for (i, name) in names.into_iter().enumerate() {
            let set = i == 1;
            let (params, ret, key_params): (&[TypeSig], _, &[&str]) = if set {
                (
                    &[TypeSig::I, TypeSig::I4],
                    TypeSig::Void,
                    &["System.IntPtr", "System.Int32"],
                )
            } else {
                (&[TypeSig::I], TypeSig::I4, &["System.IntPtr"])
            };
            if !vm
                .find_method(asm, OWNER, name, params.len())
                .and_then(|h| vm.assembly(asm)?.method(h.token))
                .is_ok_and(|d| d.token == first + i as u32 && matches_call(d, params, &ret))
                || vm.has_any_binding(OWNER, name, params.len(), true)
            {
                continue;
            }
            let (e, renderer) = (engine.clone(), renderer.clone());
            vm.bind(
                MethodKey::new(OWNER, name, key_params, true),
                move |vm, a| {
                    let Some((raw, rest)) = a.split_first() else {
                        return Err(host("missing Renderer sorting receiver"));
                    };
                    let id = modern_mono::receiver(&e, vm, &renderer, raw)?;
                    let field = kind.key();
                    let valid_layer = |id: i32| {
                        id == 0
                            || e.sorting_layers
                                .iter()
                                .any(|(_, unique)| *unique == id as u32)
                    };
                    match (set, rest) {
                        (false, []) => {
                            let value = props::with_fields(&e, id, |f, _| {
                                f.int(field).unwrap_or(0) as i32
                            })?;
                            let value = match kind {
                                FieldKind::Order => i32::from(value as i16),
                                FieldKind::Layer if !valid_layer(value) => 0,
                                FieldKind::Layer => value,
                            };
                            Ok(Some(Value::I32(value)))
                        }
                        (true, [Value::I32(value)]) => {
                            let value = match kind {
                                FieldKind::Order => i32::from(*value as i16),
                                FieldKind::Layer if !valid_layer(*value) => {
                                    e.warn(INVALID_LAYER);
                                    return Ok(None);
                                }
                                FieldKind::Layer => *value,
                            };
                            let old = props::with_fields(&e, id, |f, _| f.int(field).unwrap_or(0))?;
                            if old != i64::from(value) {
                                props::update_fields(&e, id, |f| {
                                    props::set_field(f, field, Field::Int(i64::from(value)))
                                })?;
                            }
                            Ok(None)
                        }
                        _ => Err(host("unverified Renderer sorting ABI")),
                    }
                },
            );
        }
    }
}
