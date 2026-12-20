// SPDX-License-Identifier: MPL-2.0
//! Exact Unity standalone Mono Animator scalar methods, not a Playable or a
//! parameter bag. They update the same owned controller state as Playback.
use super::{Engine, R, Runtime, Shared, Value, access_scalar, crc32, host};
use crate::native::bind::{
    managed_utf16,
    props::mono6::{component_receiver, matches_call, verified_linux_core},
};
use crysirror_dotnet::clr::{TypeHandle, metadata::TypeSig, runtime::MethodKey};

const OWNER: &str = "UnityEngine.Animator";
const CLASS: i32 = 95;
const LINUX: i32 = 24;
const MAX_NAME_UNITS: usize = 4096;
const MODULES: &[(&str, [u8; 16])] = &[
    (
        "2023.2.22f1",
        [
            0xd0, 0x02, 0xd7, 0xe4, 0x77, 0x35, 0x4b, 0x46, 0x85, 0x15, 0xfc, 0x4a, 0x21, 0xdd,
            0xa2, 0xfe,
        ],
    ),
    (
        "6000.0.85f2",
        [
            0xb4, 0xbd, 0x76, 0x44, 0x21, 0xe0, 0xb3, 0x4f, 0x88, 0xc3, 0xfa, 0x30, 0x7c, 0xcb,
            0x1a, 0xbe,
        ],
    ),
    (
        "6000.7.0f1",
        [
            0x81, 0x43, 0xb0, 0x11, 0xff, 0x6d, 0x7e, 0x41, 0x85, 0xfc, 0x04, 0xc6, 0xb2, 0xb9,
            0x6e, 0x76,
        ],
    ),
];

pub(in crate::native::bind::animation) fn verified(vm: &Runtime, e: &Engine) -> Option<usize> {
    let (_, exact) = MODULES
        .iter()
        .find(|(version, _)| *version == e.unity_version.as_str())?;
    let i = e.bundles().ok()?.resource_file?;
    if e.files().ok()?.files.get(i)?.file.platform != LINUX {
        return None;
    }
    if !vm.assemblies().any(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    }) {
        return None;
    }
    vm.assemblies()
        .find(|(_, a)| a.name == "UnityEngine.AnimationModule" && a.module_version_id == *exact)
        .map(|(i, _)| i)
}

#[derive(Clone, Copy)]
enum Op {
    Read,
    Write,
    Trigger(bool),
}
#[derive(Clone, Copy)]
enum Kind {
    Float,
    Bool,
    Integer,
    Trigger,
}
impl Kind {
    fn signature(self) -> (&'static str, TypeSig) {
        match self {
            Self::Float => ("System.Single", TypeSig::R4),
            Self::Bool => ("System.Boolean", TypeSig::Bool),
            Self::Integer => ("System.Int32", TypeSig::I4),
            Self::Trigger => ("System.Void", TypeSig::Void),
        }
    }
    fn code(self) -> i32 {
        match self {
            Self::Float => 1,
            Self::Bool => 4,
            Self::Integer => 3,
            Self::Trigger => 9,
        }
    }
}
#[derive(Clone)]
enum Selector {
    Id,
    Name(TypeHandle),
}

const CALLS: [(&str, Kind, Op); 8] = [
    ("GetFloat", Kind::Float, Op::Read),
    ("SetFloat", Kind::Float, Op::Write),
    ("GetBool", Kind::Bool, Op::Read),
    ("SetBool", Kind::Bool, Op::Write),
    ("GetInteger", Kind::Integer, Op::Read),
    ("SetInteger", Kind::Integer, Op::Write),
    ("SetTrigger", Kind::Trigger, Op::Trigger(true)),
    ("ResetTrigger", Kind::Trigger, Op::Trigger(false)),
];

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some(assembly) = verified(vm, e) else {
        return;
    };
    let Ok(ty) = vm.find_type(assembly, OWNER) else {
        return;
    };
    for (verb, kind, op) in CALLS {
        for suffix in ["ID", "String"] {
            let argc = if matches!(op, Op::Write) { 3 } else { 2 };
            let name = format!("{verb}{suffix}_Injected");
            let Ok(method) = vm.find_method(assembly, OWNER, &name, argc) else {
                continue;
            };
            let Ok(def) = vm.assembly(assembly).and_then(|a| a.method(method.token)) else {
                continue;
            };
            if def.owner != ty.token
                || def.signature.params.len() != argc
                || vm.has_any_binding(OWNER, &name, argc, true)
            {
                continue;
            }
            let def = def.clone();
            let (selector_type, selector_name, selector) = if suffix == "ID" {
                (TypeSig::I4, "System.Int32", Selector::Id)
            } else {
                let Some((s, t)) = managed_utf16::parameter(vm, assembly, &def.signature.params[1])
                else {
                    continue;
                };
                (
                    s,
                    "UnityEngine.Bindings.ManagedSpanWrapper&",
                    Selector::Name(t),
                )
            };
            let mut args = vec![TypeSig::I, selector_type];
            let mut arg_names = vec!["System.IntPtr", selector_name];
            let (label, value_sig) = kind.signature();
            let ret = if matches!(op, Op::Read) {
                value_sig.clone()
            } else {
                TypeSig::Void
            };
            if matches!(op, Op::Write) {
                args.push(value_sig);
                arg_names.push(label);
            }
            if !matches_call(&def, &args, &ret) {
                continue;
            }
            let engine = e.clone();
            let ty = ty.clone();
            let key = MethodKey::new(OWNER, &name, &arg_names, true);
            vm.bind(key, move |vm, a| {
                let idarg = a.get(0).ok_or_else(|| host("missing Animator receiver"))?;
                let value = component_receiver(&engine, vm, &ty, CLASS, idarg)?;
                let id = engine.world()?.id(&value)?;
                if a.len() != argc {
                    return Err(host("wrong Animator parameter argument count"));
                }
                let selector_arg = &a[1];
                let hash = match (&selector, selector_arg) {
                    (Selector::Id, Value::I32(hash)) => *hash as u32,
                    (Selector::Name(name), arg) => {
                        // The original hashes a length-delimited UTF-8 conversion;
                        // null/empty both reach ID zero, not any arbitrary name.
                        let text = managed_utf16::read(vm, arg, name, MAX_NAME_UNITS)?;
                        crc32(text.as_deref().unwrap_or(""))
                    }
                    _ => return Err(host("wrong Animator parameter selector")),
                };
                if matches!(op, Op::Write) {
                    match (kind, &a[2]) {
                        (Kind::Float, Value::F32(_))
                        | (Kind::Bool | Kind::Integer, Value::I32(_)) => {}
                        _ => return Err(host("wrong Animator parameter value")),
                    }
                }
                let write = !matches!(op, Op::Read);
                match kind {
                    Kind::Float => {
                        super::super::blend::access_float(&engine, id, hash, write, false, &a[2..])
                    }
                    _ => access_scalar(
                        &engine,
                        id,
                        hash,
                        kind.code(),
                        write,
                        matches!(op, Op::Trigger(true)),
                        a.get(2),
                    ),
                }
            });
        }
    }
}

#[cfg(test)]
#[path = "parameters_mono_tests.rs"]
mod tests;
