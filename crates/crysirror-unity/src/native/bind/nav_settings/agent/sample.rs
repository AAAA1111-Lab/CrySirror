// SPDX-License-Identifier: MPL-2.0
//! NavMeshAgent.SamplePathPosition. Distance is accumulated along remaining
//! corners. A narrower query mask must not snap the start onto a different
//! polygon or skip a forbidden area between two corners.
use super::*;

struct Hit {
    point: Vec3,
    normal: Vec3,
    distance: f32,
    mask: u32,
    stopped: bool,
}

fn sample(
    at: Vec3,
    state: &AgentState,
    surfaces: &[baked::QuerySurface],
    agent: i32,
    areas: u32,
    limit: f32,
    link_mask: impl Fn(i32) -> R<u32>,
) -> R<Hit> {
    let mut hit = Hit {
        point: at,
        normal: Vec3::ZERO,
        distance: 0.,
        mask: 0,
        stopped: true,
    };
    let Some(path) = &state.path else {
        return Ok(hit);
    };
    for (i, &end) in path.corners.iter().enumerate().skip(state.corner) {
        let start = hit.point;
        let length = start.distance(end);
        if length < f32::EPSILON {
            continue;
        }
        let remaining = (limit - hit.distance).max(0.);
        let target = start.lerp(end, (remaining / length).min(1.));
        if let Some(c) = path.crossings.iter().find(|c| c.exit_corner == i) {
            hit.mask = link_mask(c.handle)?;
            if hit.mask & areas == 0 {
                return Ok(hit);
            }
            hit.point = target;
        } else {
            let candidate = surfaces
                .iter()
                .filter(|s| s.agent == agent)
                .filter_map(|s| {
                    let local = s.rotation.conjugate() * (start - s.position);
                    let (poly, p) = s
                        .surface
                        .locate(local, Vec3::new(0.05, 2., 0.05), u32::MAX)?;
                    Some((s, poly, p, local.distance_squared(p)))
                })
                .min_by(|a, b| a.3.total_cmp(&b.3));
            let Some((surface, poly, local, _)) = candidate else {
                hit.mask = 0;
                return Ok(hit);
            };
            let mesh = &surface.surface;
            hit.mask = mesh.poly_area(poly).unwrap_or_default();
            if hit.mask & areas == 0 {
                return Ok(hit);
            }
            let (polys, point, wall) = mesh.walk(
                poly,
                local,
                surface.rotation.conjugate() * (target - surface.position),
                areas,
                mesh.polygon_count().saturating_add(1),
            );
            hit.point = surface.position + surface.rotation * point;
            hit.mask = polys
                .last()
                .and_then(|&p| mesh.poly_area(p))
                .unwrap_or_default();
            if let Some(n) = wall {
                hit.distance += start.distance(hit.point);
                hit.normal = surface.rotation * n;
                return Ok(hit);
            }
        }
        hit.distance += length.min(remaining);
        if remaining <= length {
            hit.stopped = false;
            break;
        }
    }
    Ok(hit)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(
        vm,
        e,
        AGENT,
        &["SamplePathPosition"],
        3,
        false,
        |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let mask = a[1].as_i32()? as u32;
            let distance = f32_arg(&a[2])?;
            let hit = sample(
                position(e, id)?,
                &state(e, id, |s| s.clone())?,
                &baked::query_surfaces(e)?,
                agent_type(e, id)?,
                mask,
                distance,
                |handle| baked::active_link_mask(e, handle),
            )?;
            let p = e.layouts.new_vec3(vm, hit.point)?;
            let n = e.layouts.new_vec3(vm, hit.normal)?;
            put_fields(
                vm,
                &a[3],
                &[
                    ("m_Position", p),
                    ("m_Normal", n),
                    ("m_Distance", Value::F32(hit.distance)),
                    ("m_Mask", Value::I32(hit.mask as i32)),
                    ("m_Hit", Value::I32(i32::from(hit.stopped))),
                ],
            )?;
            Ok(boolean(hit.stopped))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navmesh::build::{Modifier, Settings, build};
    use glam::Mat4;

    #[test]
    fn follows_remaining_corners_and_respects_area_boundaries() -> R<()> {
        let a = Vec3::ZERO;
        let b = Vec3::X * 10.;
        let c = Vec3::new(10., 0., 10.);
        let d = Vec3::Z * 10.;
        let mesh = build(
            &[([a, d, c], 0), ([a, c, b], 0)],
            &[Modifier {
                to_box: Mat4::from_translation(Vec3::new(-7.5, 0., -5.)),
                half: Vec3::new(2.5, 1., 5.),
                area: 3,
            }],
            (Vec3::new(0., -1., 0.), Vec3::new(10., 4., 10.)),
            &Settings {
                radius: 0.,
                height: 2.,
                slope_degrees: 45.,
                climb: 0.4,
                cell: 0.25,
                min_region_area: 0.,
            },
        );
        let (_, start) = mesh
            .locate(Vec3::new(2., 0., 2.), Vec3::ONE, u32::MAX)
            .unwrap();
        let surfaces = [baked::QuerySurface {
            key: 1,
            surface: mesh.into(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            agent: 0,
        }];
        let turn = start + Vec3::Z * 2.;
        let end = turn + Vec3::X * 6.;
        let state = AgentState {
            path: Some(
                Path {
                    corners: vec![a, start, turn, end],
                    ..Default::default()
                }
                .into(),
            ),
            corner: 2,
            ..Default::default()
        };
        let trace = |mask, d| sample(start, &state, &surfaces, 0, mask, d, |_| unreachable!());
        let h = trace(u32::MAX, 6.)?;
        assert!(!h.stopped && h.point.distance(turn + 4. * Vec3::X) < 0.01);
        assert_eq!((h.distance, h.mask), (6., 8));
        let h = trace(1, 6.)?;
        assert!(h.stopped && (h.distance - 5.).abs() < 0.26 && h.normal.length() > 0.9);
        let h = trace(u32::MAX, 9.)?;
        assert!(h.stopped && h.point.distance(end) < 0.01);
        assert_eq!(h.distance, 8.);
        assert_eq!(trace(0, 3.)?.distance, 0.);
        assert_eq!(state.corner, 2);
        Ok(())
    }

    #[test]
    fn crossing_uses_link_area_without_needing_a_surface() -> R<()> {
        let link = baked::Crossing {
            handle: 12,
            start: Vec3::ZERO,
            end: Vec3::Y * 4.,
            exit_corner: 1,
        };
        let state = AgentState {
            path: Some(
                Path {
                    corners: vec![link.start, link.end],
                    crossings: vec![link],
                    status: COMPLETE,
                }
                .into(),
            ),
            ..Default::default()
        };
        let trace = |mask| {
            sample(Vec3::ZERO, &state, &[], 0, mask, 2., |h| {
                assert_eq!(h, 12);
                Ok(4)
            })
        };
        assert_eq!(trace(1)?.distance, 0.);
        let h = trace(4)?;
        assert!(!h.stopped);
        assert_eq!(h.point, Vec3::Y * 2.);
        Ok(())
    }
}

#[test]
#[ignore = "requires Unity CoreModule and AIModule for each version"]
fn framework_path_output() -> anyhow::Result<()> {
    use crate::native::{
        bind::{self, core},
        session,
    };
    use crysirror_dotnet::clr::value::ManagedByRef;
    use std::{fs, path::PathBuf};
    for version in ["2017.4.24f1", "2018.2.21f1", "2019.4.9f1"] {
        let dir =
            PathBuf::from(std::env::var_os(format!("UNITY_MODULES_{}", &version[..4])).unwrap());
        let mut vm = Runtime::with_game_config(Default::default());
        vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
        let ai = vm.load_assembly(&fs::read(dir.join("UnityEngine.AIModule.dll"))?)?;
        let e = session::empty_engine(version, [640, 480]);
        bind::install(&mut vm, &e);
        let scene = e.world()?.new_scene("Path", "Path.unity", 0);
        e.world()?.active_scene = scene;
        let actor = core::create_game_object(&e, &mut vm, None, "agent", false)?;
        let ty = e.managed_type(&vm, AGENT)?;
        let id = core::add_component(&e, &mut vm, actor, &ty)?;
        let agent = e.world()?.wrapper(id)?;
        let hit_ty = vm.find_type(ai, "UnityEngine.AI.NavMeshHit")?;
        let initial = vm.default_value(&hit_ty)?;
        let out = vm.box_value(initial, &hit_ty)?.as_object()?;
        let _root = vm.root(out)?;
        let reference = Value::ByRef(ManagedByRef::Boxed(out));
        let method = vm.find_method(ai, AGENT, "SamplePathPosition", 3)?;
        let at = Vec3::new(3., 1., 4.);
        state(&e, id, |s| s.next_position = Some(at))?;
        let result = vm.invoke(
            method,
            &[agent, Value::I32(-1), Value::F32(3.), reference.clone()],
        )?;
        assert_eq!(result, Some(Value::I32(1)));
        let get = |vm: &mut Runtime, name: &str| -> anyhow::Result<Value> {
            let m = vm.find_method(ai, "UnityEngine.AI.NavMeshHit", name, 0)?;
            Ok(vm.invoke(m, std::slice::from_ref(&reference))?.unwrap())
        };
        assert_eq!(get(&mut vm, "get_hit")?.as_i32()?, 1);
        let point = get(&mut vm, "get_position")?;
        assert_eq!(e.layouts.vec3(&mut vm, &point)?, at);
    }
    Ok(())
}
