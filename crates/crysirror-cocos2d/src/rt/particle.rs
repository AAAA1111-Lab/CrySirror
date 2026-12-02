// SPDX-License-Identifier: MPL-2.0
//! `ParticleSystem`/`ParticleSystemQuad` (3.x `2d/CCParticleSystem.cpp`;
//! MIT): plist configuration, emission, gravity and radius modes, colour,
//! size and spin over life, and free/relative/grouped position types.
//! Each live particle is drawn as a textured quad in the system's node
//! space. A texture embedded in the plist (`textureImageData`, base64 of a
//! gzip or zlib image) is decoded by the shared image service and
//! published by the host.
use super::sprite::TexId;
use super::{Content, Runtime};
use crate::math::Vec2;
use crate::node::NodeId;
use crate::plist::{self, Plist};
use anyhow::{Context, Result};
use std::io::Read;

#[derive(Clone, Copy, Debug, Default)]
pub struct Particle {
    pub pos: Vec2,
    pub start_pos: Vec2,
    pub color: [f32; 4],
    pub delta_color: [f32; 4],
    pub size: f32,
    pub delta_size: f32,
    pub rotation: f32,
    pub delta_rotation: f32,
    pub ttl: f32,
    pub dir: Vec2,
    pub radial: f32,
    pub tangential: f32,
    pub angle: f32,
    pub degrees_per_second: f32,
    pub radius: f32,
    pub delta_radius: f32,
}

#[derive(Clone, Debug, Default)]
pub struct System {
    pub total: usize,
    pub particles: Vec<Particle>,
    pub active: bool,
    pub duration: f32,
    pub elapsed: f32,
    pub emit_counter: f32,
    pub emission_rate: f32,
    pub life: f32,
    pub life_var: f32,
    pub angle: f32,
    pub angle_var: f32,
    pub source: Vec2,
    pub pos_var: Vec2,
    pub start_color: [f32; 4],
    pub start_color_var: [f32; 4],
    pub end_color: [f32; 4],
    pub end_color_var: [f32; 4],
    pub start_size: f32,
    pub start_size_var: f32,
    pub end_size: f32,
    pub end_size_var: f32,
    pub start_spin: f32,
    pub start_spin_var: f32,
    pub end_spin: f32,
    pub end_spin_var: f32,
    /// 0 gravity, 1 radius.
    pub mode: i64,
    pub gravity: Vec2,
    pub speed: f32,
    pub speed_var: f32,
    pub radial_accel: f32,
    pub radial_accel_var: f32,
    pub tangential_accel: f32,
    pub tangential_accel_var: f32,
    pub rotation_is_dir: bool,
    pub start_radius: f32,
    pub start_radius_var: f32,
    pub end_radius: f32,
    pub end_radius_var: f32,
    pub rotate_per_second: f32,
    pub rotate_per_second_var: f32,
    /// 0 free, 1 relative, 2 grouped.
    pub position_type: i64,
    pub texture: Option<TexId>,
    pub texture_rect: Option<[f32; 4]>,
    pub additive: bool,
    pub y_flipped: f32,
    pub auto_remove: bool,
    pub random: u64,
}

/// `START_SIZE_EQUAL_TO_END_SIZE`, `START_RADIUS_EQUAL_TO_END_RADIUS`.
const EQUAL: f32 = -1.;

