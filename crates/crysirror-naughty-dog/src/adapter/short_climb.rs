// SPDX-License-Identifier: MPL-2.0
//! BCAS20097 F6EE70 / D80EB8 and F6F120 / D81148: short climbs
//! *onto* a lip. These are distinct from jumping into a ledge hang.
use super::{Grip, Ground, GroundLedgeAction, ledge_projection_in_cone, sid};
use crate::player::ClipInfo;
use glam::Vec3;
use std::collections::HashMap;

pub(super) fn acquire(
    ground: &Ground,
    foot: Vec3,
    stick: Vec3,
    speed: f32,
    clips: &HashMap<u32, ClipInfo>,
) -> anyhow::Result<Option<GroundLedgeAction>> {
    acquire_for(ground, None, foot, stick, speed, clips)
}

/// 6CB9AC stores the source support at +176; 6CFE44 records the
/// destination separately at +112. Being carried is not a blanket
/// veto. This is the verified subset: two surfaces of a live pushable
/// SimpleActor, not a moving train mount or an unrelated destination.
pub(super) fn on_body(
    stage: &super::Stage,
    source: crate::ground::Support,
    foot: Vec3,
    stick: Vec3,
    speed: f32,
    clips: &HashMap<u32, ClipInfo>,
) -> anyhow::Result<Option<GroundLedgeAction>> {
    use crate::ss::{Property, World};
    if stage.ground.support_transform(source).is_none()
        || !stage.entities.iter().any(|(&owner, ids)| {
            ids.contains(&source.entity)
                && stage.object_spawned(owner)
                && stage.spawners.get(&owner).is_some_and(|s| s.process_type == sid("SimpleActor"))
                && matches!(stage.property(owner, 0x0198_61c9), Some(Property::Int(v)) if v != 0)
        })
    {
        return Ok(None);
    }
    acquire_for(&stage.ground, Some(source.entity), foot, stick, speed, clips)
}

