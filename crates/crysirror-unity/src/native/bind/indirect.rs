// SPDX-License-Identifier: MPL-2.0
//! Realtime GI inputs for the translated shader path. Project emissive
//! renderer bounds into the receiving object's SH probe. This is a
//! single-bounce approximation; no Enlighten clustering or visibility solve.
use super::{material, on, renderer, sh};
use crate::native::{
    Engine, R, Shared, host,
    math::{bool_arg, boolean, f32_arg},
};
use crysirror_dotnet::clr::{Runtime, Value};
use glam::{Vec3, Vec4};
use std::collections::BTreeMap;
const OWNER: &str = "UnityEngine.DynamicGI";
const DEBUG: &str = "UnityEngineInternal.GIDebugVisualisation";
#[derive(Clone, Copy)]
struct Source {
    center: Vec3,
    area: f32,
    color: Vec3,
    scene: i32,
}
#[derive(Default, Clone)]
struct Inputs {
    environment: Option<[f32; 27]>,
    sources: BTreeMap<i32, Source>,
}
#[derive(Default)]
struct Cycle {
    running: bool,
    paused: bool,
    kind: i32,
    system: i32,
    item: i32,
}
pub(crate) struct Indirect {
    scale: f32,
    threshold: f32,
    sync: bool,
    pending: Option<Inputs>,
    current: Inputs,
    cycle: Cycle,
}
impl Default for Indirect {
    fn default() -> Self {
        Self {
            scale: 1.,
            threshold: 0.,
            sync: false,
            pending: None,
            current: Inputs::default(),
            cycle: Cycle::default(),
        }
    }
}
impl Indirect {
    fn edit(&mut self, f: impl FnOnce(&mut Inputs)) {
        if self.sync {
            f(&mut self.current)
        } else {
            f(self.pending.get_or_insert_with(|| self.current.clone()))
        }
    }
    fn publish(&mut self) {
        if let Some(next) = self.pending.take() {
            self.current = next
        }
    }
    fn step(&mut self) {
        self.publish();
        if self.cycle.running && !self.cycle.paused {
            self.cycle.item = self.cycle.item.wrapping_add(1)
        }
    }
    pub(crate) fn remove(&mut self, id: i32) {
        self.current.sources.remove(&id);
        if let Some(next) = &mut self.pending {
            next.sources.remove(&id);
        }
    }
    fn source(&mut self, id: i32, new: Source) {
        if let Some(old) = self.current.sources.get(&id)
            && old.center == new.center
            && old.area == new.area
            && old.scene == new.scene
            && (old.color - new.color).abs().max_element() * 100.
                <= self.threshold * old.color.abs().max_element()
        {
            if let Some(next) = &mut self.pending {
                next.sources.insert(id, *old);
            }
            return;
        }
        self.edit(|inputs| {
            inputs.sources.insert(id, new);
        })
    }
    pub(crate) fn probe(&self, base: [Vec4; 3], anchor: Vec3, scene: i32) -> [Vec4; 7] {
        self.probe_with_radiance(base, None, anchor, scene)
    }
    pub(crate) fn probe_with_radiance(
        &self,
        base: [Vec4; 3],
        radiance: Option<[f32; 27]>,
        anchor: Vec3,
        scene: i32,
    ) -> [Vec4; 7] {
        let mut coeff = self.current.environment.or(radiance).unwrap_or_else(|| {
            let mut sh = [0.; 27];
            for (c, v) in base.into_iter().enumerate() {
                let i = c * 9;
                sh[i] = v.w;
                sh[i + 1] = v.y;
                sh[i + 2] = v.z;
                sh[i + 3] = v.x;
            }
            sh
        });
        for src in self.current.sources.values().filter(|s| s.scene == scene) {
            let offset = src.center - anchor;
            let d2 = offset.length_squared();
            if d2 <= 1e-8 {
                continue;
            }
            let projected = src.area / (src.area + std::f32::consts::PI * d2);
            sh::add_directional(
                &mut coeff,
                offset / d2.sqrt(),
                (src.color * projected).to_array(),
            );
        }
        for n in &mut coeff {
            *n *= self.scale
        }
        sh::shader_constants(&coeff).map(Vec4::from_array)
    }
    pub(crate) fn inspect(&self) -> Option<Vec4> {
        if !self.cycle.running {
            return None;
        }
        let systems = self
            .current
            .sources
            .values()
            .map(|s| s.scene)
            .collect::<std::collections::BTreeSet<_>>();
        if systems.is_empty() {
            return None;
        }
        let system = systems
            .iter()
            .nth(self.cycle.system.rem_euclid(systems.len() as i32) as usize)?;
        let items = self.current.sources.values().filter(|s| s.scene == *system);
        let i = self.cycle.item.rem_euclid(items.clone().count() as i32);
        let source = items.into_iter().nth(i as usize)?;
        match self.cycle.kind {
            2 | 10 => Some(source.color.extend(1.)),
            3 => {
                let p = self.probe([Vec4::ZERO; 3], Vec3::ZERO, *system);
                Some(Vec4::new(p[0].w, p[1].w, p[2].w, 1.))
            }
            4 => Some((source.center.normalize_or_zero() * 0.5 + Vec3::splat(0.5)).extend(1.)),
            _ => None,
        }
    }
}
fn source(e: &Engine, vm: &mut Runtime, id: i32, color: Vec3) -> R<()> {
    let (center, ext) = renderer::world_bounds(e, vm, id)?;
    let scene = {
        let w = e.world()?;
        w.go(w.owner(id)?)?.scene
    };
    let area = 4. * (ext.x * ext.y + ext.y * ext.z + ext.z * ext.x);
    e.gfx()?.indirect.source(
        id,
        Source {
            center,
            area,
            scene,
            color,
        },
    );
    Ok(())
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    for (id, prop) in ["indirectScale", "updateThreshold"].into_iter().enumerate() {
        for set in [false, true] {
            let name = format!("{}_{prop}", if set { "set" } else { "get" });
            on(
                vm,
                e,
                OWNER,
                &[&name],
                usize::from(set),
                true,
                move |e, _, a| {
                    let mut g = e.gfx()?;
                    let s = &mut g.indirect;
                    let v = if id == 0 {
                        &mut s.scale
                    } else {
                        &mut s.threshold
                    };
                    if set {
                        let n = f32_arg(&a[0])?;
                        if !n.is_finite() {
                            return Err(host("non-finite GI parameter"));
                        }
                        *v = n;
                        Ok(None)
                    } else {
                        Ok(Some(Value::F32(*v)))
                    }
                },
            );
        }
    }
    on(
        vm,
        e,
        OWNER,
        &["get_synchronousMode"],
        0,
        true,
        |e, _, _| Ok(boolean(e.gfx()?.indirect.sync)),
    );
    on(
        vm,
        e,
        OWNER,
        &["set_synchronousMode"],
        1,
        true,
        |e, _, a| {
            let mut g = e.gfx()?;
            g.indirect.sync = bool_arg(&a[0])?;
            if g.indirect.sync {
                g.indirect.publish();
            }
            Ok(None)
        },
    );
    on(vm, e, OWNER, &["get_isConverged"], 0, true, |e, _, _| {
        Ok(boolean(e.gfx()?.indirect.pending.is_none()))
    });
    on(
        vm,
        e,
        OWNER,
        &["SetEnvironmentData"],
        1,
        true,
        |e, vm, a| {
            let data = vm.array_values(&a[0])?;
            if data.len() != 27 {
                return Err(host("expected 27 RGB spherical harmonic coefficients"));
            }
            let mut sh = [0.; 27];
            for (dst, v) in sh.iter_mut().zip(&data) {
                *dst = f32_arg(v)?;
                if !dst.is_finite() {
                    return Err(host("non-finite SH coefficient"));
                }
            }
            e.gfx()?
                .indirect
                .edit(|inputs| inputs.environment = Some(sh));
            Ok(None)
        },
    );
    on(vm, e, OWNER, &["UpdateEnvironment"], 0, true, |e, _, _| {
        e.gfx()?.indirect.edit(|inputs| inputs.environment = None);
        Ok(None)
    });
    on(
        vm,
        e,
        OWNER,
        &["SetEmissive_Injected"],
        2,
        true,
        |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let color = e.layouts.color(vm, &a[1])?;
            source(e, vm, id, Vec3::from_slice(&color))?;
            Ok(None)
        },
    );
    on(
        vm,
        e,
        "UnityEngine.RendererExtensions",
        &["UpdateGIMaterialsForRenderer"],
        1,
        true,
        |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let mut sum = Vec3::ZERO;
            let mut n = 0;
            for mid in renderer::shared_materials(e, vm, id)?.into_iter().flatten() {
                let mat = material::material(e, vm, mid)?;
                if let Some(c) = mat.colors.get("_EmissionColor") {
                    sum += c.truncate()
                }
                n += 1;
            }
            source(e, vm, id, sum / n.max(1) as f32)?;
            Ok(None)
        },
    );
    on(
        vm,
        e,
        DEBUG,
        &["ResetRuntimeInputTextures"],
        0,
        true,
        |e, _, _| {
            let mut g = e.gfx()?;
            g.indirect.current = Inputs::default();
            g.indirect.pending = None;
            Ok(None)
        },
    );
    for (i, method) in [
        "PlayCycleMode",
        "PauseCycleMode",
        "StopCycleMode",
        "CycleSkipInstances",
        "CycleSkipSystems",
        "get_cycleMode",
        "get_pauseCycleMode",
        "get_texType",
        "set_texType",
    ]
    .into_iter()
    .enumerate()
    {
        on(
            vm,
            e,
            DEBUG,
            &[method],
            usize::from(matches!(i, 3 | 4 | 8)),
            true,
            move |e, _, a| {
                let mut g = e.gfx()?;
                let c = &mut g.indirect.cycle;
                match i {
                    0 => {
                        c.running = true;
                        c.paused = false;
                    }
                    1 => c.paused = c.running,
                    2 => {
                        c.running = false;
                        c.paused = false;
                        c.system = 0;
                        c.item = 0;
                    }
                    3 => c.item = c.item.wrapping_add(a[0].as_i32()?),
                    4 => {
                        c.system = c.system.wrapping_add(a[0].as_i32()?);
                        c.item = 0;
                    }
                    5 => return Ok(boolean(c.running)),
                    6 => return Ok(boolean(c.paused)),
                    7 => return Ok(Some(Value::I32(c.kind))),
                    _ => c.kind = a[0].as_i32()?,
                }
                Ok(None)
            },
        );
    }
}
pub(crate) fn frame(e: &Engine) -> R<()> {
    e.gfx()?.indirect.step();
    Ok(())
}
#[test]
fn gi_threshold_publishing_and_directionality() {
    let mut s = Indirect::default();
    s.threshold = 5.;
    let src = Source {
        center: Vec3::X,
        area: 2.,
        color: Vec3::X,
        scene: 4,
    };
    let base = [Vec4::ZERO; 3];
    s.source(12, src);
    assert_eq!(s.probe(base, Vec3::ZERO, 4)[0], Vec4::ZERO);
    s.step();
    let a = s.probe(base, Vec3::ZERO, 4);
    assert!(a[0].x > 0. && a[0].w > 0.);
    assert_eq!(a[1], Vec4::ZERO);
    assert_eq!(s.probe(base, Vec3::ZERO, 3)[0], Vec4::ZERO);
    s.source(
        12,
        Source {
            color: Vec3::X * 1.04,
            ..src
        },
    );
    assert!(s.pending.is_none());
    s.sync = true;
    s.scale = 2.;
    s.source(
        12,
        Source {
            color: Vec3::X * 1.5,
            ..src
        },
    );
    assert!((s.probe(base, Vec3::ZERO, 4)[0].w - a[0].w * 3.).abs() < 1e-5);
    s.remove(12);
    assert_eq!(s.probe(base, Vec3::ZERO, 4)[0], Vec4::ZERO);
}
