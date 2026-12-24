// SPDX-License-Identifier: MPL-2.0
//! Script-driven particles with no active 3D renderer. Canvas graphics call
//! Emit, Simulate and GetParticles independently of camera visibility.
use super::*;
use crysirror_vfx::{CompiledEmitter, Particle, SimulationSpace, spawn_particle, update_particle};
use glam::{Mat4, Quat, Vec3};

struct Entry {
    particle: Particle,
    color: [f32; 4],
    size: [f32; 2],
    spin: f32,
}

pub(super) struct Simulation {
    emitter: CompiledEmitter,
    transform: [[f32; 4]; 4],
    time: f64,
    next: u64,
    particles: Vec<Entry>,
}

impl Simulation {
    fn step(&mut self, now: f64) -> R<()> {
        if !now.is_finite() || now <= self.time {
            return Ok(());
        }
        let mut dt = now - self.time;
        self.time = now;
        self.particles.retain(|entry| {
            let p = &entry.particle;
            f64::from(p.lifetime - p.age) > dt
        });
        if self.particles.is_empty() {
            return Ok(());
        }
        // The library's direct step uses the emitter's birth attributes.
        // Substitute each explicitly supplied birth for lifetime modules,
        // then restore the authored distributions before the next Emit.
        let init = &self.emitter.spec.initialize;
        let original = (init.color, init.color_max, init.size, init.size_max);
        let result = (|| {
            while dt > 1e-9 {
                let seconds = dt.min(1. / 60.);
                for entry in &mut self.particles {
                    let init = &mut self.emitter.spec.initialize;
                    init.color = entry.color;
                    init.size = entry.size;
                    init.color_max = None;
                    init.size_max = None;
                    let p = &mut entry.particle;
                    let (alive, _) = update_particle(
                        p,
                        &self.emitter,
                        self.transform,
                        seconds as f32,
                        (now - dt) as f32,
                    )
                    .map_err(|err| host(format!("script particle update: {err:#}")))?;
                    if !alive {
                        p.age = p.lifetime;
                    }
                    p.rotation += entry.spin * seconds as f32;
                }
                self.particles
                    .retain(|p| p.particle.age < p.particle.lifetime);
                if self.particles.is_empty() {
                    break;
                }
                dt -= seconds;
            }
            Ok(())
        })();
        let init = &mut self.emitter.spec.initialize;
        (init.color, init.color_max, init.size, init.size_max) = original;
        result
    }

    pub(super) fn snapshot(&mut self, now: f64) -> R<Vec<Particle>> {
        self.step(now)?;
        Ok(self
            .particles
            .iter()
            .map(|entry| {
                // Particle.startColor and startSize remain the original values.
                let mut p = entry.particle.clone();
                p.color = entry.color;
                p.size = entry.size;
                p
            })
            .collect())
    }
}

fn field<'a>(vm: &Runtime, v: &'a Value, name: &str) -> R<&'a Value> {
    let Value::Struct(s) = v else {
        return Err(host("expected particle struct"));
    };
    for (f, value) in s.fields.iter() {
        if vm.assembly(f.assembly)?.field(f.token)?.name == name {
            return Ok(value);
        }
    }
    Err(host(format!("particle field {name} missing")))
}

fn prepare(e: &Engine, vm: &mut Runtime, id: i32) -> R<bool> {
    {
        let state = e.particles()?;
        if state.scripted.contains_key(&id) {
            return Ok(true);
        }
        if state.published.contains_key(&id) {
            return Ok(false);
        }
    }
    let (world, renderer) = {
        let w = e.world()?;
        let go = w.owner(id)?;
        let r = w
            .go(go)?
            .components
            .iter()
            .copied()
            .find(|i| w.obj(*i).is_ok_and(|o| o.class == 199));
        (w.world_matrix(w.transform_of(go)?)?, r)
    };
    if let Some(r) = renderer
        && props::get_num(e, r, "m_Enabled", 1.)? != 0.
    {
        return Ok(false);
    }
    let fields = effective_fields(e, vm, id)?;
    if fields.fields("InitialModule").is_none() {
        return Ok(false);
    }
    let seed = (id as u32).wrapping_mul(0x9e37_79b9) | 1;
    let import = crate::particles::script_system(&fields, world, seed, presented(e, id)?.time)
        .map_err(|err| host(format!("script particle simulation: {err:#}")))?;
    let system = import.system;
    let emitter = system.emitters[0]
        .compile(&system.parameters)
        .map_err(|err| host(format!("script particle emitter: {err:#}")))?;
    let local = emitter.spec.space == SimulationSpace::Local;
    let engine = Mat4::from_rotation_translation(
        Quat::from_array(crate::gltf::mirror_quat(import.rotation)).normalize(),
        Vec3::from_array(crate::gltf::mirror_point(import.position)),
    );
    let sim = Simulation {
        emitter,
        transform: engine.to_cols_array_2d(),
        next: 1,
        time: elapsed(e, id)?,
        particles: Vec::new(),
    };
    let mut state = e.particles()?;
    state.published.insert(
        id,
        Published {
            system,
            engine,
            unity: world,
            local,
        },
    );
    state.scripted.insert(id, sim);
    Ok(true)
}

