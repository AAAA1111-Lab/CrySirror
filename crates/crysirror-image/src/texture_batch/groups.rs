// SPDX-License-Identifier: MPL-2.0
//! Ordered offscreen composites. All sources remain immutable until the
//! complete batch has passed the cancellation fence.
use super::*;
use crate::{ImageSurface, effects::ImageEffect, psd::BlendMode};

pub struct Mask {
    pub size: [u32; 2],
    pub source: Arc<[u8]>,
    pub origin: [f32; 2],
}
impl Mask {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.origin.iter().all(|v| v.is_finite())
                && self.size.iter().all(|n| *n > 0)
                && crate::rgba_len(self.size[0], self.size[1])? == self.source.len(),
            "invalid capture mask"
        );
        Ok(())
    }
    pub(super) fn alpha(&self, x: i32, y: i32) -> u8 {
        let [w, h] = self.size;
        let (u, v) = (x as f32 - self.origin[0], y as f32 - self.origin[1]);
        if u < -0.5 || v < -0.5 || u >= w as f32 - 0.5 || v >= h as f32 - 0.5 {
            return 0;
        }
        let sample = |i: i32, j: i32| {
            let x = i.clamp(0, w as i32 - 1) as usize;
            let y = j.clamp(0, h as i32 - 1) as usize;
            [self.source[4 * (y * w as usize + x) + 3] as f32; 4]
        };
        bilinear_at(u, v, sample)[3].round() as u8
    }
}

pub enum Filter {
    Image(Box<ImageEffect>),
    Lookup(Box<[u8; 256]>),
    Tint {
        rgb: [u8; 3],
        opacity: u8,
        mode: BlendMode,
        operation: Tint,
    },
}
pub enum Tint {
    Mix,
    Replace,
    AddAlpha,
    ScaleSource,
}

pub enum Command {
    Draw(Draw),
    /// Resolve an immutable mesh against the current group's premultiplied
    /// target at this point in the command stream.
    Backdrop(Box<dyn Fn([u32; 2], &[u8], &dyn Fn() -> Result<()>) -> Result<Draw> + Send + Sync>),
    Stencil(Option<(Mask, u8)>),
    Begin,
    Composite {
        mask: Option<Mask>,
        effects: Vec<Filter>,
        opacity: u8,
        blend: Blend,
        clip: Option<[i32; 4]>,
    },
}

impl Filter {
    fn apply(&self, mut img: ImageSurface, check: &dyn Fn() -> Result<()>) -> Result<ImageSurface> {
        if let Self::Image(op) = self {
            let next = img.apply_effect_cancellable(op, check)?;
            ensure!(
                (next.width, next.height) == (img.width, img.height),
                "capture dimensions changed"
            );
            return Ok(next);
        }
        for row in img.rgba.chunks_exact_mut(img.width as usize * 4) {
            check()?;
            for p in row.chunks_exact_mut(4) {
                match self {
                    Self::Lookup(table) => {
                        for c in &mut p[..3] {
                            *c = table[*c as usize];
                        }
                    }
                    Self::Tint {
                        rgb,
                        opacity,
                        mode,
                        operation,
                    } => {
                        let a = u32::from(*opacity);
                        let scale = |x: u8| ((u32::from(x) * a + 127) / 255) as u8;
                        let d = [p[0], p[1], p[2]];
                        let result = match operation {
                            Tint::Replace => rgb.map(scale),
                            Tint::AddAlpha => {
                                std::array::from_fn(|i| (d[i] - scale(d[i])).saturating_add(rgb[i]))
                            }
                            Tint::ScaleSource => {
                                crate::layer_blend::color(*mode, d, rgb.map(scale))
                            }
                            Tint::Mix => {
                                let src = crate::layer_blend::color(*mode, d, *rgb);
                                std::array::from_fn(|i| {
                                    ((u32::from(d[i]) * (255 - a) + u32::from(src[i]) * a + 127)
                                        / 255) as u8
                                })
                            }
                        };
                        p[..3].copy_from_slice(&result);
                    }
                    Self::Image(_) => unreachable!(),
                }
            }
        }
        Ok(img)
    }
}

pub fn render_commands(
    size: [u32; 2],
    clear: [u8; 4],
    commands: &[Command],
    straight: bool,
    check: &dyn Fn() -> Result<()>,
) -> Result<Vec<u8>> {
    let [w, h] = size;
    let len = crate::rgba_len(w, h)?;
    ensure!(
        w > 0 && h > 0 && len <= 64 << 20 && commands.len() <= 2048,
        "texture command budget"
    );
    let mut remaining = 128u64 << 20;
    let mut stack = Vec::new();
    let mut out = clear.repeat(len / 4);
    let mut stencil = None;
    for command in commands {
        check()?;
        let composite;
        let draw = match command {
            Command::Draw(d) => d,
            Command::Backdrop(resolve) => {
                composite = resolve(size, &out, check)?;
                &composite
            }
            Command::Stencil(mask) => {
                if let Some((m, _)) = mask {
                    m.validate()?;
                }
                stencil = mask.as_ref();
                continue;
            }
            Command::Begin => {
                ensure!(
                    stack.len() < 16 && (stack.len() + 2) * len <= 128 << 20,
                    "offscreen stack limit"
                );
                stack.push((out, stencil.take()));
                out = vec![0; len];
                continue;
            }
            Command::Composite {
                mask,
                effects,
                opacity,
                blend,
                clip,
            } => {
                ensure!(effects.len() <= 64, "capture filter limit");
                remaining = remaining
                    .checked_sub((effects.len() + 1) as u64 * (len / 4) as u64)
                    .context("filter pixel limit")?;
                let (parent, old) = stack.pop().context("missing offscreen group")?;
                straight_pixels(&mut out, w, check)?;
                let mut img = ImageSurface {
                    width: w,
                    height: h,
                    rgba: out,
                };
                for effect in effects {
                    img = effect.apply(img, check)?;
                }
                if let Some(m) = mask {
                    m.validate()?;
                    for (y, row) in img.rgba.chunks_exact_mut(w as usize * 4).enumerate() {
                        check()?;
                        for (x, p) in row.chunks_exact_mut(4).enumerate() {
                            p[3] = ((u32::from(p[3]) * u32::from(m.alpha(x as i32, y as i32))
                                + 127)
                                / 255) as u8;
                        }
                    }
                }
                out = parent;
                stencil = old;
                composite = Draw {
                    size,
                    source: img.rgba.into(),
                    matrix: [1., 0., 0., 1., 0., 0.],
                    opacity: *opacity,
                    blend: *blend,
                    clip: *clip,
                };
                &composite
            }
        };
        render_one(size, &mut out, draw, stencil, &mut remaining, check)?;
    }
    ensure!(stack.is_empty(), "unclosed offscreen group");
    if straight {
        straight_pixels(&mut out, w, check)?;
    }
    Ok(out)
}
