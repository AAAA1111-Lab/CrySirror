// SPDX-License-Identifier: MPL-2.0
//! The worker side of the Canvas device: every texture, offscreen and
//! intermediate target lives in one [`World`] owned by the device worker;
//! the VM only records [`Op`]s, in order, against surface ids. Pixel
//! arithmetic is `crysirror_image::gpu_raster`, `mesh2d` and `gl_effect`.
use crysirror_image::{
    ImageSurface,
    gpu_raster::{self, Bound, Primitive, SamplerDesc, State, Target, programs::Program},
    mesh2d,
    texture_batch::gl_effect::{self, Stage},
};
use anyhow::{Context, Result, ensure};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

pub(crate) type Id = u64;
/// A 2D mesh painter (`TVPGpuDrawMesh2D`) given the current target with the
/// Canvas matrix, clip rectangle and stencil clip already applied.
pub(crate) type MeshPainter = dyn Fn(&mut mesh2d::Target, &dyn Fn() -> Result<()>) -> Result<()> + Send + Sync;
pub(crate) type Readback = Arc<Mutex<Option<Vec<u8>>>>;

struct Surf {
    levels: Vec<ImageSurface>,
    stencil: Option<Vec<u8>>,
}
impl Surf {
    fn size(&self) -> [u32; 2] {
        [self.levels[0].width, self.levels[0].height]
    }
}
#[derive(Default)]
pub(crate) struct World {
    surf: HashMap<Id, Surf>,
}

pub(crate) struct DrawOp {
    pub target: Id,
    pub state: State,
    pub primitive: Primitive,
    pub positions: Vec<[f32; 4]>,
    pub varyings: Vec<[f32; 4]>,
    pub indices: Option<Vec<u32>>,
    pub program: Program,
    pub textures: Vec<Option<(Id, SamplerDesc)>>,
}
pub(crate) enum Op {
    /// A new surface with its mip levels (level 0 first).
    Create { id: Id, levels: Vec<ImageSurface> },
    /// Straight RGBA rows into level 0.
    Upload { id: Id, at: [u32; 2], size: [u32; 2], rgba: Vec<u8> },
    Copy { src: Id, from: [u32; 2], dst: Id, to: [u32; 2], size: [u32; 2] },
    Free(Id),
    Clear { target: Id, color: [f32; 4] },
    ClearStencil(Id),
    Draw(Box<DrawOp>),
    Mesh { target: Id, matrix: [f32; 6], clip: Option<[i32; 4]>, stencil_clip: bool, paint: Box<MeshPainter> },
    /// `dst` becomes `src` filtered by the effect stages.
    Effect { src: Id, dst: Id, stages: Vec<Stage>, seed: f32 },
    Read { target: Id, rect: [u32; 4], out: Readback },
}
impl Op {
    /// Bytes the op keeps alive until it runs.
    pub(crate) fn bytes(&self) -> usize {
        match self {
            Op::Create { levels, .. } => levels.iter().map(|l| l.rgba.len()).sum(),
            Op::Upload { rgba, .. } => rgba.len(),
            Op::Draw(d) => d.positions.len() * 32 + d.indices.as_ref().map_or(0, |i| i.len() * 4),
            _ => 64,
        }
    }
}

fn get(w: &World, id: Id) -> Result<&Surf> {
    w.surf.get(&id).with_context(|| format!("GPU surface {id} is not resident"))
}
fn get_mut(w: &mut World, id: Id) -> Result<&mut Surf> {
    w.surf.get_mut(&id).with_context(|| format!("GPU surface {id} is not resident"))
}
fn copy_rect(src: &ImageSurface, from: [u32; 2], dst: &mut ImageSurface, to: [u32; 2], size: [u32; 2]) {
    let w = size[0].min(src.width.saturating_sub(from[0])).min(dst.width.saturating_sub(to[0])) as usize;
    let h = size[1].min(src.height.saturating_sub(from[1])).min(dst.height.saturating_sub(to[1]));
    for y in 0..h {
        let s = ((from[1] + y) * src.width + from[0]) as usize * 4;
        let d = ((to[1] + y) * dst.width + to[0]) as usize * 4;
        dst.rgba[d..d + w * 4].copy_from_slice(&src.rgba[s..s + w * 4]);
    }
}

