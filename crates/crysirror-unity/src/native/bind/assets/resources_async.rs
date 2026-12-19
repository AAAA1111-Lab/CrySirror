// SPDX-License-Identifier: MPL-2.0
//! Exact modern Resources.LoadAsync TextAsset preload scope. A request keeps
//! only a serialized source until a subsequent active PlayerLoop iteration.
//! ResourceRequest.asset itself retains its original synchronous managed body.
use super::{
    Engine, Operation, R, Runtime, Shared, TypeHandle, Value, host,
    resources_mono::{MAX_TEXT_BYTES, TEXT_CLASS, catalogue_source, load_text},
    type_arg,
};
use crate::native::{
    anyhow_err,
    assets::Source,
    bind::{managed_utf16, props::mono6::matches_call},
};
use crysirror_dotnet::clr::{
    metadata::{MethodDef, TypeSig},
    runtime::MethodKey,
};

const RES: &str = "UnityEngine.ResourcesAPIInternal";
const RR: &str = "UnityEngine.ResourceRequest";
const OP: &str = "UnityEngine.AsyncOperation";
const IMPORT: &str = "LoadAsyncInternal_Injected";

/// One engine-local pending ResourceRequest; this owns no foreign pointer.
#[derive(Clone)]
pub(crate) struct ResourceLoad {
    pub(crate) request: TypeHandle,
    pub(crate) created_frame: i32,
    text: TypeHandle,
    source: Option<Source>,
}

fn call(m: &MethodDef, target: u32, op: u8) -> bool {
    m.body.as_ref().is_some_and(|b| {
        b.code
            .windows(5)
            .any(|w| w[0] == op && w[1..] == target.to_le_bytes())
    })
}

pub(super) fn install(vm: &mut Runtime, e: &Shared, a: usize, text: TypeHandle, span: TypeHandle) {
    let [import, managed, ctor, marshal] = match e.unity_version.as_str() {
        "2023.2.22f1" => [0x0600_1d90, 0x0600_1d8b, 0x0600_1d85, 0x0600_1d86],
        "6000.0.85f2" => [0x0600_1ede, 0x0600_1ed9, 0x0600_1ed3, 0x0600_1ed4],
        "6000.7.0f1" => [0x0600_2178, 0x0600_2173, 0x0600_216d, 0x0600_216e],
        _ => return,
    };
    let Ok(resource) = vm.find_type(a, RES) else {
        return;
    };
    let Ok(request) = vm.find_type(a, RR) else {
        return;
    };
    let Ok(op_ctor) = vm.find_method(a, OP, ".ctor", 1) else {
        return;
    };
    // The shared AsyncOperation receiver validates the exact claimed class.
    // Only register the new leaf if that owned pending->claimed route exists.
    if !vm.has_any_binding(OP, "InternalSetManagedObject", 2, true)
        || !vm.has_any_binding(OP, "get_isDone_Injected", 1, true)
        || vm.has_any_binding(RES, IMPORT, 2, true)
    {
        return;
    }
    let Ok(asm) = vm.assembly(a) else {
        return;
    };
    let Ok(native) = asm.method(import) else {
        return;
    };
    let Ok(wrapper) = asm.method(managed) else {
        return;
    };
    let Ok(ctor_code) = asm.method(ctor) else {
        return;
    };
    let Ok(marshal_code) = asm.method(marshal) else {
        return;
    };
    let [span_sig, ty] = native.signature.params.as_slice() else {
        return;
    };
    if native.owner != resource.token
        || native.flags & 7 != 1
        || native.name != IMPORT
        || wrapper.owner != resource.token
        || wrapper.name != "LoadAsyncInternal"
        || ctor_code.owner != request.token
        || ctor_code.name != ".ctor"
        || ctor_code.signature.params != [TypeSig::I]
        || marshal_code.name != "ConvertToManaged"
        || marshal_code.signature.params != [TypeSig::I]
        || marshal_code.signature.return_type != TypeSig::Class(request.token)
        || !matches_call(native, &[span_sig.clone(), ty.clone()], &TypeSig::I)
        || !call(wrapper, import, 0x28)
        || !call(wrapper, marshal, 0x28)
        || !call(marshal_code, ctor, 0x73)
        || !call(ctor_code, op_ctor.token, 0x28)
    {
        return;
    }
    let (span_sig, ty) = (span_sig.clone(), ty.clone());
    if vm.signature_type(a, &ty, &[], &[]).ok().as_ref() != Some(&vm.builtin("System.Type")) {
        return;
    }
    let Some((_, candidate)) = managed_utf16::parameter(vm, a, &span_sig) else {
        return;
    };
    if candidate != span {
        return;
    }
    let e = e.clone();
    vm.bind(
        MethodKey::new(
            RES,
            IMPORT,
            &["UnityEngine.Bindings.ManagedSpanWrapper&", "System.Type"],
            true,
        ),
        move |vm, args| {
            let [arg, typ] = args else {
                return Err(host("expected exact Resources.LoadAsync ABI"));
            };
            // The native operation reads the path; the original public CIL
            // retains the Type and uses it for ResourceRequest.GetResult.
            let _ = type_arg(vm, typ)?;
            let path = managed_utf16::read(vm, arg, &span, 32_768)?;
            let source = match path {
                Some(path) => catalogue_source(&e, &path)?,
                None => None,
            };
            if let Some(src) = source {
                let f = e.files()?;
                let info = f.info(src).map_err(anyhow_err)?;
                if info.class_id != TEXT_CLASS || info.size as usize > MAX_TEXT_BYTES {
                    return Err(host("asynchronous resource class/layout is not verified"));
                }
            }
            let created_frame = e.clock()?.frame;
            let mut t = e.ops.lock().map_err(|_| host("resource operation table"))?;
            if t.0
                .values()
                .filter(|op| op.resource_async.is_some() && !op.done)
                .take(4096)
                .count()
                >= 4096
            {
                return Err(host("too many queued resource operations"));
            }
            let id =
                t.1.checked_add(1)
                    .ok_or_else(|| host("operation id exhausted"))?;
            t.0.try_reserve(1)
                .map_err(|_| host("resource operation table exhausted"))?;
            t.1 = id;
            t.0.insert(
                id,
                Operation {
                    owner_heap: vm.heap.id(),
                    native_pending: true,
                    allow_activation: true,
                    deferred: true,
                    resource_async: Some(ResourceLoad {
                        request: request.clone(),
                        text: text.clone(),
                        source,
                        created_frame,
                    }),
                    ..Operation::default()
                },
            );
            Ok(Some(Value::NativeInt(id)))
        },
    );
}

