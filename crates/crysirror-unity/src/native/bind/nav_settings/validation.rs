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
/// Emotion Creators 2017.4.24f1's original internal-call report
/// (retail player RVA 0x785dd0 -> 0x72f700). Corrections are made in a
/// temporary copy for later checks, never written back to the settings.
fn validate_2017(settings: &HashMap<String, Value>, extent: Vec3) -> Vec<String> {
    let mut messages = Vec::new();
    let mut radius = num(settings, "m_AgentRadius");
    let mut height = num(settings, "m_AgentHeight");
    let mut slope = num(settings, "m_AgentSlope");
    let mut climb = num(settings, "m_AgentClimb");
    let manual_voxel = int(settings, "m_OverrideVoxelSize") != 0;
    let radius_was_too_small = !manual_voxel && radius < 0.05;
    if manual_voxel && radius < 0. {
        radius = 0.;
        messages.push("The agent radius must be larger than 0.".to_owned());
    } else if radius_was_too_small {
        radius = 0.05;
        messages.push("The agent radius you've set is really small, this can slow down the build.\nIf you intended to allow the agent to move close to the borders and walls, please adjust voxel size in to ensure correct bake.".to_owned());
    }
    if height < 0.001 {
        height = 0.001;
        messages.push("The agent height must be larger than zero.".to_owned());
    }
    if slope < 0. {
        slope = 0.;
        messages.push("The agent max slope must be larger than zero.".to_owned());
    }
    if slope > 60. {
        messages.push("The maximum slope should be set to less than 60.0 degrees to prevent NavMesh build artifacts on slopes.".to_owned());
    }
    if climb >= height {
        messages.push(format!("Step height should be less than agent height.\nClamping step height to {height:.1} internally when baking."));
        climb = height - f32::EPSILON;
    }

    // The original quantizes with floorf/ceilf then CVTTSS2SI. Keep the
    // machine sentinel on nonrepresentable inputs instead of saturating
    // nonfinite inputs into a large spurious voxel count.
    fn signed_voxels(value: f32) -> i32 {
        if (-2147483648.0..2147483648.0).contains(&value) { value as i32 } else { i32::MIN }
    }
    let voxel_size = if manual_voxel {
        let mut v = num(settings, "m_VoxelSize");
        if v < 0.01 {
            v = 0.01;
            messages.push("The voxel size must be larger than 0.0100.".to_owned());
        }
        if signed_voxels((height / (v * 0.5)).floor()) > 250 {
            let recommend = (height / 250.) * 2.;
            messages.push(format!("The number of voxels per agent height is too high. This will reduce the accuracy of the navmesh. Consider using voxel size of at least {recommend:.4}."));
        }
        let voxels_per_radius = if v > 0. { radius / v } else { 0. };
        if voxels_per_radius < 1. {
            let recommend = radius * 0.5;
            messages.push(format!("The number of voxels per agent radius is too small. The agent may not avoid walls and ledges properly. Consider using a voxel size less than {recommend:.4} (2 voxels per agent radius)."));
        } else if voxels_per_radius > 8. {
            let recommend = radius * 0.125;
            messages.push(format!("The number of voxels per agent radius is too high. It can cause excessive build times. Consider using voxel size closer to {recommend:.4} (8 voxels per radius)."));
        }
        v
    } else {
        (radius * 2.) / 6.
    };
    if int(settings, "m_OverrideTileSize") != 0 && !(16..=1024).contains(&int(settings, "m_TileSize")) {
        messages.push("Tile size must be in range 16 - 1024.".to_owned());
    }
    if !radius_was_too_small {
        let voxel_height = voxel_size * 0.5;
        let step_voxels = signed_voxels((climb / voxel_height).ceil());
        let slope_voxels = signed_voxels(((((slope / 180.) * std::f32::consts::PI).tan() * voxel_size) * 2. / voxel_height).ceil());
        if slope_voxels > step_voxels {
            let new_slope = (((step_voxels as f32 * voxel_height) / (voxel_size * 2.)).atan() / std::f32::consts::PI) * 180.;
            let new_step = (slope_voxels - 1) as f32 * voxel_height;
            messages.push(format!("Step Height conflicts with Max Slope. This makes some slopes unwalkable.\nConsider decreasing Max Slope to < {new_slope:.3} degrees.\nOr, increase Step Height to > {new_step:.3}."));
        }
        if signed_voxels(((climb + height) / voxel_height).ceil()) > 255 {
            let recommend = ((num(settings, "m_AgentHeight") + num(settings, "m_AgentClimb")) / 255.) * 2.;
            messages.push(format!("The NavMesh may not be generated properly as the ratio between Agent size and voxel size is large. Try setting voxel size to larger than {recommend:.3}."));
        }
        if signed_voxels(((extent.y * 2.) / voxel_height).ceil()) >= 65535 {
            let recommend = (voxel_height * 65535.).floor();
            messages.push(format!("The NavMesh may not be generated properly as the vertical dimension of your Scene is too large. Try limiting the vertical size to less than {recommend:.1}."));
        }
    }
    messages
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
    if e.unity_version == "2017.4.24f1" {
        on(vm, e, "UnityEngine.AI.NavMeshBuildSettings", &["INTERNAL_CALL_InternalValidationReport"], 2, true, |e, vm, a| {
            let settings = named(vm, &a[0])?;
            let (_, extent) = mesh::read_bounds(e, vm, &a[1])?;
            let messages = validate_2017(&settings, extent);
            let ty = vm.builtin("System.String");
            let values = messages.iter().map(|s| vm.string(s).map(Value::Object)).collect::<R<Vec<_>>>()?;
            Ok(Some(Value::Object(vm.new_array(ty, values)?)))
        });
    }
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

#[test]
#[ignore = "requires installed Emotion Creators 2017.4.24f1 Unity managed modules"]
fn ec2017_navmesh_public_validation_matches_original_rule_order() -> anyhow::Result<()> {
    use crysirror_dotnet::clr::value::ManagedByRef;
    const SETTINGS: &str = "UnityEngine.AI.NavMeshBuildSettings";
    let dir = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2017")?);
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&std::fs::read(dir.join("mscorlib.dll"))?)?;
    vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    vm.load_assembly(&std::fs::read(dir.join("UnityEngine.SharedInternalsModule.dll"))?)?;
    let ai = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.AIModule.dll"))?)?;
    let e = crate::native::session::empty_engine("2017.4.24f1", [640, 480]);
    crate::native::bind::install(&mut vm, &e);
    let t = vm.find_type(ai, SETTINGS)?;
    let call = vm.find_method(ai, SETTINGS, "ValidationReport", 1)?;
    let mut report = |float_values: [f32; 5], overrides: [i32; 3], y: f32| -> anyhow::Result<Vec<String>> {
        let Value::Struct(mut settings) = vm.default_value(&t)? else { anyhow::bail!("settings layout") };
        for field in vm.instance_fields(&t)? {
            let field_name = vm.assembly(field.assembly)?.field(field.token)?.name.as_str();
            let value = match field_name {
                "m_AgentRadius" => Value::F32(float_values[0]),
                "m_AgentHeight" => Value::F32(float_values[1]),
                "m_AgentSlope" => Value::F32(float_values[2]),
                "m_AgentClimb" => Value::F32(float_values[3]),
                "m_VoxelSize" => Value::F32(float_values[4]),
                "m_OverrideVoxelSize" => Value::I32(overrides[0]),
                "m_OverrideTileSize" => Value::I32(overrides[1]),
                "m_TileSize" => Value::I32(overrides[2]),
                _ => continue,
            };
            settings.fields.insert(field, value);
        }
        let before = Value::Struct(settings);
        let wrapper = vm.box_value(before.clone(), &t)?.as_object()?;
        let _root = vm.root(wrapper)?;
        let address = ManagedByRef::Boxed(wrapper);
        let b = mesh::bounds_value(&e, &mut vm, Vec3::ZERO, Vec3::new(8., y, 8.))?;
        let ret = vm.invoke(call.clone(), &[Value::ByRef(address.clone()), b])?.unwrap();
        assert_eq!(vm.read_byref(&address)?, before, "native validation must not write to managed settings");
        Ok(vm.array_values(&ret)?.iter().map(|v| crate::native::text(&vm, v)).collect::<R<_>>()?)
    };
    assert!(report([0.5, 2., 35., 0.5, 0.], [0, 0, 0], 4.)?.is_empty());
    let auto = report([0.04, 0., -2., 1., 0.], [0, 1, 12], 20_000.)?;
    assert_eq!(auto.len(), 5, "automatic tiny radius skips final geometry-dependent diagnostics");
    assert!(auto[0].starts_with("The agent radius you've set is really small"));
    assert_eq!(auto[1], "The agent height must be larger than zero.");
    assert_eq!(auto[2], "The agent max slope must be larger than zero.");
    assert_eq!(auto[3], "Step height should be less than agent height.\nClamping step height to 0.0 internally when baking.");
    assert_eq!(auto[4], "Tile size must be in range 16 - 1024.");
    let manual = report([1., 3., 0., 0.3, 0.005], [1, 1, 1025], 200.)?;
    assert_eq!(manual, [
        "The voxel size must be larger than 0.0100.",
        "The number of voxels per agent height is too high. This will reduce the accuracy of the navmesh. Consider using voxel size of at least 0.0240.",
        "The number of voxels per agent radius is too high. It can cause excessive build times. Consider using voxel size closer to 0.1250 (8 voxels per radius).",
        "Tile size must be in range 16 - 1024.",
        "The NavMesh may not be generated properly as the ratio between Agent size and voxel size is large. Try setting voxel size to larger than 0.026.",
        "The NavMesh may not be generated properly as the vertical dimension of your Scene is too large. Try limiting the vertical size to less than 327.0.",
    ]);
    assert_eq!(report([0.6, 1., 40., 0.01, 0.], [0, 1, 16], 4.)?, [
        "Step Height conflicts with Max Slope. This makes some slopes unwalkable.\nConsider decreasing Max Slope to < 14.036 degrees.\nOr, increase Step Height to > 0.300.",
    ]);
    Ok(())
}
