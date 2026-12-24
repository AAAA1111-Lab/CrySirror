// SPDX-License-Identifier: MPL-2.0
//! Unity 2023.1 and later generate a managed body for each former extern
//! method. That body turns objects, strings and arrays into pointers and
//! spans and calls a static `<name>_Injected` InternalCall. Shared handlers
//! implement the operation on managed arguments, which are exactly the
//! arguments of that generated method, so they are bound there.
//!
//! InternalCalls with their own binding for the pointer convention keep the
//! original body. That is only known once every subsystem is installed, so
//! registrations are collected first and bound by `finish`.
use super::{Engine, R, Runtime, Shared, Value, early_wrappers};
use crysirror_dotnet::clr::{
    TypeHandle,
    metadata::{Assembly, MethodDef, TypeSig},
};
use std::collections::BTreeMap;
use std::sync::Arc;

type Handler = Arc<dyn Fn(&Engine, &mut Runtime, &[Value]) -> R<Option<Value>> + Send + Sync>;

struct Pending {
    owner: String,
    name: String,
    arity: usize,
    is_static: bool,
    icall: (String, usize),
    out: Option<TypeHandle>,
    f: Handler,
}

/// `None` once `finish` ran: later registrations bind at once.
pub(crate) struct Plans(Option<BTreeMap<(String, String, usize, bool), Pending>>);

impl Default for Plans {
    fn default() -> Self {
        Self(Some(BTreeMap::new()))
    }
}

/// The leading number of a Unity version: 1–5, 2017–2023, 6000.
pub(crate) fn release(version: &str) -> u32 {
    version.split('.').next().and_then(|v| v.parse().ok()).unwrap_or(0)
}

pub(super) fn applies(version: &str) -> bool {
    release(version) >= 2023
}

/// The InternalCall behind a generated method.
pub(super) fn injected<'a>(asm: &'a Assembly, methods: &[u32], wrapper: &MethodDef) -> Option<&'a MethodDef> {
    let body = wrapper.body.as_ref()?;
    methods.iter().filter_map(|t| asm.method(*t).ok()).find(|m| {
        m.name.strip_suffix("_Injected") == Some(wrapper.name.as_str())
            && m.body.is_none()
            && m.flags & 0x0410 == 0x10
            && m.impl_flags & 0x1000 != 0
            && m.impl_flags & 3 != 3
            && !m.signature.has_this
            && body.code.windows(5).any(|w| w[0] == 0x28 && w[1..] == m.token.to_le_bytes())
    })
}

/// Find the generated method that `handler` implements and remember it.
/// Returns false when this framework has no such method.
pub(super) fn plan(
    vm: &mut Runtime,
    e: &Shared,
    owner: &str,
    handler: &str,
    arity: usize,
    is_static: bool,
    f: impl Fn(&Engine, &mut Runtime, &[Value]) -> R<Option<Value>> + Send + Sync + 'static,
) -> R<bool> {
    let (name, byref_form) = early_wrappers::public_name(handler);
    let supplied = arity + usize::from(!is_static);
    let Some(ty) = e.managed_type_if_loaded(vm, owner)? else { return Ok(false) };
    if ty.is_builtin() {
        return Ok(false);
    }
    let asm = vm.assembly(ty.assembly)?;
    let def = asm.type_def(ty.token)?;
    let mut found = None;
    let mut candidates = 0;
    for method in def.methods.iter().filter_map(|t| asm.method(*t).ok()).filter(|m| m.name == name) {
        let sig = &method.signature;
        let arguments = sig.params.len() + usize::from(sig.has_this);
        // An instance method may since have become static or the reverse;
        // only the affixed names are known to carry the same operands.
        if !byref_form && sig.has_this == is_static {
            continue;
        }
        let out = byref_form && arguments + 1 == supplied && matches!(sig.return_type, TypeSig::ValueType(_));
        if !out && arguments != supplied {
            continue;
        }
        // The host key has no parameter types, so managed overloads with the
        // same argument count would be replaced as well.
        candidates += 1;
        // Blittable struct receivers need no marshalling: from 2023.1 their
        // former `_Injected` calls are instance InternalCalls on the struct.
        if byref_form && !out && method.body.is_none() && method.impl_flags & 0x1003 == 0x1000 {
            found = Some((sig.params.len(), !sig.has_this, (method.name.clone(), sig.params.len()), None));
            continue;
        }
        if let Some(target) = injected(asm, &def.methods, method) {
            found = Some((sig.params.len(), !sig.has_this, (target.name.clone(), target.signature.params.len()), out.then(|| sig.return_type.clone())));
        }
    }
    let (Some((arity, is_static, icall, out)), 1) = (found, candidates) else { return Ok(false) };
    let out = match out {
        Some(sig) => Some(vm.signature_type(ty.assembly, &sig, &[], &[])?),
        None => None,
    };
    let pending = Pending { owner: owner.into(), name: name.into(), arity, is_static, icall, out, f: Arc::new(f) };
    let mut plans = super::super::lock(&e.wrappers, "generated wrappers")?;
    if let Some(plans) = &mut plans.0 {
        plans.insert((owner.into(), name.into(), arity, is_static), pending);
        return Ok(true);
    }
    drop(plans);
    bind(vm, e, pending);
    Ok(true)
}

pub(super) fn is_planned(e: &Engine, owner: &str, name: &str, arity: usize, is_static: bool) -> bool {
    e.wrappers.lock().is_ok_and(|p| p.0.as_ref().is_some_and(|p| p.contains_key(&(owner.into(), name.into(), arity, is_static))))
}

fn bind(vm: &mut Runtime, e: &Shared, p: Pending) {
    if vm.has_any_binding(&p.owner, &p.icall.0, p.icall.1, true) || vm.has_any_binding(&p.owner, &p.name, p.arity, p.is_static) {
        return;
    }
    let Pending { owner, name, arity, is_static, out, f, .. } = p;
    super::register(vm, e, &owner, &name, arity, is_static, move |e, vm, a| match &out {
        Some(ty) => early_wrappers::call_with_out(vm, ty, a, |vm, a| f(e, vm, a)),
        None => f(e, vm, a),
    });
}

pub(super) fn finish(vm: &mut Runtime, e: &Shared) {
    let plans = e.wrappers.lock().ok().and_then(|mut p| p.0.take()).unwrap_or_default();
    for pending in plans.into_values() {
        bind(vm, e, pending);
    }
}

/// Whether an InternalCall is reached only through a generated method that
/// the host binds.
pub(crate) fn covered(vm: &Runtime, asm: &Assembly, methods: &[u32], owner: &str, icall: &MethodDef) -> bool {
    let Some(name) = icall.name.strip_suffix("_Injected") else { return false };
    methods.iter().filter_map(|t| asm.method(*t).ok()).any(|m| {
        m.name == name
            && injected(asm, methods, m).is_some_and(|target| target.token == icall.token)
            && vm.has_any_binding(owner, name, m.signature.params.len(), !m.signature.has_this)
    })
}
