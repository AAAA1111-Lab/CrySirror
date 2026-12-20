// SPDX-License-Identifier: MPL-2.0
//! Exact modern Linux Mono SpriteRenderer flip bytes. In the Simple CPU
//! projection both the local quad and its bounds reflect about the pivot;
//! the GameObject transform and other components are untouched.
use crate::managed::{Fields, Value as Field};
use crate::native::{
    Engine, Shared,
    bind::props::{self, mono6},
    host,
};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};

const CLASS: i32 = 212;
const OWNER: &str = "UnityEngine.SpriteRenderer";
const X: &str = "m_FlipX";
const Y: &str = "m_FlipY";

const OPS: &[(&str, &str, bool)] = &[
    ("get_flipX_Injected", X, false),
    ("set_flipX_Injected", X, true),
    ("get_flipY_Injected", Y, false),
    ("set_flipY_Injected", Y, true),
];

fn first(e: &Engine) -> Option<u32> {
    match e.unity_version.as_str() {
        "2023.2.22f1" => Some(0x0600_244b),
        "6000.0.85f2" => Some(0x0600_04b3),
        "6000.7.0f1" => Some(0x0600_042f),
        _ => None,
    }
}

fn assembly(e: &Engine, vm: &Runtime) -> Option<usize> {
    first(e)?;
    vm.assemblies().find_map(|(i, a)| {
        (a.name == "UnityEngine.CoreModule" && mono6::verified_linux_core(e, a.module_version_id))
            .then_some(i)
    })
}

pub(crate) fn supported(e: &Engine, vm: &Runtime) -> bool {
    assembly(e, vm).is_some()
}

pub(crate) fn axes(f: &Fields) -> (bool, bool) {
    (f.bool(X).unwrap_or(false), f.bool(Y).unwrap_or(false))
}

/// Keep the CPU fallback's corner order (and thus front winding), and move
/// the already flipped UVs along the mirrored endpoints.
pub(crate) fn reflect_range(lo: f32, hi: f32, flip: bool) -> (f32, f32) {
    if flip { (-hi, -lo) } else { (lo, hi) }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let (Some(asm), Some(token)) = (assembly(e, vm), first(e)) else {
        return;
    };
    let Ok(ty) = vm.find_type(asm, OWNER) else {
        return;
    };
    let get = [TypeSig::I];
    let set = [TypeSig::I, TypeSig::Bool];
    if !OPS.iter().enumerate().all(|(i, &(name, _, setter))| {
        let (params, ret): (&[TypeSig], _) = if setter {
            (&set, TypeSig::Void)
        } else {
            (&get, TypeSig::Bool)
        };
        !vm.has_any_binding(OWNER, name, params.len(), true)
            && vm
                .find_method(asm, OWNER, name, params.len())
                .and_then(|handle| vm.assembly(asm)?.method(handle.token))
                .is_ok_and(|def| {
                    def.owner == ty.token
                        && def.token == token + i as u32
                        && mono6::matches_call(def, params, &ret)
                })
    }) {
        return;
    }

    for &(name, field, setter) in OPS {
        let (e, ty) = (e.clone(), ty.clone());
        let names: &[&str] = if setter {
            &["System.IntPtr", "System.Boolean"]
        } else {
            &["System.IntPtr"]
        };
        vm.bind(MethodKey::new(OWNER, name, names, true), move |vm, a| {
            let Some((raw, tail)) = a.split_first() else {
                return Err(host("SpriteRenderer flip requires an owner cookie"));
            };
            let object = mono6::component_receiver(&e, vm, &ty, CLASS, raw)?;
            let id = e.world()?.id(&object)?;
            match (setter, tail) {
                (false, []) => Ok(Some(Value::I32(props::with_fields(&e, id, |f, _| {
                    i32::from(f.bool(field).unwrap_or(false))
                })?))),
                (true, [Value::I32(value)]) => {
                    let flip = *value != 0;
                    props::update_fields(&e, id, |f| {
                        if f.bool(field).unwrap_or(false) != flip {
                            props::set_field(f, field, Field::Bool(flip));
                        }
                    })?;
                    Ok(None)
                }
                _ => Err(host("wrong SpriteRenderer flip ABI")),
            }
        });
    }
}
