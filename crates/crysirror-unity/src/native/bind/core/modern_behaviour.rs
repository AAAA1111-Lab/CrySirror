// SPDX-License-Identifier: MPL-2.0
//! The modern Behaviour entrypoints use a native receiver, preserving
//! the original enabled flag and real activation/callback state.
use super::{Kind, set_behaviour_enabled};
use crate::native::{
    Engine, R, Shared,
    bind::props::mono6::{matches_call, verified_linux_core},
    host,
    math::boolean,
    world,
};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};

const TYPE: &str = "UnityEngine.Behaviour";

fn live_behaviour(e: &Engine, vm: &mut Runtime, base: &TypeHandle, arg: &Value) -> R<i32> {
    let Value::NativeInt(raw) = arg else {
        return Err(host("Behaviour requires an IntPtr receiver"));
    };
    if *raw == 0 {
        return Err(world::null_reference());
    }
    let id = i32::try_from(*raw).map_err(|_| world::destroyed())?;
    let (value, ty) = {
        let w = e.world()?;
        let o = w.obj(id)?;
        let object = Value::Object(o.wrapper.object());
        if !matches!(&o.kind, Kind::Script(_) | Kind::Component(_)) || w.try_id(&object) != Some(id)
        {
            return Err(world::destroyed());
        }
        (object, o.ty.clone())
    };
    if vm.runtime_type(&value)? != ty
        || !vm.type_assignable(&ty, base)?
        || vm.get_field(value.as_object()?, "m_CachedPtr")? != *arg
    {
        return Err(world::destroyed());
    }
    Ok(id)
}

fn state(e: &Engine, id: i32, active: bool) -> R<bool> {
    let w = e.world()?;
    match &w.obj(id)?.kind {
        Kind::Script(s) => Ok(s.enabled
            && (!active || (s.enable_called && s.go.is_some_and(|g| w.active_in_hierarchy(g))))),
        Kind::Component(c) => Ok(c.enabled && (!active || w.active_in_hierarchy(c.go))),
        _ => Err(world::destroyed()),
    }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let Ok(ty) = vm.find_type(asm, TYPE) else {
        return;
    };
    for (name, setter, active) in [
        ("get_enabled_Injected", false, false),
        ("set_enabled_Injected", true, false),
        ("get_isActiveAndEnabled_Injected", false, true),
    ] {
        let sig: &[TypeSig] = if setter {
            &[TypeSig::I, TypeSig::Bool]
        } else {
            &[TypeSig::I]
        };
        let names: &[&str] = if setter {
            &["System.IntPtr", "System.Boolean"]
        } else {
            &["System.IntPtr"]
        };
        let ret = if setter { TypeSig::Void } else { TypeSig::Bool };
        let Ok(method) = vm.find_method(asm, TYPE, name, sig.len()) else {
            continue;
        };
        let Ok(def) = vm.assembly(asm).and_then(|a| a.method(method.token)) else {
            continue;
        };
        if !matches_call(def, sig, &ret) || vm.has_any_binding(TYPE, name, sig.len(), true) {
            continue;
        }
        let (e, ty) = (e.clone(), ty.clone());
        vm.bind(
            MethodKey::new(TYPE, name, names, true),
            move |vm, args| match args {
                [raw, Value::I32(enabled)] if setter => {
                    let id = live_behaviour(&e, vm, &ty, raw)?;
                    set_behaviour_enabled(&e, vm, id, *enabled != 0, true)?;
                    Ok(None)
                }
                [raw] if !setter => {
                    let id = live_behaviour(&e, vm, &ty, raw)?;
                    Ok(boolean(state(&e, id, active)?))
                }
                _ => Err(host("unexpected original Behaviour calling shape")),
            },
        );
    }
}

#[cfg(test)]
#[path = "modern_behaviour_tests.rs"]
mod tests;