pub(super) fn emit_single(e: &Engine, vm: &mut Runtime, id: i32, item: &Value) -> R<()> {
    let scripted = prepare(e, vm, id)?;
    let frame = particle_io_frame(e, vm, id)?.ok_or_else(||host("particle system has no frame"))?;
    let v = crate::native::math::deref(vm, item)?;
    let spin = field(vm, &v, "m_AngularVelocity").and_then(f32_arg).unwrap_or_default();
    let Some(mut p) = from_unity_in_frame(e, vm, &frame, &v, 0)? else {return Ok(())};
    if scripted {
        let now = elapsed(e, id)?;
        let mut state = e.particles()?;
        let sim = state.scripted.get_mut(&id).ok_or_else(||host("particle system removed"))?;
        sim.step(now)?;
        if sim.particles.len() < sim.emitter.spec.capacity as usize {
            p.id = sim.next;
            sim.next = sim.next.wrapping_add(1);
            sim.particles.push(Entry {size:p.size, color:p.color, particle:p, spin:-spin});
        }
    } else {
        let mut list = live(e, id)?;
        let max = props::get_num(e, id, "InitialModule.maxNumParticles", 1000.)? as usize;
        if list.len() < max {
            p.id = list.iter().map(|p| p.id).max().map_or(0, |n| n.wrapping_add(1));
            list.push(p);
            let restarts = playback(e, id)?.restarts;
            let mut s = e.particles()?;
            s.explicit_revision += 1;
            let rev = s.explicit_revision;
            s.explicit.insert(id, (restarts, rev, list));
        }
    }
    Ok(())
}

