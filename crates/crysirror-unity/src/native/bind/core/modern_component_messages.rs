// SPDX-License-Identifier: MPL-2.0
//! Non-development Linux Mono SendMessage family. All work remains on
//! same-domain, live scene-owned MonoBehaviour wrappers.
use super::{modern_component_refs::live_component, modern_gameobject_activation::game_object};
use crate::native::{
    Engine, R, Shared,
    bind::{
        managed_utf16,
        props::mono6::{matches_call, verified_linux_core},
    },
    host, lifecycle, loader,
    world::Kind,
};
use crysirror_dotnet::clr::{
    MethodHandle, Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey,
    value::ManagedByRef,
};
use std::{cell::Cell, collections::HashSet, marker::PhantomData, rc::Rc};

const GO: &str = "UnityEngine.GameObject";
const COMPONENT: &str = "UnityEngine.Component";
const MONO: &str = "UnityEngine.MonoBehaviour";
const SPAN: &str = "UnityEngine.Bindings.ManagedSpanWrapper&";
const OPTIONS: &str = "UnityEngine.SendMessageOptions";
const SCRIPTING_607: u128 = 0x1bb006f45e425f8a4c5c41c79045a295;
const LEAVES: [&str; 3] = [
    "SendMessageUpwards_Injected",
    "SendMessage_Injected",
    "BroadcastMessage_Injected",
];
const PUBLIC: [&str; 3] = ["SendMessageUpwards", "SendMessage", "BroadcastMessage"];

#[derive(Clone, Copy, Eq, PartialEq)]
enum Walk {
    Up,
    Local,
    Down,
}

fn profile(version: &str) -> Option<[u32; 6]> {
    Some(match version {
        "2023.2.22f1" => [
            0x06001f98, 0x06001f99, 0x06001f9a, 0x06001efc, 0x06001efd, 0x06001efe,
        ],
        "6000.0.85f2" => [
            0x06002134, 0x06002135, 0x06002136, 0x0600208e, 0x0600208f, 0x06002090,
        ],
        "6000.7.0f1" => [
            0x06002432, 0x06002433, 0x06002434, 0x06002345, 0x06002346, 0x06002347,
        ],
        _ => return None,
    })
}

thread_local! {
    // Never dereferenced. Only the same engine on the invoking thread
    // sees the currently active loader callback diagnostic context.
    static PHASE: Cell<(*const Engine, bool)> = const { Cell::new((std::ptr::null(), false)) };
}
pub(in crate::native) struct Phase<'e> {
    previous: (*const Engine, bool),
    _engine: PhantomData<&'e Engine>,
    _thread: PhantomData<Rc<()>>,
}
impl Drop for Phase<'_> {
    fn drop(&mut self) {
        PHASE.with(|p| p.set(self.previous));
    }
}
pub(in crate::native) fn callback_phase<'e>(e: &'e Engine, name: &str) -> Option<Phase<'e>> {
    (e.build_target == Some(24) && profile(&e.unity_version).is_some()).then(|| Phase {
        previous: PHASE.with(|p| {
            p.replace((
                std::ptr::from_ref(e),
                matches!(name, "Awake" | "OnValidate" | "CheckConsistency"),
            ))
        }),
        _engine: PhantomData,
        _thread: PhantomData,
    })
}

fn on_loader_callback(e: &Engine) -> bool {
    PHASE.with(|p| {
        let (current, in_loader) = p.get();
        in_loader && std::ptr::eq(current, e)
    })
}

fn mounted(e: &Engine) -> bool {
    let Some(i) = e.bundles().ok().and_then(|b| b.resource_file) else {
        return false;
    };
    e.files()
        .ok()
        .and_then(|f| f.files.get(i).map(|m| m.file.platform))
        == Some(24)
}

// The Mono method lookup searches declarations first and bases second.
// It uses -1 for parameter count; available payload is not an overload key.
fn select(
    vm: &mut Runtime,
    ty: &TypeHandle,
    mono: &TypeHandle,
    name: &str,
) -> R<Option<(MethodHandle, Vec<TypeSig>)>> {
    let mut ty = ty.clone();
    let mut seen = HashSet::new();
    while ty != *mono && !ty.is_builtin() && seen.insert(ty.clone()) {
        let a = vm.assembly(ty.assembly)?;
        let d = a.type_def(ty.token)?;
        for &token in &d.methods {
            let m = a.method(token)?;
            if m.name == name
                && m.signature.has_this
                && m.signature.generic_arity == 0
                && m.body.is_some()
                && m.flags & (0x0400 | 0x2000 | 0x0800) == 0 // abstract, P/Invoke, constructor/property
                && m.impl_flags & 0x1007 == 0
            // managed IL, not native/internalcall
            {
                let mut h = MethodHandle::new(ty.assembly, m.token);
                h.type_args = ty.generic_args.clone();
                return Ok(Some((h, m.signature.params.clone())));
            }
        }
        let Some(base) = d.extends else { break };
        ty = vm.resolve_type(ty.assembly, base, &ty.generic_args, &[])?;
    }
    Ok(None)
}