impl System {
    fn rand(&mut self) -> f32 {
        // CCRANDOM_MINUS1_1: uniform in [-1, 1].
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 40) as f32 / (1u64 << 24) as f32 * 2. - 1.
    }

    pub fn with_total(total: usize) -> Self {
        System {
            total,
            active: true,
            duration: -1.,
            y_flipped: 1.,
            random: 0x9e37_79b9_7f4a_7c15,
            start_color: [1.; 4],
            end_color: [1.; 4],
            start_size: 1.,
            end_size: EQUAL,
            ..Default::default()
        }
    }

    pub fn stop(&mut self) {
        self.active = false;
        self.elapsed = self.duration;
        self.emit_counter = 0.;
    }
    pub fn reset(&mut self) {
        self.active = true;
        self.elapsed = 0.;
        for p in &mut self.particles {
            p.ttl = 0.;
        }
    }

    fn init(&mut self, world_origin: Vec2, position: Vec2) -> Particle {
        let mut p = Particle { ttl: (self.life + self.life_var * self.rand()).max(0.), ..Default::default() };
        p.pos = Vec2::new(self.source.x + self.pos_var.x * self.rand(), self.source.y + self.pos_var.y * self.rand());
        let col = |base: [f32; 4], var: [f32; 4], s: &mut Self| -> [f32; 4] {
            let mut c = [0.; 4];
            for k in 0..4 {
                c[k] = (base[k] + var[k] * s.rand()).clamp(0., 1.);
            }
            c
        };
        let start = col(self.start_color, self.start_color_var, self);
        let end = col(self.end_color, self.end_color_var, self);
        p.color = start;
        for k in 0..4 {
            p.delta_color[k] = (end[k] - start[k]) / p.ttl;
        }
        let start_s = (self.start_size + self.start_size_var * self.rand()).max(0.);
        p.size = start_s;
        if self.end_size != EQUAL {
            let end_s = (self.end_size + self.end_size_var * self.rand()).max(0.);
            p.delta_size = (end_s - start_s) / p.ttl;
        }
        let sa = self.start_spin + self.start_spin_var * self.rand();
        let ea = self.end_spin + self.end_spin_var * self.rand();
        p.rotation = sa;
        p.delta_rotation = (ea - sa) / p.ttl;
        p.start_pos = match self.position_type {
            0 => world_origin,
            1 => position,
            _ => Vec2::ZERO,
        };
        let a = (self.angle + self.angle_var * self.rand()).to_radians();
        if self.mode == 0 {
            let s = self.speed + self.speed_var * self.rand();
            p.dir = Vec2::new(a.cos(), a.sin()) * s;
            p.radial = self.radial_accel + self.radial_accel_var * self.rand();
            p.tangential = self.tangential_accel + self.tangential_accel_var * self.rand();
            if self.rotation_is_dir {
                p.rotation = -p.dir.y.atan2(p.dir.x).to_degrees();
            }
        } else {
            let sr = self.start_radius + self.start_radius_var * self.rand();
            let er = self.end_radius + self.end_radius_var * self.rand();
            p.radius = sr;
            p.delta_radius = if self.end_radius == EQUAL { 0. } else { (er - sr) / p.ttl };
            p.angle = a;
            p.degrees_per_second = (self.rotate_per_second + self.rotate_per_second_var * self.rand()).to_radians();
        }
        p
    }

    /// `ParticleSystem::update`; true when an auto-removing system emptied.
    pub fn update(&mut self, dt: f32, world_origin: Vec2, position: Vec2) -> bool {
        if self.active && self.emission_rate > 0. {
            let rate = 1. / self.emission_rate;
            if self.particles.len() < self.total {
                self.emit_counter += dt;
            }
            while self.particles.len() < self.total && self.emit_counter > rate {
                let p = self.init(world_origin, position);
                self.particles.push(p);
                self.emit_counter -= rate;
            }
            self.elapsed += dt;
            if self.duration != -1. && self.duration < self.elapsed {
                self.stop();
            }
        }
        let current = match self.position_type {
            0 => world_origin,
            1 => position,
            _ => Vec2::ZERO,
        };
        let _ = current;
        let mut i = 0;
        while i < self.particles.len() {
            let p = &mut self.particles[i];
            p.ttl -= dt;
            if p.ttl > 0. {
                if self.mode == 0 {
                    let mut radial = Vec2::ZERO;
                    if p.pos.x != 0. || p.pos.y != 0. {
                        let l = p.pos.length();
                        radial = Vec2::new(p.pos.x / l, p.pos.y / l);
                    }
                    let tangential = Vec2::new(-radial.y, radial.x) * p.tangential;
                    let radial = radial * p.radial;
                    let tmp = (radial + tangential + self.gravity) * dt;
                    p.dir = p.dir + tmp;
                    p.pos = p.pos + p.dir * (dt * self.y_flipped);
                } else {
                    p.angle += p.degrees_per_second * dt;
                    p.radius += p.delta_radius * dt;
                    p.pos = Vec2::new(-p.angle.cos() * p.radius, -p.angle.sin() * p.radius * self.y_flipped);
                }
                for k in 0..4 {
                    p.color[k] += p.delta_color[k] * dt;
                }
                p.size = (p.size + p.delta_size * dt).max(0.);
                p.rotation += p.delta_rotation * dt;
                i += 1;
            } else {
                self.particles.swap_remove(i);
                if self.particles.is_empty() && self.auto_remove {
                    return true;
                }
            }
        }
        false
    }

    /// Draw position of a particle in node space.
    pub fn draw_pos(&self, p: &Particle, world_origin: Vec2, position: Vec2) -> Vec2 {
        match self.position_type {
            0 => p.pos - (world_origin - p.start_pos),
            1 => p.pos - (position - p.start_pos),
            _ => p.pos,
        }
    }
}