pub(in crate::native) fn discard_unclaimed(e: &Engine, id: isize) -> R<bool> {
    let mut t = e.ops.lock().map_err(|_| host("resource operation table"))?;
    let orphan = t.0.get(&id).is_some_and(|op| {
        op.resource_async.is_some() && (op.native_pending || op.native_owner.is_none())
    });
    if orphan {
        t.0.remove(&id);
    }
    Ok(orphan)
}

/// A synchronous public scene request is a barrier in the shared preload
/// queue. Only operations from the scoped TextAsset lane, from a previous
/// active frame and earlier than this scene's operation id, can be drained.
/// Operations enqueued by a completion callback never enter this snapshot.
pub(in crate::native) fn complete_before_scene(
    e: &Engine,
    vm: &mut Runtime,
    boundary: isize,
) -> R<()> {
    if !matches!(
        e.unity_version.as_str(),
        "2023.2.22f1" | "6000.0.85f2" | "6000.7.0f1"
    ) {
        return Ok(());
    }
    let frame = e.clock()?.frame;
    let eligible = |o: &Operation| {
        o.deferred
            && !o.done
            && o.resource_async
                .as_ref()
                .is_some_and(|r| r.created_frame != frame)
    };
    let mut ids = {
        let t = e.ops.lock().map_err(|_| host("resource operation table"))?;
        t.0.iter()
            .filter_map(|(&id, o)| (id < boundary && eligible(o)).then_some(id))
            .collect::<Vec<_>>()
    };
    ids.sort_unstable();
    for id in ids {
        if discard_unclaimed(e, id)? {
            continue;
        }
        let ready = {
            let mut t = e.ops.lock().map_err(|_| host("resource operation table"))?;
            if let Some(o) = t.0.get_mut(&id)
                && eligible(o)
            {
                o.deferred = false;
                true
            } else {
                false
            }
        };
        if ready {
            e.complete_op(vm, id)?;
        }
    }
    Ok(())
}

pub(in crate::native) fn publish(e: &Engine, vm: &mut Runtime, id: isize) -> R<()> {
    let pending = e.with_op(id, |o| {
        let Some(p) = &o.resource_async else {
            return Ok(None);
        };
        if o.done {
            return Ok(None);
        }
        if o.owner_heap != vm.heap.id()
            || o.native_pending
            || o.native_owner.is_none()
            || o.wrapper.is_none()
        {
            return Err(host("asynchronous TextAsset request has no current owner"));
        }
        Ok(p.source.map(|src| (src, p.text.clone())))
    })??;
    let Some((src, text)) = pending else {
        return Ok(());
    };
    // The actual serialised source is published now, before the original
    // completion event. Do not hold an extra asset root on the request:
    // original ResourceRequest.asset consumes Resources.Load on each read.
    if let Some(id) = load_text(e, vm, src, &text)? {
        e.bundles()?.resource_text_owners.insert(src, id);
    }
    Ok(())
}

/// Cancel scoped in-flight requests, release scoped operation roots, and
/// clear still-live managed handles at committed quit, after script teardown.
pub(in crate::native) fn retire(e: &Engine, vm: &mut Runtime) -> R<()> {
    let mut t = e.ops.lock().map_err(|_| host("resource operation table"))?;
    let ids =
        t.0.iter()
            .filter_map(|(&id, op)| {
                (op.owner_heap == vm.heap.id() && op.resource_async.is_some()).then_some(id)
            })
            .collect::<Vec<_>>();
    for id in ids {
        let Some(op) = t.0.remove(&id) else { continue };
        let wrapper = op.wrapper.as_ref().map(|r| r.object()).or(op.native_owner);
        if let Some(w) = wrapper
            && vm.get_field(w, "m_Ptr").ok() == Some(Value::NativeInt(id))
        {
            vm.set_field(w, "m_Ptr", Value::NativeInt(0))?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "resources_async_tests.rs"]
mod tests;
