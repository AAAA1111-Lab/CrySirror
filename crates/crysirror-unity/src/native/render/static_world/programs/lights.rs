// SPDX-License-Identifier: MPL-2.0
//! Unity ForwardBase's four packed per-vertex point lights. Coordinates
//! passed to the original programs remain in Unity world space.
use super::super::{ASSET_SCENE, Kind, layer_matches, light_radiance, mask_value};
use super::{Engine, Param, Result, Vec3, Vec4};
use crate::native::bind::props;

pub(super) struct Point {
    position: Vec3,
    radiance: Vec3,
    radius: f32,
    mask: u32,
}

pub(super) fn points(e: &Engine, linear: bool, linear_intensity: bool) -> Result<Vec<Point>> {
    let w = e.world()?;
    let mut lights = Vec::new();
    for &id in w.component_ids(108) {
        let Kind::Component(c) = &w.obj(id)?.kind else {
            continue;
        };
        let f = &c.fields;
        if !c.enabled
            || f.int("m_Type") != Some(2)
            || f.int("m_Lightmapping") == Some(2)
            || !w.active_in_hierarchy(c.go)
            || w.go(c.go)?.scene == ASSET_SCENE
        {
            continue;
        }
        let radius = f.float("m_Range").unwrap_or(10.) as f32;
        let intensity = f.float("m_Intensity").unwrap_or(1.) as f32;
        if !(radius > 0. && intensity > 0.) {
            continue;
        }
        let color = props::floats(f.get("m_Color"), 3)
            .filter(|v| v.len() >= 3)
            .map_or(Vec3::ONE, |v| Vec3::from_slice(&v));
        lights.push(Point {
            position: w.world_position(w.transform_of(c.go)?)?,
            radiance: light_radiance(color, intensity, linear, linear_intensity),
            radius,
            mask: mask_value(f, "m_CullingMask"),
        });
    }
    Ok(lights)
}

#[cfg(test)]
pub(super) fn test_light() -> Point {
    Point {
        position: Vec3::new(1., 10., 6.),
        radiance: Vec3::new(4., 0., 0.),
        radius: 55.,
        mask: 1,
    }
}

#[derive(Default)]
pub(super) struct Packed {
    x: Vec4,
    y: Vec4,
    z: Vec4,
    attenuation: Vec4,
    colors: [Vec4; 4],
}

impl Packed {
    pub(super) fn new(lights: &[Point], layer: i32, center: Vec3, extent: Vec3) -> Self {
        let mut best = [(0., None); 4];
        for l in lights {
            if !layer_matches(l.mask, layer) {
                continue;
            }
            let d = ((center - l.position).abs() - extent)
                .max(Vec3::ZERO)
                .length_squared();
            if d > l.radius * l.radius {
                continue;
            }
            let attenuation = 25. / (l.radius * l.radius);
            let score = l.radiance.max_element() / (1. + attenuation * d);
            if let Some(i) = best.iter().position(|(s, _)| *s < score) {
                best[i..].rotate_right(1);
                best[i] = (score, Some((l, attenuation)));
            }
        }
        let mut packed = Self::default();
        for (i, (_, entry)) in best.into_iter().enumerate() {
            let Some((l, a)) = entry else { break };
            packed.x[i] = l.position.x;
            packed.y[i] = l.position.y;
            packed.z[i] = l.position.z;
            packed.colors[i] = l.radiance.extend(1.);
            packed.attenuation[i] = a;
        }
        packed
    }
    pub(super) fn write(&self, words: &mut [u32], p: &Param) -> bool {
        let v = match p.name.as_str() {
            "unity_4LightPosX0" => self.x,
            "unity_4LightPosY0" => self.y,
            "unity_4LightPosZ0" => self.z,
            "unity_4LightAtten0" => self.attenuation,
            "unity_LightColor" => {
                for (i, c) in self.colors.iter().take(p.array.max(1) as usize).enumerate() {
                    let at = (p.offset / 4) as usize + 4 * i;
                    if let Some(dst) = words.get_mut(at..at + 4) {
                        dst.copy_from_slice(&c.to_array().map(f32::to_bits))
                    }
                }
                return true;
            }
            _ => return false,
        };
        super::write(words, p, &super::Value::V(v));
        true
    }
}
#[test]
fn vertex_light_mask_range_rank_and_array_layout() {
    use crate::shader::ParamKind;
    let point = |x, mask| Point {
        position: Vec3::X * x,
        radius: 5.,
        radiance: Vec3::splat(1. + x),
        mask,
    };
    let p = Packed::new(
        &[point(2., 1), point(0., 1), point(0.25, 2), point(6., 1)],
        0,
        Vec3::ZERO,
        Vec3::ZERO,
    );
    assert_eq!(p.x, Vec4::new(0., 2., 0., 0.));
    assert_eq!(p.attenuation, Vec4::new(1., 1., 0., 0.));
    let mut words = [0u32; 36];
    let colors = Param {
        name: "unity_LightColor".into(),
        offset: 16,
        array: 8,
        ty: 0,
        kind: ParamKind::Vector { dim: 4 },
    };
    assert!(p.write(&mut words, &colors));
    assert_eq!(f32::from_bits(words[4]), 1.);
    assert_eq!(f32::from_bits(words[8]), 3.);
    assert!(words[12..].iter().all(|w| *w == 0));
}

