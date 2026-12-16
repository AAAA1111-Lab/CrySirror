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
