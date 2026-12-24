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
    TypeHandle, runtime::MethodKey,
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
    exact: Option<(MethodKey, u32)>,
    out: Option<TypeHandle>,
    f: Handler,
}

/// `None` once `finish` ran: later registrations bind at once.
pub(crate) struct Plans(Option<BTreeMap<(String, String, usize, bool), Pending>>, std::collections::BTreeSet<(String, u32)>);

impl Default for Plans {
    fn default() -> Self {
        Self(Some(BTreeMap::new()), Default::default())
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
    // The CLR only consults name/arity callbacks for bodyless methods.
    // For 2023 use the signature of the actual generated wrapper. A string
    // convenience overload calling the integer overload keeps its own IL.
    let exact_wrapper = release(&e.unity_version) == 2023;
    let mut wrapper = None;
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
        let target = injected(asm, &def.methods, method);
        if exact_wrapper && method.body.is_some() && target.is_none() {
            continue;
        }
        candidates += 1;
        // Blittable struct receivers need no marshalling: from 2023.1 their
        // former `_Injected` calls are instance InternalCalls on the struct.
        if byref_form && !out && method.body.is_none() && method.impl_flags & 0x1003 == 0x1000 {
            found = Some((sig.params.len(), !sig.has_this, (method.name.clone(), sig.params.len()), None));
            continue;
        }
        if let Some(target) = target {
            if exact_wrapper {
                if sig.generic_arity != 0 || sig.sentinel.is_some() {
                    return Ok(false);
                }
                wrapper = Some((sig.params.clone(), target.token));
            }
            found = Some((sig.params.len(), !sig.has_this, (target.name.clone(), target.signature.params.len()), out.then(|| sig.return_type.clone())));
        }
    }
    let (Some((arity, is_static, icall, out)), 1) = (found, candidates) else { return Ok(false) };
    let out = match out {
        Some(sig) => Some(vm.signature_type(ty.assembly, &sig, &[], &[])?),
        None => None,
    };
    let exact = if let Some((params, token)) = wrapper {
        let mut parameter_types = Vec::with_capacity(params.len());
        for param in &params {
            let t = vm.signature_type(ty.assembly, param, &[], &[])?;
            parameter_types.push(vm.type_name(&t)?);
        }
        Some((MethodKey { type_name: owner.into(), name: name.into(), parameter_types, is_static }, token))
    } else {
        None
    };
    let pending = Pending { exact, owner: owner.into(), name: name.into(), arity, is_static, icall, out, f: Arc::new(f) };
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
    if vm.has_any_binding(&p.owner, &p.icall.0, p.icall.1, true) {
        return;
    }
    if let Some((key, token)) = p.exact {
        // An exact managed override captures the owning world. Do not
        // pin an incompatible target into a subsequently valid install.
        if super::props::mono6::conflicting_core_target(vm, e) {
            return;
        }
        if !vm.has_exact_binding(&key) {
            let engine = e.clone();
            let (out, f) = (p.out, p.f);
            vm.bind(key, move |vm, args| match &out {
                Some(ty) => early_wrappers::call_with_out(vm, ty, args, |vm, a| f(&engine, vm, a)),
                None => f(&engine, vm, args),
            });
        }
        if let Ok(mut plans) = e.wrappers.lock() {
            plans.1.insert((p.owner, token));
        }
        return;
    }
    if vm.has_any_binding(&p.owner, &p.name, p.arity, p.is_static) {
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
pub(crate) fn covered(engine: &Engine, vm: &Runtime, asm: &Assembly, methods: &[u32], owner: &str, icall: &MethodDef) -> bool {
    if release(&engine.unity_version) == 2023 {
        if engine.wrappers.lock().is_ok_and(|p| p.1.contains(&(owner.to_owned(), icall.token))) {
            return true;
        }
        // Bootstrap services (application paths, preferences and scene
        // lookup) install typed callbacks independently of the planner.
        let Some(name) = icall.name.strip_suffix("_Injected") else { return false };
        return methods.iter().filter_map(|t| asm.method(*t).ok()).any(|m| {
            if m.name != name || !injected(asm, methods, m).is_some_and(|target| target.token == icall.token) {
                return false;
            }
            let mut params = Vec::new();
            for sig in &m.signature.params {
                params.push(match sig {
                    TypeSig::I4 => "System.Int32",
                    TypeSig::R4 => "System.Single",
                    TypeSig::String => "System.String",
                    _ => return false,
                });
            }
            vm.has_exact_binding(&MethodKey::new(owner, name, &params, !m.signature.has_this))
        });
    }
    let Some(name) = icall.name.strip_suffix("_Injected") else { return false };
    methods.iter().filter_map(|t| asm.method(*t).ok()).any(|m| {
        m.name == name
            && injected(asm, methods, m).is_some_and(|target| target.token == icall.token)
            && vm.has_any_binding(owner, name, m.signature.params.len(), !m.signature.has_this)
    })
}