fn arg_for(
    vm: &mut Runtime,
    method: &MethodHandle,
    params: &[TypeSig],
    payload: &Value,
) -> R<Option<Value>> {
    let [sig] = params else { return Ok(None) };
    match sig {
        TypeSig::ByRef(_)
        | TypeSig::Ptr(_)
        | TypeSig::FnPtr(_)
        | TypeSig::TypedByRef
        | TypeSig::I
        | TypeSig::U => return Ok(None),
        _ => (),
    };
    let Value::Object(o) = payload else {
        return Ok(None);
    };
    let actual = vm.runtime_type(payload)?;
    let expected = vm.signature_type(method.assembly, sig, &method.type_args, &[])?;
    if !vm.type_assignable(&actual, &expected)? {
        return Ok(None);
    }
    let value = matches!(
        sig,
        TypeSig::Bool
            | TypeSig::Char
            | TypeSig::I1
            | TypeSig::U1
            | TypeSig::I2
            | TypeSig::U2
            | TypeSig::I4
            | TypeSig::U4
            | TypeSig::I8
            | TypeSig::U8
            | TypeSig::R4
            | TypeSig::R8
            | TypeSig::ValueType(_)
            | TypeSig::GenericInst {
                is_value_type: true,
                ..
            }
    );
    if value {
        if actual != expected {
            return Ok(None);
        }
        Ok(Some(vm.read_byref(&ManagedByRef::Boxed(*o))?))
    } else {
        Ok(Some(payload.clone()))
    }
}

fn send_local(
    e: &Engine,
    vm: &mut Runtime,
    go: i32,
    mono: &TypeHandle,
    name: &str,
    payload: &Value,
) -> R<()> {
    {
        let w = e.world()?;
        if !w.active_in_hierarchy(go) || w.go(go)?.scene == loader::ASSET_SCENE {
            return Ok(());
        }
        if on_loader_callback(e) {
            let object = super::object_name(&w, go)?;
            // Exact shipping body logs, then still scans active receivers.
            e.warn(format!("SendMessage cannot be called during Awake, CheckConsistency, or OnValidate. ({object}: {name})"));
        }
    }
    let mut index = 0;
    loop {
        let target = {
            let w = e.world()?;
            let Some(&id) = w.go(go).ok().and_then(|g| g.components.get(index)) else {
                break;
            };
            w.obj(id).ok().and_then(|o| match &o.kind {
                Kind::Script(s) if s.go == Some(go) => Some((o.wrapper.object(), o.ty.clone())),
                _ => None,
            })
        };
        index += 1;
        let Some((o, ty)) = target else { continue };
        if !vm.type_assignable(&ty, mono)? {
            continue;
        }
        let Some((method, params)) = select(vm, &ty, mono, name)? else {
            continue;
        };
        let receiver = Value::Object(o);
        let args = if params.is_empty() {
            vec![receiver]
        } else if let Some(arg) = arg_for(vm, &method, &params, payload)? {
            vec![receiver, arg]
        } else {
            let count = params.len();
            if payload.is_null() {
                e.warn(format!(
                    "Calling function {name} with no parameters but the function requires {count}."
                ));
            } else if count != 1 {
                e.warn(format!(
                    "Calling function {name} with 1 parameter but the function requires {count}."
                ));
            } else {
                e.warn(format!("Unsupported SendMessage parameter type for {name}"));
            }
            continue;
        };
        let _receiver = vm.root(o)?;
        lifecycle::guarded(e, vm, name, |vm| vm.invoke(method, &args))?;
        // Stock re-reads the local vector length on each callback return.
        // Do not hold a World lock across VM work or refer to a retired owner.
    }
    Ok(())
}

