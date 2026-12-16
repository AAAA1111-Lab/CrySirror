// SPDX-License-Identifier: MPL-2.0
//! Environment and blended forward probe inputs for forward programs.
use super::*;
use crate::native::{bind::auto, world::Kind};
use crysirror_dotnet::clr::Runtime;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sample {
    pub texture: Option<i32>,
    pub probe: Option<i32>,
    intensity: f32,
    projection: Option<(Vec3, Vec3, Vec3)>,
}
impl Default for Sample {
    fn default() -> Self {
        Self {
            texture: None,
            probe: None,
            intensity: 1.,
            projection: None,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Blend {
    pub first: Sample,
    pub second: Sample,
    pub weight: f32,
}
impl Default for Blend {
    fn default() -> Self {
        Self::single(Sample::default())
    }
}
impl Blend {
    fn single(first: Sample) -> Self {
        Self {
            first,
            second: first,
            weight: 1.,
        }
    }

    pub(super) fn uniform(self, name: &str) -> Option<Value> {
        let (sample, suffix) = if let Some(s) = name.strip_prefix("unity_SpecCube0") {
            (self.first, s)
        } else {
            (self.second, name.strip_prefix("unity_SpecCube1")?)
        };
        let (pos, min, max) = sample.projection.unwrap_or_default();
        Some(Value::V(match suffix {
            "_HDR" => Vec4::new(sample.intensity, 1., 0., 0.),
            "_ProbePosition" => pos.extend(if sample.projection.is_some() { 1. } else { 0. }),
            "_BoxMin" => min.extend(self.weight),
            "_BoxMax" => max.extend(0.),
            _ => return None,
        }))
    }
    pub(super) fn binding(self, name: &str) -> Option<i32> {
        match name {
            "unity_SpecCube0" => self.first.texture,
            "unity_SpecCube1" => self.second.texture,
            _ => None,
        }
    }
}
struct Local {
    center: Vec3,
    extent: Vec3,
    importance: i64,
    sample: Sample,
}
#[derive(Default)]
pub(crate) struct Reflections {
    pub environment: Sample,
    local: Vec<Local>,
}

fn settings_cube(fields: &crate::managed::Fields) -> Option<crate::PPtr> {
    let key = if fields.int("m_DefaultReflectionMode") == Some(1) {
        "m_CustomReflection"
    } else {
        "m_GeneratedSkyboxReflection"
    };
    fields.pptr(key).filter(|p| !p.is_null())
}

impl Reflections {
    pub(crate) fn read(e: &Engine, vm: &mut Runtime) -> Result<Self> {
        let (settings, file) = auto::static_fields(e, "UnityEngine.RenderSettings")?;
        let value = props::resolve_pointer(e, vm, file, settings_cube(&settings))?;
        let mut texture = e.world()?.try_id(&value);
        // When no generated reflection was serialized, a cubemap sky can
        // supply its source mip chain. It hasn't been convolved by Unity.
        if texture.is_none() && settings.int("m_DefaultReflectionMode") != Some(1) {
            let value = props::resolve_pointer(e, vm, file, settings.pptr("m_SkyboxMaterial"))?;
            let mat = e.world()?.try_id(&value);
            if let Some(id) = mat {
                let sky = material::material(e, vm, id)?;
                let w = e.world()?;
                texture = sky
                    .textures
                    .get("_Tex")
                    .and_then(|t| t.texture)
                    .filter(|id| w.obj(*id).is_ok_and(|o| o.class == 89));
            }
        }
        let environment = Sample {
            texture,
            probe: None,
            intensity: settings
                .float("m_ReflectionIntensity")
                .unwrap_or(1.)
                .max(0.) as f32,
            projection: None,
        };
        let ids = e.world()?.component_ids(215).to_vec();
        let mut local = Vec::new();
        for id in ids {
            let transform = {
                let w = e.world()?;
                let Kind::Component(c) = &w.obj(id)?.kind else {
                    continue;
                };
                if !c.enabled || !w.active_in_hierarchy(c.go) {
                    continue;
                }
                w.world_matrix(w.transform_of(c.go)?)?
            };
            let (f, file) = props::component_fields(e, id)?;
            let key = match f.int("m_Mode").unwrap_or(0) {
                0 => "m_BakedTexture",
                2 => "m_CustomBakedTexture",
                _ => continue,
            };
            let Some(ptr) = f.pptr(key).filter(|p| !p.is_null()) else {
                continue;
            };
            let value = match props::resolve_pointer(e, vm, file, Some(ptr)) {
                Ok(value) => value,
                Err(err) => {
                    e.warn(format!("reflection probe {id}: {err}"));
                    continue;
                }
            };
            let Some(tex) = e.world()?.try_id(&value) else {
                continue;
            };
            let vec = |key: &str, default: Vec3| {
                f.components(key)
                    .filter(|v| v.len() >= 3)
                    .map_or(default, |v| Vec3::from_slice(&v))
            };
            let center = transform.transform_point3(vec("m_BoxOffset", Vec3::ZERO));
            let extent = vec("m_BoxSize", Vec3::splat(10.)).abs() * 0.5;
            if !center.is_finite() || !extent.is_finite() || extent.min_element() <= 0. {
                continue;
            }
            let projection = f.bool("m_BoxProjection").unwrap_or(false).then_some((
                transform.w_axis.truncate(),
                center - extent,
                center + extent,
            ));
            let intensity = f
                .float("m_IntensityMultiplier")
                .or_else(|| f.float("m_Intensity"))
                .unwrap_or(1.)
                .max(0.) as f32;
            local.push(Local {
                center,
                extent,
                importance: f.int("m_Importance").unwrap_or(1),
                sample: Sample {
                    texture: Some(tex),
                    probe: Some(id),
                    intensity,
                    projection,
                },
            });
        }
        Ok(Self { environment, local })
    }

    // Built-in forward rendering has two slots. Rank by importance and
    // intersection, treating flat meshes as area and points as containment.
    pub(crate) fn select(&self, usage: i64, center: Vec3, extent: Vec3) -> Blend {
        let sky = Blend::single(self.environment);
        if usage == 0 || !center.is_finite() || !extent.is_finite() {
            return sky;
        }
        let extent = extent.abs();
        let mut best: [Option<(&Local, f32)>; 2] = [None, None];
        for p in &self.local {
            let hi = (center + extent).min(p.center + p.extent);
            let lo = (center - extent).max(p.center - p.extent);
            let d = hi - lo;
            if d.min_element() < 0. {
                continue;
            }
            let mut covered = 1.;
            for i in 0..3 {
                if extent[i] > 0. {
                    covered *= (d[i] / (2. * extent[i])).clamp(0., 1.);
                }
            }
            if covered <= 0. {
                continue;
            }
            let mut candidate = (p, covered);
            for slot in &mut best {
                let Some(other) = slot else {
                    *slot = Some(candidate);
                    break;
                };
                let size = |p: &Local| p.extent.x * p.extent.y * p.extent.z;
                if candidate
                    .0
                    .importance
                    .cmp(&other.0.importance)
                    .then_with(|| candidate.1.total_cmp(&other.1))
                    .then_with(|| size(other.0).total_cmp(&size(candidate.0)))
                    .is_gt()
                {
                    std::mem::swap(other, &mut candidate);
                }
            }
        }
        let Some((a, x)) = best[0] else { return sky };
        let single = || {
            if usage == 2 && x < 1. && self.environment.texture.is_some() {
                Blend {
                    first: a.sample,
                    second: self.environment,
                    weight: x,
                }
            } else {
                Blend::single(a.sample)
            }
        };
        let Some((b, y)) = best[1] else {
            return single();
        };
        if usage == 3 || a.importance != b.importance {
            return single();
        }
        let inside = |a: &Local, b: &Local| {
            ((a.center - b.center).abs() + a.extent)
                .cmple(b.extent)
                .all()
        };
        let weight = match (inside(a, b), inside(b, a)) {
            (true, false) => x,
            (false, true) => 1. - y,
            _ => x / (x + y),
        };
        if weight <= 0. {
            return Blend::single(b.sample);
        }
        if weight >= 1. {
            return Blend::single(a.sample);
        }
        // Put the larger contribution first for variants with only one sampler.
        if weight < 0.5 {
            Blend {
                first: b.sample,
                second: a.sample,
                weight: 1. - weight,
            }
        } else {
            Blend {
                first: a.sample,
                second: b.sample,
                weight,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_switch_custom_and_generated_cubes() {
        use crate::managed::{Fields, Value};
        let cube = |path_id| {
            Value::PPtr(crate::PPtr {
                file_id: 0,
                path_id,
            })
        };
        let mut f = Fields(vec![
            ("m_CustomReflection".into(), cube(41)),
            ("m_GeneratedSkyboxReflection".into(), cube(42)),
        ]);
        assert_eq!(settings_cube(&f).unwrap().path_id, 42);
        f.0.push(("m_DefaultReflectionMode".into(), Value::Int(1)));
        assert_eq!(settings_cube(&f).unwrap().path_id, 41);
        f.0[0].1 = cube(0);
        assert!(settings_cube(&f).is_none());
    }
    #[test]
    fn reflection_selection_obeys_bounds_importance_and_usage() {
        let probe = |id, importance, size| Local {
            center: Vec3::ZERO,
            extent: Vec3::splat(size),
            importance,
            sample: Sample {
                texture: Some(id),
                ..Default::default()
            },
        };
        let s = Reflections {
            environment: Sample {
                texture: Some(10),
                ..Default::default()
            },
            local: vec![probe(20, 1, 5.), probe(30, 2, 2.), probe(40, 2, 1.)],
        };
        assert_eq!(s.select(1, Vec3::ZERO, Vec3::ONE).first.texture, Some(40));
        assert_eq!(s.select(0, Vec3::ZERO, Vec3::ONE).first.texture, Some(10));
        assert_eq!(s.select(1, Vec3::X * 4., Vec3::ONE).first.texture, Some(20));
        assert_eq!(s.select(1, Vec3::X * 7., Vec3::ONE).first.texture, Some(10));
    }
    #[test]
    fn reflection_uniforms_carry_box_and_hdr_gain() {
        let s = Sample {
            texture: Some(2),
            probe: None,
            intensity: 0.375,
            projection: Some((Vec3::Y, -Vec3::ONE, Vec3::ONE)),
        };
        let s = Blend::single(s);
        let v = |key| match s.uniform(key).unwrap() {
            Value::V(v) => v,
            _ => panic!(),
        };
        assert_eq!(v("unity_SpecCube0_ProbePosition"), Vec3::Y.extend(1.));
        assert_eq!(v("unity_SpecCube0_BoxMin"), (-Vec3::ONE).extend(1.));
        assert_eq!(v("unity_SpecCube0_HDR").x, 0.375);
        assert_eq!(s.binding("unity_SpecCube0"), Some(2));
        assert_eq!(s.binding("_ReflectionTex"), None);
    }

    #[test]
    fn blending_moves_across_volumes_and_into_sky() {
        let sample = |id| Sample {
            texture: Some(id),
            intensity: id as f32,
            ..Default::default()
        };
        let local = |x, id| Local {
            center: Vec3::X * x,
            extent: Vec3::ONE,
            importance: 1,
            sample: sample(id),
        };
        let mut set = Reflections {
            environment: sample(9),
            local: vec![local(-1., 1), local(1., 2)],
        };
        let flat = Vec3::new(1., 0., 1.);
        let b = set.select(1, Vec3::X * 0.5, flat);
        assert_eq!(
            (b.binding("unity_SpecCube0"), b.binding("unity_SpecCube1")),
            (Some(2), Some(1))
        );
        assert!(matches!(b.uniform("unity_SpecCube0_BoxMin"),Some(Value::V(v)) if v.w==0.75));
        assert!(matches!(b.uniform("unity_SpecCube1_HDR"),Some(Value::V(v)) if v.x==1.));
        assert_eq!(set.select(3, Vec3::X * 0.5, flat).weight, 1.);
        assert_eq!(set.select(1, -Vec3::X * 0.5, flat).first.texture, Some(1));
        set.local.remove(0);
        let b = set.select(2, Vec3::ZERO, flat);
        assert_eq!((b.weight, b.second.texture), (0.5, Some(9)));
        set.local.push(Local {
            extent: Vec3::splat(4.),
            ..local(0., 3)
        });
        let b = set.select(1, Vec3::X * 0.5, flat);
        assert_eq!((b.first.texture, b.weight), (Some(2), 0.75));
    }
}
