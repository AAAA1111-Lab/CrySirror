// SPDX-License-Identifier: MPL-2.0
//! Exact standalone Linux Mono layer and state query entrypoints. State info
//! reads the same outgoing/incoming cursors used for the evaluator's pose.
use super::{ANIMATOR, Engine, R, STATE, Shared, host, prepare, state_sample};
use crate::native::{
    bind::{
        managed_utf16,
        binding_spans::Allocator,
        props::mono6::{component_receiver, matches_call},
    },
    math::{Layout, put},
};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value,
    metadata::{MethodDef, TypeSig},
    runtime::MethodKey,
};

const CLASS: i32 = 95;
const SELECTOR: &str = "UnityEngine.StateInfoIndex";
const BYTE_SPAN: &str = "UnityEngine.Bindings.ManagedSpanWrapper&";
const OUTPUT: &str = "UnityEngine.AnimatorStateInfo&";
const MAX_LAYER_NAME_UNITS: usize = 4096;

#[derive(Clone)]
enum Op {
    Count,
    Index(TypeHandle),
    Name(TypeHandle, Allocator),
    ReadWeight,
    WriteWeight,
    State(Layout),
    ClipCount,
    Transition,
    HasState,
}

fn typed_param(vm: &mut Runtime, asm: usize, sig: &TypeSig, full_name: &str) -> Option<TypeHandle> {
    if !matches!(sig, TypeSig::ValueType(_)) {
        return None;
    }
    let ty = vm.signature_type(asm, sig, &[], &[]).ok()?;
    if ty.assembly != asm || vm.type_name(&ty).ok()?.as_str() != full_name {
        return None;
    }
    Some(ty)
}

fn state_layout(e: &Engine, vm: &mut Runtime, asm: usize, def: &MethodDef) -> Option<Layout> {
    let [TypeSig::I, TypeSig::I4, index, TypeSig::ByRef(out)] = def.signature.params.as_slice()
    else {
        return None;
    };
    typed_param(vm, asm, index, SELECTOR)?;
    let info = typed_param(vm, asm, out, STATE)?;
    let layout = e.layouts.get(vm, STATE).ok()?;
    let expected = [
        ("m_Name", TypeSig::I4),
        ("m_Path", TypeSig::I4),
        ("m_FullPath", TypeSig::I4),
        ("m_NormalizedTime", TypeSig::R4),
        ("m_Length", TypeSig::R4),
        ("m_Speed", TypeSig::R4),
        ("m_SpeedMultiplier", TypeSig::R4),
        ("m_Tag", TypeSig::I4),
        ("m_Loop", TypeSig::I4),
    ];
    if layout.ty != info || layout.fields.len() != expected.len() {
        return None;
    }
    for (field, (label, ty)) in layout.fields.iter().zip(expected) {
        let d = vm.assembly(field.assembly).ok()?.field(field.token).ok()?;
        if field.assembly != asm || d.name != label || d.ty != ty {
            return None;
        }
    }
    Some(layout)
}

fn linux_span(
    e: &Engine,
    vm: &mut Runtime,
    asm: usize,
    sig: &TypeSig,
) -> Option<(TypeSig, TypeHandle)> {
    let (shape, span) = managed_utf16::parameter(vm, asm, sig)?;
    let module = vm.assembly(span.assembly).ok()?;
    let verified = match e.unity_version.as_str() {
        "6000.7.0f1" => {
            module.name == "UnityEngine.ScriptingModule"
                && u128::from_le_bytes(module.module_version_id)
                    == 0x1bb006f45e425f8a4c5c41c79045a295
        }
        _ => {
            module.name == "UnityEngine.CoreModule"
                && crate::native::bind::props::mono6::verified_linux_core(
                    e,
                    module.module_version_id,
                )
        }
    };
    verified.then_some((shape, span))
}

fn install_hash(vm: &mut Runtime, e: &Engine, asm: usize, owner: &TypeHandle, token: u32) {
    const HASH: &str = "StringToHash_Injected";
    let Ok(def) = vm.assembly(asm).and_then(|a| a.method(token)) else {
        return;
    };
    let def = def.clone();
    let [sig] = def.signature.params.as_slice() else {
        return;
    };
    if def.owner != owner.token
        || def.flags & 7 != 1
        || def.name != HASH
        || vm.has_any_binding(ANIMATOR, HASH, 1, true)
    {
        return;
    }
    let Some((sig, span)) = linux_span(e, vm, asm, sig) else {
        return;
    };
    if !matches_call(&def, &[sig], &TypeSig::I4) {
        return;
    }
    vm.bind(
        MethodKey::new(ANIMATOR, HASH, &[BYTE_SPAN], true),
        move |vm, args| {
            let [input] = args else {
                return Err(host("expected Animator hash input"));
            };
            let text = managed_utf16::read(vm, input, &span, MAX_LAYER_NAME_UNITS)?;
            Ok(Some(Value::I32(
                crate::animator::crc32(text.as_deref().unwrap_or("")) as i32,
            )))
        },
    );
}