fn color(d: &Plist, prefix: &str) -> [f32; 4] {
    ["Red", "Green", "Blue", "Alpha"].map(|c| d.num(&format!("{prefix}{c}")) as f32)
}

impl Runtime {
    /// `ParticleSystemQuad::create(plist)` settings.
    pub fn particle_from_plist(&mut self, name: &str) -> Result<(System, Vec2)> {
        let rel = self.files.resolve(name).with_context(|| format!("particle plist not found: {name}"))?;
        let d = plist::parse(&self.files.read_rel(&rel)?).with_context(|| rel.clone())?;
        let mut s = System::with_total(d.num("maxParticles").max(0.) as usize);
        s.angle = d.num("angle") as f32;
        s.angle_var = d.num("angleVariance") as f32;
        s.duration = d.num("duration") as f32;
        let src = d.num("blendFuncSource") as i64;
        let dst = d.num("blendFuncDestination") as i64;
        // GL_ONE = 1, GL_SRC_ALPHA = 770: additive when the destination is GL_ONE.
        s.additive = dst == 1 && (src == 770 || src == 1);
        s.start_color = color(&d, "startColor");
        s.start_color_var = color(&d, "startColorVariance");
        s.end_color = color(&d, "finishColor");
        s.end_color_var = color(&d, "finishColorVariance");
        s.start_size = d.num("startParticleSize") as f32;
        s.start_size_var = d.num("startParticleSizeVariance") as f32;
        s.end_size = d.num("finishParticleSize") as f32;
        s.end_size_var = d.num("finishParticleSizeVariance") as f32;
        let position = Vec2::new(d.num("sourcePositionx") as f32, d.num("sourcePositiony") as f32);
        s.pos_var = Vec2::new(d.num("sourcePositionVariancex") as f32, d.num("sourcePositionVariancey") as f32);
        s.start_spin = d.num("rotationStart") as f32;
        s.start_spin_var = d.num("rotationStartVariance") as f32;
        s.end_spin = d.num("rotationEnd") as f32;
        s.end_spin_var = d.num("rotationEndVariance") as f32;
        s.mode = d.num("emitterType") as i64;
        if s.mode == 0 {
            s.gravity = Vec2::new(d.num("gravityx") as f32, d.num("gravityy") as f32);
            s.speed = d.num("speed") as f32;
            s.speed_var = d.num("speedVariance") as f32;
            s.radial_accel = d.num("radialAcceleration") as f32;
            s.radial_accel_var = d.num("radialAccelVariance") as f32;
            s.tangential_accel = d.num("tangentialAcceleration") as f32;
            s.tangential_accel_var = d.num("tangentialAccelVariance") as f32;
            s.rotation_is_dir = d.get("rotationIsDir").and_then(Plist::bool).unwrap_or(false);
        } else {
            s.start_radius = d.num("maxRadius") as f32;
            s.start_radius_var = d.num("maxRadiusVariance") as f32;
            s.end_radius = d.num("minRadius") as f32;
            s.end_radius_var = d.num("minRadiusVariance") as f32;
            s.rotate_per_second = d.num("rotatePerSecond") as f32;
            s.rotate_per_second_var = d.num("rotatePerSecondVariance") as f32;
        }
        s.life = d.num("particleLifespan") as f32;
        s.life_var = d.num("particleLifespanVariance") as f32;
        s.emission_rate = if s.life > 0. { s.total as f32 / s.life } else { 0. };
        s.y_flipped = d.get("yCoordFlipped").map_or(1., |v| v.f64().unwrap_or(1.)) as f32;
        let dir = rel.rsplit_once('/').map_or(String::new(), |(d, _)| format!("{d}/"));
        let texture_name = d.text("textureFileName").to_owned();
        let leaf = texture_name.rsplit('/').next().unwrap_or("").to_owned();
        let mut texture = None;
        if !texture_name.is_empty() {
            for candidate in [format!("/{dir}{leaf}"), texture_name.clone()] {
                if let Ok(t) = self.add_image(&candidate) {
                    texture = Some(t);
                    break;
                }
            }
        }
        if texture.is_none()
            && let Some(data) = d.get("textureImageData").and_then(Plist::str).filter(|s| !s.is_empty())
        {
            texture = Some(self.embedded_texture(&format!("{rel}#{texture_name}"), data)?);
        }
        s.texture = texture;
        Ok((s, position))
    }