fn acquire_for(
    ground: &Ground,
    body_filter: Option<u32>,
    foot: Vec3,
    stick: Vec3,
    speed: f32,
    clips: &HashMap<u32, ClipInfo>,
) -> anyhow::Result<Option<GroundLedgeAction>> {
    let flat = |v: Vec3| Vec3::new(v.x, 0., v.z);
    let Some(aim) = flat(stick).try_normalize() else {
        return Ok(None);
    };
    // 6CBB68. Use the available achieved speed as for Vault; +576 is
    // not reconstructed. In +12DA0/+12DE8 the two different entry
    // requests resolve the same authored leaf, unlike ordinary short.
    let fast = speed > 2.;
    let name = if fast {
        "run^jump-onto-1m"
    } else {
        "idle^jump-onto-1m"
    };
    let usable = |name| {
        clips
            .get(&sid(name))
            .is_some_and(|c| c.phase_period() > 0. && c.align.len() >= 2)
    };
    let bound = |name| usable(name) && clips[&sid(name)].grip_reference_at(0.).is_some();
    let regular = usable(name) && usable("jump-onto-1m") && bound("jump-onto-1m^run");
    let close = usable("idle^climb-onto-1m")
        && usable("climb-onto-1m")
        && bound("climb-onto-1m^idle")
        && bound("climb-onto-1m^run");
    if !regular && !close {
        return Ok(None);
    }
    let mut candidates = vec![];
    // The query sphere encloses the whole cylinder. 6D5D60 and
    // 6D64CC/6D5FE8, not the world broadphase, own admission.
    for (i, e, body) in ground.feature_edges_near(foot, 2.5f32.hypot(1.3), |e| e.flags & 2 != 0) {
        if body != body_filter
            || !ground.query_edge(body, i, &e)
            || e.flags & 0x24 != 0
            || e.n1.dot(aim) > -0.1
        {
            continue;
        }
        let Some(t) =
            ledge_projection_in_cone(foot, aim, e.p0, e.p1, e.n1, 20f32.to_radians().cos())
        else {
            continue;
        };
        let span = e.p1 - e.p0;
        let at = e.p0 + t * span;
        let delta = at - foot;
        let Some(dir) = flat(delta).try_normalize() else {
            continue;
        };
        let cos = dir.dot(aim);
        if cos < 0. || !(0.4..=1.3).contains(&delta.y) {
            continue;
        }
        // 6CCB08: a clear approach is necessary but not sufficient
        // for the higher-priority F6EE70. Keep the existing regular
        // branch limited to a blocked close cast.
        let start = foot + Vec3::Y * 0.5;
        let back = at - aim * 0.3 + Vec3::Y * 0.5;
        let score = (-5f32).mul_add(cos, delta.length()); // 6D6A34..6D6AAC
        if ground
            .sphere_cast(start, at - aim * 0.4 - Vec3::Y * 0.1 - start, 0.2)?
            .is_none()
        {
            // 378B7C: a bound feature still needs a walkable top.
            // 4F6BD8 and 6EFFA0 cast along the horizontal normal,
            // even when the entire supporting object is tilted.
            let outward = if body.is_some() {
                if e.flags & 0x2000 == 0 || e.n0.y < std::f32::consts::FRAC_1_SQRT_2
                    || span.y.abs() > 1e-3
                {
                    continue;
                }
                flat(e.n1).normalize_or_zero()
            } else {
                if e.n0 != Vec3::Y || e.n1.y != 0. {
                    continue;
                }
                e.n1
            };
            if !close
                || flat(delta).length() > 1.5
                || ground.sphere_cast(back, aim * 0.6, 0.2)?.is_some()
                || ground.sphere_cast(back, Vec3::Y * 0.5, 0.2)?.is_some()
            {
                continue;
            }
            // 4F6924 stores a separate, nearest point for the clearance
            // and support tests. Do not substitute the aimed AP here.
            let along = flat(span);
            if along.length_squared() == 0. {
                continue;
            }
            let fraction = ((foot - e.p0).dot(along) / along.length_squared()).clamp(0., 1.);
            if close_support(ground, e.p0.lerp(e.p1, fraction), outward)? {
                candidates.push((false, score, i, e, t));
            }
            continue;
        }
        if body.is_some() || !regular || delta.y < 0.6 || e.n1.dot(aim) > -0.3 {
            continue;
        }
        // 6D6418 submits all three queries against the projected point,
        // before 509B90 moves the AP away from an exposed endpoint.
        let start = foot + Vec3::Y;
        if ground
            .sphere_cast(start, at + Vec3::Y * 0.4 - start, 0.2)?
            .is_some()
            || ground.sphere_cast(back, aim * 0.6, 0.2)?.is_some()
            || ground.sphere_cast(back, Vec3::Y * 0.3, 0.2)?.is_some()
        {
            continue;
        }
        // 6D6458 and 6CFE44 rank the original AP, not its inset.
        candidates.push((true, score, i, e, t));
    }
    // 6F0D70 ranks skills before the per-skill 6CFE44 scores.
    let Some((ordinary, _, i, e, t)) = candidates
        .into_iter()
        .min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)))
    else {
        return Ok(None);
    };
    let length = e.p0.distance(e.p1);
    // 509B90 / 507D7C: the observed interior AP of a bound feature
    // is unchanged despite its linked ends. Do not guess a continuation
    // at either endpoint, or look up body-local links on the level.
    if body_filter.is_some() {
        if t * length < 0.1 || (1. - t) * length < 0.1 {
            return Ok(None);
        }
    } else if [e.prev, e.next]
        .into_iter()
        .flatten()
        .any(|k| ground.edge(None, k).is_none_or(|e| e.flags & 0x24 != 0))
    {
        return Ok(None);
    }
    let s = if length < 0.2 {
        length * 0.5
    } else {
        (t * length).clamp(0.1, length - 0.1)
    };
    let state = match (ordinary, fast) {
        (true, false) => "idle-climb-short",
        (true, true) => "run-climb-short",
        (false, false) => "idle-climb-short-close",
        (false, true) => "run-climb-short-close",
    };
    Ok(Some(GroundLedgeAction {
        grip: Grip {
            body: body_filter,
            edge: i,
            s,
        },
        start: foot,
        yaw: aim.x.atan2(aim.z),
        state,
        launch: sid(if ordinary { name } else { "idle^climb-onto-1m" }),
        elapsed: 0.,
        catch_offset: Vec3::ZERO,
        midjump: 0,
        source: None,
        flight: None,
    }))
}

