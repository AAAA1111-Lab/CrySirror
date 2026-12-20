// SPDX-License-Identifier: MPL-2.0
//! Exact Linux Mono Animator Play/CrossFade native commands. The stock Player
//! stages one request per independent layer and reads it on evaluation, not
//! at the managed call site. Queries continue seeing the previous cursors.
use super::{ANIMATOR, Engine, Instance, R, Runtime, Shared, Value, anyhow_err, host, prepare};
use crate::{
    animator::{Layer, State, StateChange},
    native::{
        bind::props::mono6::{component_receiver, matches_call},
        world::Kind,
    },
};
use crysirror_dotnet::clr::{metadata::TypeSig, runtime::MethodKey};

const CLASS: i32 = 95;

pub(super) struct Pending {
    method: &'static str,
    change: StateChange,
}

#[derive(Clone, Copy)]
enum Mode {
    Play,
    FixedPlay,
    CrossFade,
    FixedFade,
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some(asm) = super::parameters::verified_linux_animation(vm, e) else {
        return;
    };
    let Ok(owner) = vm.find_type(asm, ANIMATOR) else {
        return;
    };
    let fixed_fade = if e.unity_version == "6000.7.0f1" {
        0x0600_02a3
    } else {
        0x0600_0271
    };
    for (name, def, mode) in [
        ("CrossFadeInFixedTime_Injected", fixed_fade, Mode::FixedFade),
        ("CrossFade_Injected", fixed_fade + 2, Mode::CrossFade),
        ("PlayInFixedTime_Injected", fixed_fade + 3, Mode::FixedPlay),
        ("Play_Injected", fixed_fade + 4, Mode::Play),
    ] {
        let fade = matches!(mode, Mode::CrossFade | Mode::FixedFade);
        let (types, labels): (&[TypeSig], &[&str]) = if fade {
            (
                &[
                    TypeSig::I,
                    TypeSig::I4,
                    TypeSig::R4,
                    TypeSig::I4,
                    TypeSig::R4,
                    TypeSig::R4,
                ],
                &[
                    "System.IntPtr",
                    "System.Int32",
                    "System.Single",
                    "System.Int32",
                    "System.Single",
                    "System.Single",
                ],
            )
        } else {
            (
                &[TypeSig::I, TypeSig::I4, TypeSig::I4, TypeSig::R4],
                &[
                    "System.IntPtr",
                    "System.Int32",
                    "System.Int32",
                    "System.Single",
                ],
            )
        };
        let Ok(m) = vm.assembly(asm).and_then(|a| a.method(def)) else {
            continue;
        };
        if m.name != name
            || m.owner != owner.token
            || m.flags & 7 != 1
            || !matches_call(m, types, &TypeSig::Void)
            || vm.has_any_binding(ANIMATOR, name, types.len(), true)
        {
            continue;
        }
        let e = e.clone();
        let ty = owner.clone();
        vm.bind(
            MethodKey::new(ANIMATOR, name, labels, true),
            move |vm, a| {
                let (self_arg, hash, layer, time, fade) = match a {
                    [ptr, Value::I32(h), Value::I32(l), Value::F32(t)] if !fade => {
                        (ptr, *h, *l, *t, None)
                    }
                    [
                        ptr,
                        Value::I32(h),
                        Value::F32(d),
                        Value::I32(l),
                        Value::F32(t),
                        Value::F32(p),
                    ] if fade => (ptr, *h, *l, *t, Some((*d, *p))),
                    _ => {
                        return Err(host(format!(
                            "wrong exact Animator play argument shape for {name}"
                        )));
                    }
                };
                let obj = component_receiver(&e, vm, &ty, CLASS, self_arg)?;
                let id = e.world()?.id(&obj)?;
                let command = StateChange {
                    hash: hash as u32,
                    layer,
                    time,
                    fixed_time: matches!(mode, Mode::FixedPlay | Mode::FixedFade),
                    fade,
                };
                enqueue(&e, id, name, command)?;
                Ok(None)
            },
        );
    }
}

fn contains_hash(s: &State, hash: u32) -> bool {
    [s.name_id, s.path_id, s.full_path_id].contains(&hash)
}

