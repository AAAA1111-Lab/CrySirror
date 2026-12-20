// SPDX-License-Identifier: MPL-2.0
//! Exact immediate scene-object teardown for three original Linux Players.
//! The ordinary Update callback is the only accepted positive phase.
use super::{modern_object_destroy, set_active};
use crate::native::{
    Engine, R, Shared, bind::props::mono6::matches_call, host, lifecycle, world::Kind,
};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};
use std::{cell::Cell, marker::PhantomData, rc::Rc};

const OWNER: &str = "UnityEngine.Object";
const PUBLIC: &str = "DestroyImmediate";
const BIND: &str = "DestroyImmediate_Injected";
const DUPLICATE: &str = "Destroying object multiple times. Don't use DestroyImmediate on the same object in OnDisable or OnDestroy.";
const CONTEXT: &str =
    "Object.DestroyImmediate is not enabled outside the verified Player Update callback";

thread_local! {
    // This opaque identity is never dereferenced. A lease belongs to one
    // Engine on its calling thread and is restored on errors and nested calls.
    static UPDATE_ENGINE: Cell<*const Engine> = const { Cell::new(std::ptr::null()) };
}

pub(in crate::native) struct UpdateLease<'e> {
    previous: *const Engine,
    _engine: PhantomData<&'e Engine>,
    _not_send: PhantomData<Rc<()>>,
}

impl Drop for UpdateLease<'_> {
    fn drop(&mut self) {
        UPDATE_ENGINE.with(|scope| scope.set(self.previous));
    }
}

fn replace_scope(_e: &Engine, visible: *const Engine) -> UpdateLease<'_> {
    UpdateLease {
        previous: UPDATE_ENGINE.with(|scope| scope.replace(visible)),
        _engine: PhantomData,
        _not_send: PhantomData,
    }
}

pub(in crate::native) fn update_scope<'e>(e: &'e Engine, name: &str) -> Option<UpdateLease<'e>> {
    (name == "Update" && modern_object_destroy::profile(&e.unity_version).is_some())
        .then(|| replace_scope(e, std::ptr::from_ref(e)))
}

fn in_update(e: &Engine) -> bool {
    UPDATE_ENGINE.with(|scope| std::ptr::eq(scope.get(), e))
}

pub(in crate::native) fn callback_scope<'e>(e: &'e Engine, name: &str) -> Option<UpdateLease<'e>> {
    // A guest can synchronously activate/disable other components while
    // updating. Those nested callbacks must not inherit Update permission.
    let active = UPDATE_ENGINE.with(|scope| !scope.get().is_null());
    (active && (name != "Update" || !in_update(e))).then(|| replace_scope(e, std::ptr::null()))
}

fn installed(vm: &Runtime, e: &Engine) -> Option<(usize, u32, u32)> {
    let (assembly, profile) = modern_object_destroy::installed(vm, e)?;
    let a = vm.assembly(assembly).ok()?;
    let n = profile.method + 1;
    let p = profile.body + 2;
    let native = a.method(n).ok()?;
    let public = a.method(p).ok()?;
    let obj = vm.find_type(assembly, OWNER).ok()?;
    let body = public.body.as_ref()?.code.as_slice();
    if obj.assembly != assembly
        || native.owner != obj.token
        || public.owner != obj.token
        || native.name != BIND
        || public.name != PUBLIC
        || native.flags & 7 != 1
        || public.flags & 0x17 != 0x16
        || !matches_call(native, &[TypeSig::I, TypeSig::Bool], &TypeSig::Void)
        || public.signature.has_this
        || public.signature.generic_arity != 0
        || public.signature.params != [TypeSig::Class(obj.token), TypeSig::Bool]
        || public.signature.return_type != TypeSig::Void
        || body.len() != 13
        || body[..2] != [0x02, 0x28]
        || body[2..6] != profile.marshal.to_le_bytes()
        || body[6..8] != [0x03, 0x28]
        || body[8..12] != n.to_le_bytes()
        || body[12] != 0x2a
    {
        return None;
    }
    Some((assembly, p, n))
}

fn run(e: &Engine, vm: &mut Runtime, a: &[Value]) -> R<Option<Value>> {
    let [input @ Value::NativeInt(wire), Value::I32(allow)] = a else {
        return Err(host(
            "Object.DestroyImmediate requires original IntPtr, Boolean ABI",
        ));
    };
    if !matches!(allow, 0 | 1) {
        return Err(host("Object.DestroyImmediate requires a managed Boolean"));
    }
    if *wire == 0 {
        return Ok(None);
    }

    // The three shipping Linux Players force false at the destruction
    // helper. No flags alter the adapter's exact scene-only ownership gate.
    let (id, is_gameobject) = modern_object_destroy::live_scene_target(e, vm, input, *wire)?;
    let repeated_component = matches!(&e.world()?.obj(id)?.kind, Kind::Script(s) if s.destroying);
    if repeated_component {
        e.warn(DUPLICATE);
        return Ok(None);
    }
    if !in_update(e) {
        return Err(host(CONTEXT));
    }

    // A direct request is synchronous. In the GameObject branch original
    // SetActive's low-level deactivation routine runs before native removal.
    // Do not allow another immediate teardown to inherit this scope.
    let _teardown = replace_scope(e, std::ptr::null());
    if is_gameobject && !super::modern_destruction607::active(vm, e) {
        set_active(e, vm, id, false)?;
    }
    lifecycle::destroy_explicit(e, vm, id)?;
    Ok(None)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) -> bool {
    if installed(vm, e).is_none() || vm.has_any_binding(OWNER, BIND, 2, true) {
        return false;
    }
    let e = e.clone();
    vm.bind(
        MethodKey::new(OWNER, BIND, &["System.IntPtr", "System.Boolean"], true),
        move |vm, args| run(&e, vm, args),
    );
    true
}

#[cfg(test)]
#[path = "modern_object_immediate_tests.rs"]
mod tests;