pub(in crate::native::bind) fn install(
    vm: &mut Runtime,
    e: &Shared,
    allocator: Allocator,
) {
    let Some(asm) = super::super::parameters::verified_linux_animation(vm, e) else {
        return;
    };
    let Ok(animator) = vm.find_type(asm, ANIMATOR) else {
        return;
    };
    let (start, has_state) = if e.unity_version == "6000.7.0f1" {
        (0x0600_028b, 0x0600_02be)
    } else {
        (0x0600_0259, 0x0600_028b)
    };
    install_hash(vm, e, asm, &animator, has_state + 1);
    for (name, token, argc) in [
        ("get_layerCount_Injected", start, 1),
        ("GetLayerName_Injected", start + 1, 3),
        ("GetLayerIndex_Injected", start + 2, 2),
        ("GetLayerWeight_Injected", start + 3, 2),
        ("SetLayerWeight_Injected", start + 4, 3),
        ("GetAnimatorStateInfo_Injected", start + 5, 4),
        ("GetAnimatorClipInfoCount_Injected", start + 7, 3),
        ("IsInTransition_Injected", start + 11, 2),
        ("HasState_Injected", has_state, 3),
    ] {
        let Ok(def) = vm.assembly(asm).and_then(|a| a.method(token)) else {
            continue;
        };
        if def.owner != animator.token
            || def.name != name
            || def.flags & 7 != 1
            || def.signature.params.len() != argc
            || vm.has_any_binding(ANIMATOR, name, argc, true)
        {
            continue;
        }
        let def = def.clone();
        let (op, labels, params, ret): (Op, &[&str], Vec<_>, TypeSig) = match name {
            "get_layerCount_Injected" => {
                (Op::Count, &["System.IntPtr"], vec![TypeSig::I], TypeSig::I4)
            }
            "GetLayerName_Injected" | "GetLayerIndex_Injected" => {
                let Some((shape, span)) = linux_span(e, vm, asm, &def.signature.params[argc - 1])
                else {
                    continue;
                };
                if argc == 3 {
                    (
                        Op::Name(span, allocator.clone()),
                        &["System.IntPtr", "System.Int32", BYTE_SPAN],
                        vec![TypeSig::I, TypeSig::I4, shape],
                        TypeSig::Void,
                    )
                } else {
                    (
                        Op::Index(span),
                        &["System.IntPtr", BYTE_SPAN],
                        vec![TypeSig::I, shape],
                        TypeSig::I4,
                    )
                }
            }
            "GetLayerWeight_Injected" => (
                Op::ReadWeight,
                &["System.IntPtr", "System.Int32"],
                vec![TypeSig::I, TypeSig::I4],
                TypeSig::R4,
            ),
            "SetLayerWeight_Injected" => (
                Op::WriteWeight,
                &["System.IntPtr", "System.Int32", "System.Single"],
                vec![TypeSig::I, TypeSig::I4, TypeSig::R4],
                TypeSig::Void,
            ),
            "GetAnimatorStateInfo_Injected" => {
                let Some(layout) = state_layout(e, vm, asm, &def) else {
                    continue;
                };
                (
                    Op::State(layout),
                    &["System.IntPtr", "System.Int32", SELECTOR, OUTPUT],
                    def.signature.params.clone(),
                    TypeSig::Void,
                )
            }
            "GetAnimatorClipInfoCount_Injected" => (
                Op::ClipCount,
                &["System.IntPtr", "System.Int32", "System.Boolean"],
                vec![TypeSig::I, TypeSig::I4, TypeSig::Bool],
                TypeSig::I4,
            ),
            "IsInTransition_Injected" => (
                Op::Transition,
                &["System.IntPtr", "System.Int32"],
                vec![TypeSig::I, TypeSig::I4],
                TypeSig::Bool,
            ),
            "HasState_Injected" => (
                Op::HasState,
                &["System.IntPtr", "System.Int32", "System.Int32"],
                vec![TypeSig::I, TypeSig::I4, TypeSig::I4],
                TypeSig::Bool,
            ),
            _ => unreachable!(),
        };
        if !matches_call(&def, &params, &ret) {
            continue;
        }
        let e = e.clone();
        let ty = animator.clone();
        vm.bind(
            MethodKey::new(ANIMATOR, name, labels, true),
            move |vm, args| {
                let Some((recv, a)) = args.split_first() else {
                    return Err(host("missing Animator receiver"));
                };
                if args.len() != argc {
                    return Err(host("wrong Animator layer/state arity"));
                }
                let obj = component_receiver(&e, vm, &ty, CLASS, recv)?;
                let id = e.world()?.id(&obj)?;
                dispatch(&op, &e, vm, id, a)
            },
        );
    }
}