fn first_state(l: &Layer, hash: u32) -> Option<usize> {
    l.states.iter().position(|s| contains_hash(s, hash))
}

fn active(e: &Engine, id: i32) -> R<bool> {
    let w = e.world()?;
    let Kind::Component(c) = &w.obj(id)?.kind else {
        return Err(host("expected an Animator component"));
    };
    Ok(w.active_in_hierarchy(c.go))
}

fn enqueue(e: &Engine, id: i32, name: &'static str, mut change: StateChange) -> R<()> {
    if !(change.time.is_finite() || change.time == f32::NEG_INFINITY)
        || change
            .fade
            .is_some_and(|(d, p)| !d.is_finite() || d < 0. || !(0. ..=1.).contains(&p))
    {
        return Err(host("invalid exact Animator time or transition phase"));
    }
    if !active(e, id)? || !prepare(e, id)? {
        return Ok(());
    }
    let mut a = e.animators()?;
    let inst = a
        .instances
        .get_mut(&id)
        .ok_or_else(|| host("Animator released"))?;
    let layers = &inst.motion.controller.layers;
    let layer = if change.layer == -1 {
        if change.hash == 0 {
            0
        } else {
            let Some(l) = layers.iter().enumerate().position(|(i, l)| {
                !inst.motion.layers[i].synchronized && first_state(l, change.hash).is_some()
            }) else {
                e.warn(format!("Animator.{name}: state {} not found", change.hash));
                return Ok(());
            };
            l
        }
    } else {
        change.layer as usize
    };
    let Some(l) = layers.get(layer) else {
        return Ok(());
    };
    if inst.motion.layers[layer].synchronized {
        e.warn(format!(
            "Animator.{name}: command refused on synchronized layer {layer}"
        ));
        return Ok(());
    }
    let Some((source, _)) = inst.playback.state_cursor(layer, false) else {
        return Ok(());
    };
    let Some(s) = l.states.get(source) else {
        return Ok(());
    };
    if inst.playback.fade(layer).is_some() {
        return Err(host(
            "Animator transition interruption requires a captured source snapshot",
        ));
    }
    if change.time == f32::NEG_INFINITY {
        if change.hash != 0 && contains_hash(s, change.hash) {
            return Ok(());
        }
        change.time = 0.;
    }
    if change.hash == 0 {
        change.fade = None;
    }
    if let Some(target) = if change.hash == 0 {
        Some(source)
    } else {
        first_state(l, change.hash)
    } {
        let supported = |i| {
            inst.motion.layers[layer].has_plain_clock(i)
                && l.states[i].clip.is_some_and(|slot| {
                    slot < inst.motion.clips.len()
                        && inst
                            .motion
                            .length(slot, &inst.params)
                            .is_some_and(|d| d.is_finite() && d > 0.)
                })
        };
        if !supported(source) || !supported(target) {
            return Err(host(
                "Animator play commands require direct clips with a supported state clock",
            ));
        }
    }
    // Explicit unknown hashes overwrite the same native request slot but
    // cannot alter a live cursor at evaluation. Keep their finite diagnostic.
    change.layer = layer as i32;
    inst.pending_play.insert(
        layer,
        Pending {
            method: name,
            change,
        },
    );
    Ok(())
}

pub(super) fn consume(e: &Engine, inst: &mut Instance) -> R<Vec<usize>> {
    let mut commanded = Vec::new();
    let motion = &inst.motion;
    for (layer, entry) in std::mem::take(&mut inst.pending_play) {
        if inst.playback.fade(layer).is_some() {
            return Err(host(
                "Animator transition interruption requires a captured source snapshot",
            ));
        }
        let hash = entry.change.hash;
        if inst
            .playback
            .change_state(
                &motion.controller,
                &|i| motion.length(i, &inst.params),
                entry.change,
            )
            .map_err(anyhow_err)?
        {
            commanded.push(layer);
        } else {
            e.warn(format!(
                "Animator.{}: state {hash} not found in layer {layer}",
                entry.method
            ));
        }
    }
    Ok(commanded)
}

#[cfg(test)]
#[path = "commands_mono_tests.rs"]
mod tests;