// 6D6A88 -> 4F6BD8, then 6EFFA0 -> 6C5CD0. A miss on the
// exterior probe is maximum clearance; a miss on the top is failure.
fn close_support(ground: &Ground, point: Vec3, outward: Vec3) -> anyhow::Result<bool> {
    support_with_clearance(ground, point, outward, 0.60)
}

fn support_with_clearance(
    ground: &Ground,
    point: Vec3,
    outward: Vec3,
    clearance: f32,
) -> anyhow::Result<bool> {
    let outside = point + 0.30 * outward;
    let down = ground.sphere_cast(outside, 2.68 * outward - 10. * Vec3::Y, 0.15)?;
    if 0.25 + 10. * down.map_or(1., |h| h.t) < clearance
        || ground
            .sphere_cast(outside + Vec3::Y * 0.60, -0.65625 * outward, 0.30)?
            .is_some()
    {
        return Ok(false);
    }
    let over = point - 0.45 * outward + Vec3::Y * 0.60;
    Ok(ground
        .sphere_cast(over, -0.60 * Vec3::Y, 0.20)?
        .is_some_and(|h| (h.t >= 0. && h.pat & 0x1000 != 0) || (h.t > 0.10 && h.normal[1] > 0.50)))
}

/// 59F7F0 → 5A2B84 → 6F0D70: group 1's F71400, not the later
/// ground-spawner jump. Handle only a single parallel, static,
/// fully supported lower landing directly behind a braced grip.
/// Nonparallel and competing candidates need 6E3E98's full ranking.
pub(super) fn rear_knee(
    ground: &Ground,
    foot: Vec3,
    frame: glam::Mat4,
    stick: Vec3,
    support: crate::player::LedgeSupport,
) -> anyhow::Result<Option<crate::player::KneeTarget>> {
    use crate::collision::{EDGE_CAN_HANG, EDGE_CAN_STAND};
    let forward = frame.z_axis.truncate();
    if support != crate::player::LedgeSupport::Braced
        || stick.dot(forward) >= 0.
        || stick.dot(frame.x_axis.truncate()).abs() > 0.5
    {
        return Ok(None);
    }
    let mut target = None;
    for (i, e) in ground.level_edges().iter().enumerate() {
        let flags = EDGE_CAN_HANG | EDGE_CAN_STAND;
        if e.flags & (flags | 0x40) != flags || !ground.query_edge(None, i, e) {
            continue;
        }
        let span = e.p1 - e.p0;
        let flat = span.with_y(0.);
        let normal = e.n1.with_y(0.).normalize_or_zero();
        if flat.length_squared() <= f32::EPSILON
            || (normal - forward).length_squared() > f32::EPSILON
        {
            continue;
        }
        // 4F6924: direct interior projections only, not a nearby end.
        let fraction = (foot - e.p0).dot(flat) / flat.length_squared();
        if !(0. < fraction && fraction < 1.) {
            continue;
        }
        let point = e.p0 + span * fraction;
        let delta = point - foot;
        if delta.y >= 0.
            || delta.dot(forward) >= 0.
            || delta.dot(frame.x_axis.truncate()).abs() > f32::EPSILON.sqrt()
        {
            continue;
        }
        // 6E4790 → 6E2504 measures range from the actor, not the hands.
        let r = delta.with_y(0.).length();
        if delta.y > -0.2162 * r * r + 0.905819 * r - 0.3
            || !support_with_clearance(ground, point, normal, 0.70)?
        {
            continue;
        }
        // 58CCB8 source pose; 6E0500 clips the upper sweep 10 cm
        // before contact while the lower sweep goes all the way.
        let origin = frame.transform_point3(Vec3::new(0., -1.43, -0.499));
        let end = point + 0.30 * normal;
        let high = origin + 1.50 * Vec3::Y;
        let path = end - high;
        if ground.sphere_cast(origin, end - origin, 0.20)?.is_some()
            || ground
                .sphere_cast(high, path - 0.1 * path.normalize_or_zero(), 0.30)?
                .is_some()
        {
            continue;
        }
        if target.is_some() {
            return Ok(None);
        }
        target = Some(crate::player::KneeTarget {
            start: foot,
            source: glam::Quat::from_mat4(&frame),
            point,
            facing: glam::Quat::from_rotation_y(super::edge_yaw(e)),
        });
    }
    Ok(target)
}