fn dispatch(
    e: &Engine,
    vm: &mut Runtime,
    go: i32,
    mono: &TypeHandle,
    name: &str,
    payload: &Value,
    mode: Walk,
) -> R<()> {
    if name.is_empty() || name.starts_with('.') {
        return Ok(());
    }
    let _payload = match payload {
        Value::Null => None,
        Value::Object(o) => Some(vm.root(*o)?),
        _ => return Err(host("expected a managed SendMessage object payload")),
    };
    if mode == Walk::Local {
        return send_local(e, vm, go, mono, name, payload);
    }
    let mut pending = vec![go];
    let mut visited = HashSet::new();
    while let Some(go) = pending.pop() {
        if !visited.insert(go) {
            continue;
        }
        send_local(e, vm, go, mono, name, payload)?;
        let w = e.world()?;
        let Ok(t) = w.transform_of(go).and_then(|t| w.tr(t)) else {
            continue;
        };
        if mode == Walk::Up {
            pending.extend(t.parent.and_then(|p| w.tr(p).ok()).map(|p| p.go));
        } else {
            pending.extend(
                t.children
                    .iter()
                    .rev()
                    .filter_map(|id| w.tr(*id).ok().map(|t| t.go)),
            );
        }
    }
    Ok(())
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) -> bool {
    let Some(tokens) = profile(&e.unity_version) else {
        return false;
    };
    if !mounted(e) {
        return false;
    }
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    }) else {
        return false;
    };
    let (Ok(go), Ok(component), Ok(mono), Ok(options)) = (
        vm.find_type(asm, GO),
        vm.find_type(asm, COMPONENT),
        vm.find_type(asm, MONO),
        vm.find_type(asm, OPTIONS),
    ) else {
        return false;
    };

    let public_parameters = [
        vm.builtin("System.String"),
        vm.builtin("System.Object"),
        options.clone(),
    ];
    let mut routes = Vec::new();
    for (i, token) in tokens.into_iter().enumerate() {
        let (owner, is_component, t) = if i >= 3 {
            (COMPONENT, true, &component)
        } else {
            (GO, false, &go)
        };
        let n = LEAVES[i % 3];
        let Ok(def) = vm.assembly(asm).and_then(|a| a.method(token)).cloned() else {
            return false;
        };
        if def.owner != t.token || def.name != n || vm.has_any_binding(owner, n, 4, true) {
            return false;
        }
        let Some(byref) = def.signature.params.get(1) else {
            return false;
        };
        let Some((sig, span)) = managed_utf16::parameter(vm, asm, byref) else {
            return false;
        };
        let span_ok = if e.unity_version == "6000.7.0f1" {
            vm.assembly(span.assembly).is_ok_and(|a| {
                a.name == "UnityEngine.ScriptingModule"
                    && u128::from_le_bytes(a.module_version_id) == SCRIPTING_607
            })
        } else {
            span.assembly == asm
        };
        if !span_ok
            || !matches_call(
                &def,
                &[
                    TypeSig::I,
                    sig,
                    TypeSig::Object,
                    TypeSig::ValueType(options.token),
                ],
                &TypeSig::Void,
            )
        {
            return false;
        }
        let Ok(wrapper) = vm.find_method_by_signature(t, PUBLIC[i % 3], &public_parameters) else {
            return false;
        };
        let Ok(caller) = vm.assembly(asm).and_then(|a| a.method(wrapper.token)) else {
            return false;
        };
        if !caller
            .body
            .as_ref()
            .and_then(|b| b.code.get(0x3e..0x43))
            .is_some_and(|b| b[0] == 0x28 && b[1..] == token.to_le_bytes())
        {
            return false;
        }
        routes.push((
            owner,
            is_component,
            n,
            span,
            [Walk::Up, Walk::Local, Walk::Down][i % 3],
        ));
    }
    for (owner, is_component, n, span, walk) in routes {
        let (e, go, component, mono) = (e.clone(), go.clone(), component.clone(), mono.clone());
        vm.bind(
            MethodKey::new(
                owner,
                n,
                &["System.IntPtr", SPAN, "System.Object", OPTIONS],
                true,
            ),
            move |vm, a| {
                // All three matching non-development registrars ignore the last
                // argument after the managed ABI (including at 2023.2 helper entry).
                let [receiver, name, payload, Value::I32(_)] = a else {
                    return Err(host("unexpected modern SendMessage ABI"));
                };
                let go = if is_component {
                    live_component(&e, vm, &component, receiver)?.1
                } else {
                    game_object(&e, vm, &go, receiver)?
                };
                if let Some(name) = managed_utf16::read(vm, name, &span, 32_768)? {
                    dispatch(
                        &e,
                        vm,
                        go,
                        &mono,
                        name.split('\0').next().unwrap_or_default(),
                        payload,
                        walk,
                    )?;
                }
                Ok(None)
            },
        );
    }
    true
}

#[cfg(test)]
#[path = "modern_component_messages_tests.rs"]
mod tests;