    /// Decodes `textureImageData` and queues its publication.
    fn embedded_texture(&mut self, key: &str, data: &str) -> Result<TexId> {
        if let Some(t) = self.textures.by_key.get(key) {
            return Ok(*t);
        }
        use base64::Engine;
        let clean: String = data.chars().filter(|c| !c.is_whitespace()).collect();
        let raw = base64::engine::general_purpose::STANDARD.decode(clean).context("particle texture base64")?;
        let mut bytes = Vec::new();
        if raw.starts_with(&[0x1f, 0x8b]) {
            flate2::read::GzDecoder::new(&raw[..]).take(64 << 20).read_to_end(&mut bytes).context("particle texture gzip")?;
        } else if flate2::read::ZlibDecoder::new(&raw[..]).take(64 << 20).read_to_end(&mut bytes).is_err() {
            bytes = raw;
        }
        let mut job = self.images.begin_encoded(key, bytes.into()).map_err(|e| anyhow::anyhow!("{key}: {e}"))?;
        let start = std::time::Instant::now();
        let resource = loop {
            match job.poll().map_err(|e| anyhow::anyhow!("{key}: {e}"))? {
                crysirror_core::image_processing::ImageProcessState::Ready(r) => break r,
                crysirror_core::image_processing::ImageProcessState::Failed(e) => anyhow::bail!("{key}: {e}"),
                crysirror_core::image_processing::ImageProcessState::Pending => {
                    anyhow::ensure!(start.elapsed().as_secs() < 20, "{key}: image decode timed out");
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
        };
        let size = resource.size();
        let id = self.add_texture(key.to_owned(), String::new(), size);
        self.publish.push((id, resource));
        Ok(id)
    }
}

/// Steps every running particle system; returns systems to auto-remove.
pub fn update_all(rt: &mut Runtime, dt: f32) -> Result<()> {
    let nodes: Vec<NodeId> = rt.ext.iter().filter(|(_, e)| matches!(e.content, Content::Particles(_))).map(|(n, _)| *n).collect();
    for n in nodes {
        let node = rt.graph.get(n)?;
        if !node.running || rt.scheduler.is_target_paused(u64::from(rt.obj_of(n))) {
            continue;
        }
        let position = node.position;
        let world = rt.graph.convert_to_world_space(n, Vec2::ZERO)?;
        let done = match &mut rt.ext_mut(n)?.content {
            Content::Particles(s) => s.update(dt, world, position),
            _ => false,
        };
        if done {
            rt.auto_remove.push(n);
        }
    }
    Ok(())
}