#[test]
#[ignore = "requires an exact official 2023 or Unity 6 Linux standalone Mono Managed directory"]
fn unity6_light_point_properties_feed_render_packet() -> anyhow::Result<()> {
    use crate::{
        managed::Value as FieldValue,
        native::{bind, session},
    };
    use crysirror_dotnet::clr::{Runtime, Value};
    let dir = std::path::PathBuf::from(std::env::var("UNITY_FRAMEWORK_DIR")?);
    let version = std::env::var("UNITY_FRAMEWORK_VERSION")?;
    let mut vm = Runtime::with_game_config(Default::default());
    let a = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine(&version, [1280, 720]);
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Lights", "Lights.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Point", false)?;
    let class = "UnityEngine.Light";
    let ty = vm.find_type(a, class)?;
    let id = bind::core::add_component(&e, &mut vm, go, &ty)?;
    let obj = e.world()?.wrapper(id)?;
    props::update_fields(&e, id, |f| {
        props::set_field(f, "m_Type", FieldValue::Int(2)); // Known point fixture.
        props::set_field(f, "m_Intensity", FieldValue::Float(1.5));
        props::set_field(f, "m_Range", FieldValue::Float(6.));
        props::set_field(f, "m_Color", FieldValue::Floats(vec![0.5, 0.25, 0.5, 1.]));
        props::set_field(f, "m_CullingMask.m_Bits", FieldValue::Int(1 << 1));
    })?;
    let initial = points(&e, false, false)?;
    assert_eq!(initial.len(), 1);
    assert_eq!(
        (initial[0].radius, initial[0].mask, initial[0].radiance),
        (6., 1 << 1, Vec3::new(0.75, 0.375, 0.75))
    );
    assert_eq!(
        Packed::new(&initial, 1, Vec3::ZERO, Vec3::ZERO).colors[0],
        Vec4::new(0.75, 0.375, 0.75, 1.)
    );

    let pair = |vm: &mut Runtime, name: &str, value: Value, old: Value| -> anyhow::Result<()> {
        let get = vm.find_method(a, class, &format!("get_{name}"), 0)?;
        let set = vm.find_method(a, class, &format!("set_{name}"), 1)?;
        for method in [&get, &set] {
            assert!(vm.assembly(a)?.method(method.token)?.body.is_some());
        }
        assert_eq!(
            vm.invoke(get.clone(), std::slice::from_ref(&obj))?,
            Some(old),
            "{name} old"
        );
        assert_eq!(vm.invoke(set, &[obj.clone(), value.clone()])?, None);
        assert_eq!(
            vm.invoke(get, std::slice::from_ref(&obj))?,
            Some(value),
            "{name} new"
        );
        Ok(())
    };
    pair(&mut vm, "intensity", Value::F32(2.), Value::F32(1.5))?;
    pair(&mut vm, "range", Value::F32(7.5), Value::F32(6.))?;
    pair(
        &mut vm,
        "cullingMask",
        Value::I32((1 << 2) | (1 << 23)),
        Value::I32(1 << 1),
    )?;
    let new_color = e
        .layouts
        .make(&mut vm, "UnityEngine.Color", &[0.25, 0.5, 1., 1.])?;
    let old_color = e
        .layouts
        .make(&mut vm, "UnityEngine.Color", &[0.5, 0.25, 0.5, 1.])?;
    pair(&mut vm, "color", new_color, old_color)?;

    let current = points(&e, false, false)?;
    assert_eq!(current.len(), 1);
    let light = &current[0];
    assert_eq!(
        (light.radius, light.mask, light.radiance),
        (7.5, (1 << 2) | (1 << 23), Vec3::new(0.5, 1., 2.))
    );
    for layer in [2, 23] {
        let packed = Packed::new(&current, layer, Vec3::ZERO, Vec3::ZERO);
        assert_eq!(packed.colors[0], Vec4::new(0.5, 1., 2., 1.));
        assert_eq!(packed.attenuation[0], 25. / (7.5 * 7.5));
    }
    assert_eq!(
        Packed::new(&current, 1, Vec3::ZERO, Vec3::ZERO).colors[0],
        Vec4::ZERO
    );
    assert_eq!(
        Packed::new(&current, 2, Vec3::X * 8., Vec3::ZERO).colors[0],
        Vec4::ZERO
    );
    assert_eq!(
        props::with_fields(&e, id, |f, _| props::num(props::field(
            f,
            "m_CullingMask.m_Bits"
        )))?,
        Some(f64::from((1 << 2) | (1 << 23)))
    );

    let get = vm.find_method(a, class, "get_intensity_Injected", 1)?;
    let set = vm.find_method(a, class, "set_intensity_Injected", 2)?;
    let bad = |vm: &mut Runtime, arg: Value| {
        assert!(vm.invoke(get.clone(), std::slice::from_ref(&arg)).is_err());
        assert!(vm.invoke(set.clone(), &[arg, Value::F32(55.)]).is_err());
    };
    let camera_ty = vm.find_type(a, "UnityEngine.Camera")?;
    let camera = bind::core::add_component(&e, &mut vm, go, &camera_ty)?;
    for raw in [0, go as isize, camera as isize, isize::MAX] {
        bad(&mut vm, Value::NativeInt(raw));
    }
    #[cfg(target_pointer_width = "64")]
    bad(&mut vm, Value::NativeInt(id as u32 as isize));
    let handle = Value::NativeInt(id as isize);
    let color_set = vm.find_method(a, class, "set_color_Injected", 2)?;
    assert!(
        vm.invoke(color_set, &[handle.clone(), Value::I32(0)])
            .is_err()
    );
    let own = obj.as_object()?;
    vm.set_field(own, "m_CachedPtr", Value::NativeInt(camera as isize))?;
    bad(&mut vm, handle.clone());
    vm.set_field(own, "m_CachedPtr", handle.clone())?;
    assert_eq!(vm.invoke(get, &[handle])?, Some(Value::F32(2.)));
    println!(
        "light\t{version}\t4 pairs; packed forward point color/range/layers verified, no GPU claim"
    );
    Ok(())
}
