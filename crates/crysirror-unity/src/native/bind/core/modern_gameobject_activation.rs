// SPDX-License-Identifier: MPL-2.0
//! Exact recent Mono GameObject activation routes. The obsolete active
//! getter reads hierarchy activation, not the object's local active bit.
use super::{Kind, set_active};
use crate::native::{
    Engine, R, Shared,
    bind::props::mono6::{matches_call, verified_linux_core},
    host,
    math::boolean,
    world::{self, CLASS_GAME_OBJECT},
};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};

const OWNER: &str = "UnityEngine.GameObject";

#[derive(Clone, Copy)]
enum Action {
    Set,
    Local,
    Hierarchy,
}

pub(in crate::native::bind) fn game_object(
    e: &Engine,
    vm: &mut Runtime,
    ty: &TypeHandle,
    input: &Value,
) -> R<i32> {
    let Value::NativeInt(raw) = input else {
        return Err(host("GameObject activation requires an IntPtr receiver"));
    };
    if *raw == 0 {
        return Err(world::null_reference());
    }
    let id = i32::try_from(*raw).map_err(|_| world::destroyed())?;
    let object = {
        let w = e.world()?;
        let o = w.obj(id)?;
        if o.class != CLASS_GAME_OBJECT || &o.ty != ty || !matches!(o.kind, Kind::GameObject(_)) {
            return Err(world::destroyed());
        }
        let object = Value::Object(o.wrapper.object());
        if w.try_id(&object) != Some(id) {
            return Err(world::destroyed());
        }
        object
    };
    if vm.runtime_type(&object)? != *ty
        || vm.get_field(object.as_object()?, "m_CachedPtr")? != *input
    {
        return Err(world::destroyed());
    }
    Ok(id)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let Ok(ty) = vm.find_type(asm, OWNER) else {
        return;
    };
    for (name, action) in [
        ("SetActive_Injected", Action::Set),
        ("set_active_Injected", Action::Set),
        ("get_activeSelf_Injected", Action::Local),
        ("get_activeInHierarchy_Injected", Action::Hierarchy),
        ("get_active_Injected", Action::Hierarchy),
    ] {
        let (types, names, ret): (&[TypeSig], &[&str], TypeSig) = if matches!(action, Action::Set) {
            (
                &[TypeSig::I, TypeSig::Bool],
                &["System.IntPtr", "System.Boolean"],
                TypeSig::Void,
            )
        } else {
            (&[TypeSig::I], &["System.IntPtr"], TypeSig::Bool)
        };
        let Ok(method) = vm.find_method(asm, OWNER, name, types.len()) else {
            continue;
        };
        let Ok(def) = vm.assembly(asm).and_then(|a| a.method(method.token)) else {
            continue;
        };
        if !matches_call(def, types, &ret) || vm.has_any_binding(OWNER, name, types.len(), true) {
            continue;
        }
        let (e, ty) = (e.clone(), ty.clone());
        vm.bind(
            MethodKey::new(OWNER, name, names, true),
            move |vm, args| match (action, args) {
                (Action::Set, [raw, Value::I32(value)]) => {
                    let go = game_object(&e, vm, &ty, raw)?;
                    set_active(&e, vm, go, *value != 0)?;
                    Ok(None)
                }
                (Action::Local, [raw]) => {
                    let go = game_object(&e, vm, &ty, raw)?;
                    Ok(boolean(e.world()?.go(go)?.active_self))
                }
                (Action::Hierarchy, [raw]) => {
                    let go = game_object(&e, vm, &ty, raw)?;
                    Ok(boolean(e.world()?.active_in_hierarchy(go)))
                }
                _ => Err(host("unexpected GameObject activation ABI")),
            },
        );
    }
}

#[cfg(test)]
#[path = "modern_gameobject_activation_tests.rs"]
mod tests;