/// Runs `ops` in order against `world`.
pub(crate) fn run(world: &mut World, ops: Vec<Op>, check: &dyn Fn() -> Result<()>) -> Result<()> {
    for op in ops {
        check()?;
        match op {
            Op::Create { id, levels } => {
                ensure!(!levels.is_empty(), "GPU surface without levels");
                for l in &levels {
                    l.validate()?;
                }
                world.surf.insert(id, Surf { levels, stencil: None });
            }
            Op::Upload { id, at, size, rgba } => {
                let s = get_mut(world, id)?;
                ensure!(rgba.len() == size[0] as usize * size[1] as usize * 4, "GPU upload size");
                let src = ImageSurface { width: size[0], height: size[1], rgba };
                copy_rect(&src, [0, 0], &mut s.levels[0], at, size);
            }
            Op::Copy { src, from, dst, to, size } => {
                let level = get(world, src)?.levels[0].clone();
                copy_rect(&level, from, &mut get_mut(world, dst)?.levels[0], to, size);
            }
            Op::Free(id) => {
                world.surf.remove(&id);
            }
            Op::Clear { target, color } => {
                let px = color.map(|c| (c.clamp(0., 1.) * 255. + 0.5) as u8);
                for p in get_mut(world, target)?.levels[0].rgba.chunks_exact_mut(4) {
                    p.copy_from_slice(&px);
                }
            }
            Op::ClearStencil(id) => {
                let s = get_mut(world, id)?;
                let [w, h] = s.size();
                s.stencil = Some(vec![0; w as usize * h as usize]);
            }
            Op::Draw(d) => draw(world, *d, check)?,
            Op::Mesh { target, matrix, clip, stencil_clip, paint } => {
                let s = get_mut(world, target)?;
                let [w, h] = s.size();
                let plane = s.stencil.get_or_insert_with(|| vec![0; w as usize * h as usize]);
                let clip_plane = stencil_clip.then(|| plane.clone());
                let mut t = mesh2d::Target {
                    width: w,
                    height: h,
                    rgba: &mut s.levels[0].rgba,
                    stencil: Some(plane),
                    matrix,
                    clip,
                    stencil_clip: clip_plane.as_deref().map(|p| (p, 1)),
                };
                paint(&mut t, check)?;
            }
            Op::Effect { src, dst, stages, seed } => {
                let mut level = get(world, src)?.levels[0].clone();
                let mut budget = 256u64 << 20;
                gl_effect::apply(&stages, [level.width, level.height], &mut level.rgba, seed, &mut budget, check)?;
                world.surf.insert(dst, Surf { levels: vec![level], stencil: None });
            }
            Op::Read { target, rect, out } => {
                let s = get(world, target)?;
                let [x, y, w, h] = rect;
                let [tw, th] = s.size();
                ensure!(x + w <= tw && y + h <= th, "capture area outside the target");
                let mut px = Vec::with_capacity(w as usize * h as usize * 4);
                for row in y..y + h {
                    let o = ((row * tw + x) * 4) as usize;
                    px.extend_from_slice(&s.levels[0].rgba[o..o + w as usize * 4]);
                }
                *out.lock().map_err(|_| anyhow::anyhow!("readback lock"))? = Some(px);
            }
        }
    }
    Ok(())
}

fn draw(world: &mut World, d: DrawOp, check: &dyn Fn() -> Result<()>) -> Result<()> {
    // Sampled surfaces are snapshotted when they are also the target.
    let mut owned: Vec<Option<(Vec<ImageSurface>, SamplerDesc)>> = Vec::new();
    for t in &d.textures {
        owned.push(match t {
            Some((id, s)) if *id == d.target => Some((get(world, *id)?.levels.clone(), *s)),
            _ => None,
        });
    }
    let target = world.surf.remove(&d.target).with_context(|| format!("GPU target {} is not resident", d.target))?;
    let result = (|| {
        let mut target = target;
        let bound: Vec<Option<Bound>> = d
            .textures
            .iter()
            .zip(&owned)
            .map(|(t, own)| match (t, own) {
                (_, Some((levels, sampler))) => Ok(Some(Bound { levels, sampler: *sampler })),
                (Some((id, sampler)), None) => Ok(Some(Bound { levels: &get(world, *id)?.levels, sampler: *sampler })),
                (None, None) => Ok(None),
            })
            .collect::<Result<_>>()?;
        let [w, h] = target.size();
        if d.state.stencil != gpu_raster::Stencil::Off && target.stencil.is_none() {
            target.stencil = Some(vec![0; w as usize * h as usize]);
        }
        let surf = &mut target;
        let mut t = Target { width: w, height: h, rgba: &mut surf.levels[0].rgba, stencil: surf.stencil.as_deref_mut() };
        let program = d.program;
        gpu_raster::draw(
            &mut t,
            &d.state,
            d.primitive,
            &d.positions,
            &d.varyings,
            d.indices.as_deref(),
            &|v, dx, dy| gpu_raster::programs::shade(&program, &bound, v, dx, dy),
            check,
        )?;
        Ok::<_, anyhow::Error>(target)
    })();
    match result {
        Ok(t) => {
            world.surf.insert(d.target, t);
            Ok(())
        }
        Err(e) => Err(e),
    }
}