fn dispatch(op: &Op, e: &Engine, vm: &mut Runtime, id: i32, a: &[Value]) -> R<Option<Value>> {
    let i = |i| match a.get(i) {
        Some(Value::I32(n)) => Ok(*n),
        _ => Err(host("expected Animator Int32, enum, or Boolean operand")),
    };
    let prepared = || prepare(e, id);
    Ok(match op {
        Op::Count => {
            let n = if prepared()? {
                e.animators()?.instances[&id].motion.layers.len()
            } else {
                0
            };
            Some(Value::I32(n as i32))
        }
        Op::Index(span) => {
            let text = managed_utf16::read(vm, &a[0], span, MAX_LAYER_NAME_UNITS)?;
            let hash = crate::animator::crc32(text.as_deref().unwrap_or(""));
            let n = if prepared()? {
                e.animators()?.instances[&id]
                    .motion
                    .layers
                    .iter()
                    .position(|l| l.binding == hash)
                    .map_or(-1, |idx| idx as i32)
            } else {
                -1
            };
            Some(Value::I32(n))
        }
        Op::Name(span, allocator) => {
            let layer = i(0)? as usize;
            managed_utf16::typed_referenced_value(vm, &a[1], span)?;
            let name = if prepared()? {
                e.animators()?.instances[&id]
                    .motion
                    .layers
                    .get(layer)
                    .map(|l| l.name.clone())
            } else {
                None
            };
            allocator.write_string(vm, &a[1], name.as_deref().unwrap_or(""))?;
            None
        }
        Op::ReadWeight => {
            let layer = i(0)? as usize;
            let w = if !prepared()? {
                -1.
            } else if layer == 0 {
                1.
            } else {
                e.animators()?.instances[&id]
                    .mixer
                    .weights
                    .get(layer)
                    .copied()
                    .unwrap_or(0.)
            };
            Some(Value::F32(w))
        }
        Op::WriteWeight => {
            let layer = i(0)? as usize;
            let Value::F32(weight) = a[1] else {
                return Err(host("expected an Animator layer Single"));
            };
            if prepared()? {
                let mut registry = e.animators()?;
                let inst = registry
                    .instances
                    .get_mut(&id)
                    .ok_or_else(|| host("Animator released"))?;
                if let Some(target) = inst.mixer.weights.get_mut(layer) {
                    *target = weight;
                }
            }
            None
        }
        Op::State(layout) => {
            let layer = i(0)?;
            let index = i(1)?;
            if index != 0 && index != 1 {
                return Err(host(
                    "Animator interrupted and exit state cursors are not supported",
                ));
            }
            managed_utf16::typed_referenced_value(vm, &a[2], &layout.ty)?;
            if let Some(value) = state_sample(e, vm, id, layer, index, layout, true)? {
                put(vm, &a[2], value)?;
            }
            None
        }
        Op::ClipCount => {
            let layer = i(0)? as usize;
            let next = i(1)? == 0;
            let count = if !prepared()? {
                0
            } else {
                let a = e.animators()?;
                let inst = &a.instances[&id];
                let slot = inst
                    .playback
                    .state_cursor(layer, next)
                    .and_then(|(state, _)| inst.motion.controller.layers[layer].states.get(state))
                    .and_then(|s| s.clip);
                match slot {
                    None => 0,
                    Some(idx) => {
                        let Some(clip) = inst.motion.clips.get(idx) else {
                            return Err(host(
                                "Animator blend-tree port counting is not implemented",
                            ));
                        };
                        i32::from(clip.is_some() && inst.playback.state_weight(layer, next) != 0.)
                    }
                }
            };
            Some(Value::I32(count))
        }
        Op::Transition => {
            let layer = i(0)? as usize;
            let active =
                prepared()? && e.animators()?.instances[&id].playback.fade(layer).is_some();
            Some(Value::I32(i32::from(active)))
        }
        Op::HasState => {
            let layer = i(0)? as usize;
            let hash = i(1)? as u32;
            let found = prepared()?
                && e.animators()?.instances[&id]
                    .motion
                    .controller
                    .layers
                    .get(layer)
                    .is_some_and(|l| {
                        l.states
                            .iter()
                            .any(|s| [s.name_id, s.path_id, s.full_path_id].contains(&hash))
                    });
            Some(Value::I32(i32::from(found)))
        }
    })
}

#[cfg(test)]
#[path = "info_mono_tests.rs"]
mod tests;