pub(super) fn emit(e: &Engine, vm: &mut Runtime, id: i32, params: &Value, count: i32) -> R<bool> {
    if count <= 0 {
        return Ok(true);
    }
    if !prepare(e, vm, id)? {
        return Ok(false);
    }
    let args = crate::native::math::deref(vm, params)?;
    let data = field(vm, &args, "m_Particle")?;
    let flag = |vm: &Runtime, name| -> R<bool> { bool_arg(field(vm, &args, name)?) };
    let vector = |vm: &mut Runtime, name, set| -> R<Option<Vec3>> {
        if !flag(vm, set)? {
            return Ok(None);
        }
        let v = field(vm, data, name)?;
        Ok(Some(e.layouts.vec3(vm, v)?))
    };
    let frame = published_frame(e, id)?.ok_or_else(|| host("particle frame missing"))?;
    let position =
        vector(vm, "m_Position", "m_PositionSet")?.map(|v| engine_point(&frame, v, true));
    let velocity =
        vector(vm, "m_Velocity", "m_VelocitySet")?.map(|v| engine_point(&frame, v, false));
    let rotation = vector(vm, "m_Rotation", "m_RotationSet")?.map(|v| -v.z);
    let spin = vector(vm, "m_AngularVelocity", "m_AngularVelocitySet")?.map_or(0., |v| -v.z);
    let size = vector(vm, "m_StartSize", "m_StartSizeSet")?.map(|v| [v.x, v.y]);
    let shape = flag(vm, "m_ApplyShapeToPosition")?;
    let lifetime = flag(vm, "m_StartLifetimeSet")?
        .then(|| f32_arg(field(vm, data, "m_StartLifetime")?))
        .transpose()?;
    let seed = flag(vm, "m_RandomSeedSet")?
        .then(|| field(vm, data, "m_RandomSeed")?.as_i32())
        .transpose()?;
    let color = if flag(vm, "m_StartColorSet")? {
        let color = field(vm, data, "m_StartColor")?;
        let c = e.layouts.read(vm, "UnityEngine.Color32", color)?;
        let linear = srgb(e)?;
        Some(std::array::from_fn(|i| {
            let x = c[i] / 255.;
            if !linear || i == 3 {
                x
            } else if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        }))
    } else {
        None
    };
    let now = elapsed(e, id)?;
    let mut state = e.particles()?;
    let sim = state
        .scripted
        .get_mut(&id)
        .ok_or_else(|| host("script particle system removed"))?;
    sim.step(now)?;
    let room = (sim.emitter.spec.capacity as usize).saturating_sub(sim.particles.len());
    for _ in 0..room.min(count as usize) {
        let serial = seed.map_or(sim.next, |n| u64::from(n as u32));
        sim.next = sim.next.wrapping_add(1);
        let mut p = spawn_particle(&sim.emitter, serial, sim.transform)
            .map_err(|err| host(format!("script particle spawn: {err:#}")))?;
        if let Some(pos) = position {
            let offset = if !shape {
                Vec3::ZERO
            } else if frame.local {
                Vec3::from_array(p.position)
            } else {
                Vec3::from_array(p.position) - frame.engine.w_axis.truncate()
            };
            p.position = (pos + offset).to_array();
            p.previous_position = p.position;
        }
        if let Some(v) = velocity {
            p.velocity = v.to_array();
        }
        if let Some(v) = rotation {
            p.rotation = v;
        }
        if let Some(v) = size {
            p.size = v;
        }
        if let Some(v) = color {
            p.color = v;
        }
        if let Some(v) = lifetime {
            p.lifetime = v;
        }
        if p.lifetime > 0. && p.lifetime.is_finite() {
            sim.particles.push(Entry {
                size: p.size,
                color: p.color,
                particle: p,
                spin,
            });
        }
    }
    Ok(true)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    for (name, arity, static_call, kind) in [
        ("GetParticleCurrentSize", 1, false, 0),
        ("INTERNAL_CALL_GetParticleCurrentSize3D", 3, true, 1),
        ("INTERNAL_CALL_GetParticleCurrentColor", 3, true, 2),
        ("GetParticleCurrentSize3D_Injected", 2, false, 1),
        ("GetParticleCurrentColor_Injected", 2, false, 2),
    ] {
        on(vm, e, PS, &[name], arity, static_call, move |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let v = crate::native::math::deref(vm, &a[1])?;
            let seed = field(vm, &v, "m_RandomSeed")?.as_i32()? as u32;
            let current = e
                .particles()?
                .scripted
                .get(&id)
                .and_then(|s| s.particles.iter().find(|p| p.particle.id as u32 == seed))
                .map(|p| (p.particle.size, p.particle.color));
            if kind == 2 {
                let result = if let Some((_, color)) = current {
                    let linear = srgb(e)?;
                    let components: [f32; 4] = std::array::from_fn(|i| {
                        let x = color[i].clamp(0., 1.);
                        let x = if !linear || i == 3 {
                            x
                        } else if x <= 0.0031308 {
                            12.92 * x
                        } else {
                            1.055 * x.powf(1. / 2.4) - 0.055
                        };
                        (x * 255.).round()
                    });
                    e.layouts.make(vm, "UnityEngine.Color32", &components)?
                } else {
                    field(vm, &v, "m_StartColor")?.clone()
                };
                put(vm, &a[2], result)?;
            } else {
                let mut size = e.layouts.vec3(vm, field(vm, &v, "m_StartSize")?)?;
                if let Some(([x, y], _)) = current {
                    size.x = x;
                    size.y = y;
                }
                if kind == 0 {
                    return Ok(Some(Value::F32(size.x)));
                }
                e.layouts.put_vec3(vm, &a[2], size)?;
            }
            Ok(None)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_particle_preserves_birth_attributes_moves_once_and_expires() {
        let emitter = crysirror_vfx::EmitterSpec::default()
            .compile(&Default::default())
            .unwrap();
        let transform = Mat4::IDENTITY.to_cols_array_2d();
        let mut particle = spawn_particle(&emitter, 7, transform).unwrap();
        particle.position = [10., -9., 0.];
        particle.velocity = [30., 0., 0.];
        particle.rotation = 0.;
        particle.lifetime = 0.5;
        let size = [24., 27.];
        let color = [0.2, 0.5, 0.3, 0.8];
        let entry = Entry {
            particle,
            size,
            color,
            spin: 2.,
        };
        let mut sim = Simulation {
            emitter,
            transform,
            next: 8,
            time: 1.,
            particles: vec![entry],
        };
        let before = sim.emitter.spec.initialize.clone();
        let p = sim.snapshot(1.1).unwrap().remove(0);
        assert_eq!((p.id, p.size, p.color), (7, size, color));
        assert!((p.position[0] - 13.).abs() < 1e-4);
        assert!((p.rotation - 0.2).abs() < 1e-5);
        assert_eq!(sim.snapshot(1.1).unwrap()[0].position, p.position);
        assert!(sim.snapshot(1.6).unwrap().is_empty());
        assert_eq!(sim.emitter.spec.initialize, before);
    }

    #[test]
    fn destroying_one_system_releases_only_its_particles_and_properties() {
        let mut state = Particles::default();
        for id in [7, 12] {
            state.scripted.insert(
                id,
                Simulation {
                    emitter: crysirror_vfx::EmitterSpec::default()
                        .compile(&Default::default())
                        .unwrap(),
                    transform: Mat4::IDENTITY.to_cols_array_2d(),
                    time: 0.,
                    next: 1,
                    particles: Vec::new(),
                },
            );
            state.values.insert(
                (id, "MainModule.enabled".into()),
                (Value::I32(1), Vec::new(), None),
            );
            state.state.insert(id, Playback::default());
            state.emitted.insert(id, (0, 2));
        }
        state.forget_system(7);
        state.forget_system(7);
        assert_eq!(state.values_revision, 1);
        assert_eq!(state.values.len(), 1);
        assert_eq!(state.scripted.len(), 1);
        for id in [7, 12] {
            assert_eq!(state.state.contains_key(&id), id == 12);
            assert_eq!(state.scripted.contains_key(&id), id == 12);
            assert_eq!(state.emitted.contains_key(&id), id == 12);
            assert_eq!(
                state
                    .values
                    .contains_key(&(id, "MainModule.enabled".into())),
                id == 12
            );
        }
    }
}
