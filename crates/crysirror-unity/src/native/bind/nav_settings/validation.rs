// SPDX-License-Identifier: MPL-2.0
use super::builder::{collect, int, named, num, source_bounds};
use crate::managed::Value as Field;
use crate::native::{
    R, Shared,
    bind::{mesh, on, props},
    host,
};
use crysirror_dotnet::clr::{Runtime, Value};
use glam::Vec3;
use std::collections::HashMap;

fn validate(settings: &HashMap<String, Value>, extent: Vec3) -> Vec<String> {
    let mut errors = Vec::new();
    let radius = num(settings, "m_AgentRadius");
    let height = num(settings, "m_AgentHeight");
    let climb = num(settings, "m_AgentClimb");
    let slope = num(settings, "m_AgentSlope");
    let area = num(settings, "m_MinRegionArea");
    let voxel = if int(settings, "m_OverrideVoxelSize") != 0 {
        num(settings, "m_VoxelSize")
    } else {
        radius / 3.
    };
    let tile = int(settings, "m_TileSize");
    for (invalid, reason) in [
        (
            !radius.is_finite() || radius < 0.,
            "agentRadius must be nonnegative",
        ),
        (
            !height.is_finite() || height <= 0.,
            "agentHeight must be positive",
        ),
        (
            !climb.is_finite() || climb < 0. || climb > height,
            "agentClimb must be between zero and agentHeight",
        ),
        (
            !(0.0..=60.).contains(&slope),
            "agentSlope must be between 0 and 60 degrees",
        ),
        (
            !area.is_finite() || area < 0.,
            "minRegionArea must be nonnegative",
        ),
        (
            !extent.is_finite() || extent.min_element() < 0.,
            "buildBounds must have finite nonnegative extents",
        ),
        (
            !voxel.is_finite() || voxel <= 0.,
            "voxelSize must be positive",
        ),
        (
            int(settings, "m_OverrideTileSize") != 0 && !(16..=1024).contains(&tile),
            "tileSize must be between 16 and 1024 voxels",
        ),
    ] {
        if invalid {
            errors.push(reason.to_owned());
        }
    }
    errors
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(
        vm,
        e,
        "UnityEngine.AI.NavMeshBuildSettings",
        &["InternalValidationReport_Injected"],
        2,
        true,
        |e, vm, a| {
            let settings = named(vm, &a[0])?;
            let (_, extent) = mesh::read_bounds(e, vm, &a[1])?;
            let ty = vm.builtin("System.String");
            let messages = validate(&settings, extent)
                .iter()
                .map(|s| vm.string(s).map(Value::Object))
                .collect::<R<Vec<_>>>()?;
            Ok(Some(Value::Object(vm.new_array(ty, messages)?)))
        },
    );
    on(
        vm,
        e,
        "UnityEngine.AI.NavMeshObstacle",
        &["FitExtents"],
        0,
        false,
        |e, vm, a| {
            let (id, tr, inverse) = {
                let w = e.world()?;
                let id = w.id(&a[0])?;
                let tr = w.transform_of(w.owner(id)?)?;
                (id, tr, w.world_matrix(tr)?.inverse())
            };
            if !inverse.is_finite() {
                return Err(host("cannot fit obstacle to singular transform"));
            }
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for use_colliders in [true, false] {
                let sources = collect(e, vm, u32::MAX, None, Some(tr), use_colliders, 0, &[])?;
                if sources.is_empty() {
                    continue;
                }
                for mut src in sources {
                    src.transform = inverse * src.transform;
                    let (a, b) = source_bounds(e, &src)?;
                    lo = lo.min(a);
                    hi = hi.max(b);
                }
                break;
            }
            if lo.is_finite() && hi.is_finite() {
                let center = (lo + hi) * 0.5;
                let size = hi - lo;
                props::update_fields(e, id, |f| {
                    for (key, v) in [
                        ("m_Center", center),
                        ("m_Extents", size * 0.5),
                        ("m_Size", size),
                    ] {
                        props::set_field(f, key, Field::Floats(v.to_array().to_vec()));
                    }
                    props::set_field(
                        f,
                        "m_Radius",
                        Field::Float(f64::from(size.x.max(size.z) * 0.5)),
                    );
                    props::set_field(f, "m_Height", Field::Float(f64::from(size.y)));
                })?;
            }
            Ok(None)
        },
    );
}
#[test]
fn build_report_rejects_independent_errors() {
    let mut s = HashMap::from([
        ("m_AgentRadius".into(), Value::F32(0.5)),
        ("m_AgentHeight".into(), Value::F32(2.)),
        ("m_AgentSlope".into(), Value::F32(42.)),
    ]);
    assert!(validate(&s, Vec3::ONE).is_empty());
    s.insert("m_AgentClimb".into(), Value::F32(2.1));
    s.insert("m_OverrideVoxelSize".into(), Value::I32(1));
    assert_eq!(validate(&s, Vec3::ONE).len(), 2);
}
