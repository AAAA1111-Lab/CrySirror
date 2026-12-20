// SPDX-License-Identifier: MPL-2.0
//! Rigidbody2D state changes that execute immediately on the physics actor.
//! Position and orientation are published to the Transform by the normal
//! fixed step. MovePosition/MoveRotation, which enqueue motion, are separate.
use super::*;

#[derive(Clone, Copy)]
enum State {
    ReadPosition,
    SetPosition,
    ReadRotation,
    SetRotation,
    ReadVelocity,
    SetVelocity,
    ReadAngular,
    SetAngular,
    Sleeping,
    Awake,
    Sleep,
    Wake,
}

impl State {
    fn invoke(
        self,
        e: &Engine,
        vm: &mut Runtime,
        owner: &TypeHandle,
        vector: &TypeHandle,
        a: &[Value],
    ) -> R<Option<Value>> {
        let (raw, val) = a
            .split_first()
            .ok_or_else(|| host("missing Rigidbody2D receiver"))?;
        let obj = mono6::component_receiver(e, vm, owner, CLASS_RIGIDBODY_2D, raw)?;
        let id = e.world()?.id(&obj)?;
        let read_vector = |vm: &mut Runtime| match val {
            [v] if mono6::valid_reference(vm, v, Some(vector))? => e.layouts.vec2(vm, v),
            _ => Err(host("Rigidbody2D expected a Vector2 reference")),
        };
        let scalar = || match val {
            [Value::F32(v)] if v.is_finite() => Ok(*v),
            _ => Err(host("Rigidbody2D expected a finite scalar")),
        };
        let write_vector = |vm: &mut Runtime, v: Vec2| match val {
            [dest] if mono6::valid_reference(vm, dest, Some(vector))? => {
                e.layouts.put_vec2(vm, dest, v)?;
                Ok(None)
            }
            _ => Err(host("Rigidbody2D expected Vector2 output storage")),
        };

        match self {
            Self::ReadPosition => write_vector(vm, body_pose(e, id)?.0),
            Self::ReadRotation => Ok(Some(Value::F32(body_pose(e, id)?.1.to_degrees()))),
            Self::ReadVelocity | Self::ReadAngular => {
                let (v, w) = with_body(e, id, |s, h| {
                    h.map(|h| {
                        s.world.state(h).map(|b| {
                            (
                                b.linear_velocity.truncate(),
                                b.angular_velocity.z.to_degrees(),
                            )
                        })
                    })
                    .transpose()
                    .map(|a| a.unwrap_or((Vec2::ZERO, 0.0)))
                    .map_err(anyhow_err)
                })?;
                if matches!(self, Self::ReadVelocity) {
                    write_vector(vm, v)
                } else {
                    Ok(Some(Value::F32(w)))
                }
            }
            Self::SetPosition | Self::SetRotation => {
                let v = if matches!(self, Self::SetPosition) {
                    Some(read_vector(vm)?)
                } else {
                    None
                };
                let r = if matches!(self, Self::SetRotation) {
                    Some(scalar()?)
                } else {
                    None
                };
                with_body(e, id, |s, h| {
                    let h = h.ok_or_else(|| host("Rigidbody2D has no live physics actor"))?;
                    let mut pose = s.world.state(h).map_err(anyhow_err)?.pose;
                    if let Some(p) = v {
                        pose.translation = p.extend(0.0);
                    }
                    if let Some(r) = r {
                        pose.rotation = Quat::from_rotation_z(r.to_radians());
                    }
                    // Only the live body's pose changes here. Its World
                    // published Transform catches up in the fixed loop.
                    s.world.set_pose(h, pose, true).map_err(anyhow_err)
                })?;
                Ok(None)
            }
            Self::SetVelocity | Self::SetAngular => {
                let v = if matches!(self, Self::SetVelocity) {
                    Some(read_vector(vm)?)
                } else {
                    None
                };
                let w = if matches!(self, Self::SetAngular) {
                    Some(scalar()?)
                } else {
                    None
                };
                with_body(e, id, |s, h| {
                    let h = h.ok_or_else(|| host("Rigidbody2D has no live physics actor"))?;
                    let b = s.world.state(h).map_err(anyhow_err)?;
                    let linear = v.map_or(b.linear_velocity, |p| p.extend(0.0));
                    let angular = w.map_or(b.angular_velocity, |x| Vec3::Z * x.to_radians());
                    let wake = v.is_some_and(|v| v != Vec2::ZERO) || w.is_some_and(|w| w != 0.0);
                    s.world
                        .set_velocity(h, linear, angular, wake)
                        .map_err(anyhow_err)
                })?;
                Ok(None)
            }
            Self::Sleeping | Self::Awake => with_body(e, id, |s, h| {
                let h = h.ok_or_else(|| host("Rigidbody2D has no live physics actor"))?;
                let b = s.world.state(h).map_err(anyhow_err)?;
                Ok(boolean(b.sleeping == matches!(self, Self::Sleeping)))
            }),
            Self::Sleep | Self::Wake => {
                with_body(e, id, |s, h| {
                    let h = h.ok_or_else(|| host("Rigidbody2D has no live physics actor"))?;
                    if matches!(self, Self::Sleep) {
                        s.world.sleep(h).map_err(anyhow_err)
                    } else {
                        s.world.wake(h).map_err(anyhow_err)
                    }
                })?;
                Ok(None)
            }
        }
    }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared, abi: &TypedAbi) {
    let (read, write) = if e.unity_version.starts_with("2023.") {
        ("get_velocity_Injected", "set_velocity_Injected")
    } else {
        ("get_linearVelocity_Injected", "set_linearVelocity_Injected")
    };
    for (name, action, args, ret) in [
        (
            "get_position_Injected",
            State::ReadPosition,
            &[Arg::Vector][..],
            TypeSig::Void,
        ),
        (
            "set_position_Injected",
            State::SetPosition,
            &[Arg::Vector][..],
            TypeSig::Void,
        ),
        (
            "get_rotation_Injected",
            State::ReadRotation,
            &[][..],
            TypeSig::R4,
        ),
        (
            "set_rotation_Injected",
            State::SetRotation,
            &[Arg::Scalar][..],
            TypeSig::Void,
        ),
        (read, State::ReadVelocity, &[Arg::Vector][..], TypeSig::Void),
        (write, State::SetVelocity, &[Arg::Vector][..], TypeSig::Void),
        (
            "get_angularVelocity_Injected",
            State::ReadAngular,
            &[][..],
            TypeSig::R4,
        ),
        (
            "set_angularVelocity_Injected",
            State::SetAngular,
            &[Arg::Scalar][..],
            TypeSig::Void,
        ),
        (
            "IsSleeping_Injected",
            State::Sleeping,
            &[][..],
            TypeSig::Bool,
        ),
        ("IsAwake_Injected", State::Awake, &[][..], TypeSig::Bool),
        ("Sleep_Injected", State::Sleep, &[][..], TypeSig::Void),
        ("WakeUp_Injected", State::Wake, &[][..], TypeSig::Void),
    ] {
        let Some(key) = abi.find_call(vm, name, args, &ret) else {
            continue;
        };
        let (owner, vector, e) = (abi.owner.clone(), abi.vector.clone(), e.clone());
        vm.bind(key, move |vm, a| action.invoke(&e, vm, &owner, &vector, a));
    }
}

#[cfg(test)]
#[path = "modern_state_tests.rs"]
mod tests;
