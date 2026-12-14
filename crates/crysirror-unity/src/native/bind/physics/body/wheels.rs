// SPDX-License-Identifier: MPL-2.0
//! Ray suspension is evaluated before the fixed rigidbody step. WheelHit
//! describes the last simulation, while GetWorldPose follows the live chassis.
use super::super::{Value, boolean, f32_arg, geometry, named, on, put};
use super::*;
use crate::{
    managed::{Fields, Value as Field},
    native::bind::props,
};
use glam::Quat;
const TYPE: &str = "UnityEngine.WheelCollider";
fn number(f: &Fields, name: &str, default: f32) -> f32 {
    props::num(props::field(f, name)).map_or(default, |v| v as f32)
}
fn vector(f: &Fields, key: &str) -> Vec3 {
    f.components(key)
        .filter(|v| v.len() == 3)
        .map_or(Vec3::ZERO, |v| Vec3::from_slice(&v))
}
fn frame(e: &Engine, id: i32, f: &Fields) -> R<(Vec3, Quat, f32, Vec3)> {
    let w = e.world()?;
    let t = w.transform_of(w.owner(id)?)?;
    let m = w.world_matrix(t)?;
    Ok((
        m.transform_point3(vector(f, "m_Center")),
        w.world_rotation(t)? * Quat::from_rotation_y(number(f, "m_SteerAngle", 0.).to_radians()),
        m.y_axis.truncate().length(),
        m.y_axis.truncate().normalize_or_zero(),
    ))
}
fn drive(omega: f32, torque: f32, brake: f32, damp: f32, inertia: f32, h: f32) -> f32 {
    let v = omega + torque * h / inertia;
    v.signum() * (v.abs() - brake.max(0.) * h / inertia).max(0.) / (1. + damp.max(0.) * h / inertia)
}
fn friction(f: &Fields, axis: &str, slip: f32) -> f32 {
    let params = f.fields(axis);
    let read = |k: &str, d: f32| params.map_or(d, |p| number(p, k, d));
    let side = axis == "m_SidewaysFriction";
    let peak = read("extremumSlip", if side { 0.2 } else { 0.4 }).max(1e-5);
    let end = read("asymptoteSlip", 2. * peak);
    let a = read("extremumValue", 1.);
    let b = read("asymptoteValue", 0.5);
    let s = slip.abs();
    let v = if s <= peak {
        s / peak * a
    } else {
        a + (b - a) * ((s - peak) / (end - peak).max(1e-5)).min(1.)
    };
    slip.signum() * v * read("stiffness", 1.)
}
pub(super) fn step(e: &Engine, vm: &mut Runtime, sim: &mut Dynamics, dt: f32) -> R<()> {
    let wheels = e.world()?.component_ids(146).to_vec();
    for id in wheels {
        let Some(owner) = body_of(e, id)? else {
            continue;
        };
        let Some(body) = sim.bodies.get(&owner) else {
            continue;
        };
        let (f, _) = props::component_fields(e, id)?;
        let layer = {
            let w = e.world()?;
            let go = w.owner(id)?;
            if !w.active_in_hierarchy(go) || !f.bool("m_Enabled").unwrap_or(true) {
                continue;
            }
            w.go(go)?.layer
        };
        let (origin, rot, scale, up) = frame(e, id, &f)?;
        let radius = number(&f, "m_Radius", 0.5) * scale;
        let travel = number(&f, "m_SuspensionDistance", 0.3) * scale;
        if radius <= 0. || travel < 0. {
            return Err(host("invalid wheel geometry"));
        }
        let mut ground = None;
        let mut length = travel + radius;
        for other in geometry::eligible(e, collision_mask(e, layer as u32)? as i32, false)? {
            if e.world()?.obj(other)?.class == 146 || body_of(e, other)? == Some(owner) {
                continue;
            }
            if let Some(h) = geometry::placed(e, vm, other)?
                .and_then(|s| s.ray_from_outside(origin, -up, length, false))
            {
                length = h.distance;
                ground = Some((other, h));
            }
        }
        let state = sim.world.state(body.handle).map_err(anyhow_err)?;
        let v = state.linear_velocity;
        let count = if v.length() < number(&f, "crys:threshold", 5.) {
            number(&f, "crys:below", 3.)
        } else {
            number(&f, "crys:above", 1.)
        } as usize;
        let h = dt / count as f32;
        let compression = (travel + radius - length).clamp(0., travel);
        let mut omega = number(&f, "m_Rpm", 0.) * std::f32::consts::TAU / 60.;
        let mut angle = number(&f, "crys:spin", 0.);
        let mut reaction = 0.;
        let inertia = (0.5 * number(&f, "m_Mass", 20.) * radius * radius).max(1e-5);
        let mut hit = Fields::default();
        if let Some((other, s)) = ground {
            let mut speed = v + state
                .angular_velocity
                .cross(s.point - state.pose.translation);
            let target = body_of(e, other)?;
            if let Some(target) = target.and_then(|k| sim.bodies.get(&k)) {
                let t = sim.world.state(target.handle).map_err(anyhow_err)?;
                speed -= t.linear_velocity + t.angular_velocity.cross(s.point - t.pose.translation);
            }
            let side = s.normal.cross(rot * Vec3::Z).normalize_or_zero();
            let front = side.cross(s.normal);
            let load = ((compression
                - travel * (1. - number(&f, "m_SuspensionSpring.targetPosition", 0.5)))
                * number(&f, "m_SuspensionSpring.spring", 35000.)
                - speed.dot(up) * number(&f, "m_SuspensionSpring.damper", 4500.))
            .max(0.);
            let along = speed.dot(front);
            let denom = along.abs().max(1.);
            let lateral = speed.dot(side) / denom;
            let slip = (along - omega * radius) / denom;
            let x = friction(&f, "m_ForwardFriction", slip) * load;
            reaction = x * radius;
            let force = s.normal * load
                - front * x
                - side * friction(&f, "m_SidewaysFriction", lateral) * load;
            for (body, vector) in [(Some(owner), force), (target, -force)] {
                if let Some(body) = body {
                    sim.pending.push((
                        body,
                        Effort {
                            vector,
                            mode: 0,
                            torque: false,
                            position: Some(
                                s.point + up * number(&f, "m_ForceAppPointDistance", 0.),
                            ),
                        },
                    ))
                }
            }
            for (k, v) in [
                ("m_ForwardDir", front),
                ("m_SidewaysDir", side),
                ("m_Normal", s.normal),
                ("m_Point", s.point),
            ] {
                props::set_field(&mut hit, k, Field::Floats(v.to_array().into()))
            }
            for (k, v) in [
                ("m_Force", load),
                ("m_ForwardSlip", slip),
                ("m_SidewaysSlip", lateral),
            ] {
                props::set_field(&mut hit, k, Field::Float(v as f64))
            }
            props::set_field(&mut hit, "id", Field::Int(other as i64));
        }
        for _ in 0..count {
            omega = drive(
                omega,
                number(&f, "m_MotorTorque", 0.) + reaction,
                number(&f, "m_BrakeTorque", 0.),
                number(&f, "m_WheelDampingRate", 0.25),
                inertia,
                h,
            );
            angle = (angle + omega * h) % std::f32::consts::TAU;
        }
        props::update_fields(e, id, |f| {
            props::set_field(f, "m_IsGrounded", Field::Bool(hit.int("id").is_some()));
            props::set_field(f, "crys:hit", Field::Struct(hit));
            for (k, v) in [
                ("crys:spin", angle),
                ("m_Rpm", omega * 60. / std::f32::consts::TAU),
                ("crys:travel", travel - compression),
            ] {
                props::set_field(f, k, Field::Float(v as f64))
            }
        })?;
    }
    Ok(())
}
pub(in crate::native::bind::physics) fn install(vm: &mut Runtime, e: &Shared) {
    on(
        vm,
        e,
        TYPE,
        &["ConfigureVehicleSubsteps"],
        3,
        false,
        |e, _, a| {
            let id = e.world()?.id(&a[0])?;
            let s = f32_arg(&a[1])?;
            let lo = a[2].as_i32()?;
            let hi = a[3].as_i32()?;
            if !s.is_finite() || s < 0. || !(1..=255).contains(&lo) || !(1..=255).contains(&hi) {
                return Err(host("invalid wheel substeps"));
            }
            let owner = body_of(e, id)?;
            let wheels = e.world()?.component_ids(146).to_vec();
            for wheel in wheels {
                if id == wheel || owner.is_some() && body_of(e, wheel)? == owner {
                    props::update_fields(e, wheel, |f| {
                        for (k, v) in [
                            ("crys:threshold", s),
                            ("crys:below", lo as f32),
                            ("crys:above", hi as f32),
                        ] {
                            props::set_field(f, k, Field::Float(v as f64))
                        }
                    })?;
                }
            }
            Ok(None)
        },
    );
    on(vm, e, TYPE, &["GetWorldPose"], 2, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let (f, _) = props::component_fields(e, id)?;
        let (p, q, s, up) = frame(e, id, &f)?;
        let down = number(
            &f,
            "crys:travel",
            number(&f, "m_SuspensionDistance", 0.3) * s,
        );
        e.layouts.put_vec3(vm, &a[1], p - up * down)?;
        e.layouts.put_quat(
            vm,
            &a[2],
            q * Quat::from_rotation_x(number(&f, "crys:spin", 0.)),
        )?;
        Ok(None)
    });
    on(vm, e, TYPE, &["GetGroundHit"], 1, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let (f, _) = props::component_fields(e, id)?;
        let Some(hit) = f.fields("crys:hit").filter(|h| h.int("id").is_some()) else {
            return Ok(boolean(false));
        };
        let mut fields = vec![(
            "m_Collider",
            e.world()?.wrapper_opt(hit.int("id").map(|n| n as i32)),
        )];
        for k in ["m_ForwardDir", "m_SidewaysDir", "m_Normal", "m_Point"] {
            fields.push((k, e.layouts.new_vec3(vm, vector(hit, k))?))
        }
        for k in ["m_Force", "m_ForwardSlip", "m_SidewaysSlip"] {
            fields.push((k, Value::F32(number(hit, k, 0.))))
        }
        let result = named(e, vm, "UnityEngine.WheelHit", &fields)?;
        put(vm, &a[1], result)?;
        Ok(boolean(true))
    });
}
#[test]
fn torque_braking_and_peak_slip() {
    let f = Fields::default();
    assert_eq!(drive(1., 0., 100., 0., 1., 0.1), 0.);
    assert_eq!(drive(0., -10., 0., 0., 1., 0.1), -1.);
    assert_eq!(friction(&f, "m_ForwardFriction", -0.4), -1.);
    assert_eq!(friction(&f, "m_SidewaysFriction", 1.), 0.5);
}
