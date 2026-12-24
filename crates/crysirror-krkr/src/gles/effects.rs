// SPDX-License-Identifier: MPL-2.0
//! wamsoft/krkrgles 84b98bf21d8be6899c8a8abc4f4acd17f5688463
//! GLES.cpp, GLClip.cpp and GLEffect.cpp command arguments.
use super::*;
use crysirror_image::{
    effects::ImageEffect as E,
    psd::BlendMode as B,
    texture_batch::{Filter, Mask, Tint},
};

fn commands(rt: &Rt, a: &[V], seed: u32) -> Result<Vec<Filter>> {
    let list = rt
        .array_elements(object(a)?)
        .ok_or_else(|| err("effect array"))?;
    if list.len() > 64 {
        return Err(err("filter limit"));
    }
    let mut out = Vec::new();
    for (i, entry) in list.iter().enumerate() {
        let h = entry
            .object_handle()
            .ok_or_else(|| err("effect dictionary"))?;
        let seed = seed.wrapping_add(i as u32);
        let int = |key: &str, default: i32| -> Result<i32> {
            match rt.object_member(h, key) {
                V::Void => Ok(default),
                n => i32::try_from(n.to_integer()?).map_err(err),
            }
        };
        let real = |key: &str, default: f64| -> Result<f64> {
            let v = rt.object_member(h, key);
            if matches!(v, V::Void) {
                return Ok(default);
            }
            let n = v.to_real()?;
            if !n.is_finite() {
                return Err(err("non-finite effect parameter"));
            }
            Ok(n)
        };
        let byte = |key: &str, default: i32| int(key, default).map(|v| v.clamp(0, 255) as u8);
        let cmd = rt.object_member(h, "cmd").to_tjs_string()?;
        let mut count = 1;
        let effect = match cmd.as_str() {
            "grayscale" => E::Grayscale,
            "gamma" => {
                let mut gamma = [1.; 3];
                let mut floor = [0; 3];
                let mut ceiling = [255; 3];
                if !matches!(rt.object_member(h, "value"), V::Void) {
                    gamma = [real("value", 1.)? as f32; 3];
                } else {
                    for (i, c) in ["r", "g", "b"].iter().enumerate() {
                        gamma[i] = real(&format!("{c}gamma"), 1.)? as f32;
                        floor[i] = int(&format!("{c}floor"), 0)?;
                        ceiling[i] = int(&format!("{c}ceil"), 255)?;
                    }
                }
                E::Gamma {
                    gamma,
                    floor,
                    ceiling,
                }
            }
            "light" => E::BrightnessContrast {
                brightness: int("brightness", 0)?,
                contrast: int("contrast", 0)?,
            },
            "lut" => {
                let table = rt
                    .object_member(h, "table")
                    .object_handle()
                    .and_then(|t| rt.array_elements(t))
                    .filter(|v| v.len() == 256)
                    .ok_or_else(|| err("256-entry table required"))?;
                let mut lut = Box::new([0; 256]);
                for (k, v) in table.iter().enumerate() {
                    lut[k] = v.to_integer()?.clamp(0, 255) as u8;
                }
                out.push(Filter::Lookup(lut));
                continue;
            }
            "colorize" => E::Colorize {
                hue: byte("hue", 0)?,
                saturation: byte("sat", int("saturation", 0)?)?,
                blend: real("blend", 1.)?,
            },
            "modulate" => E::HslModulate {
                hue: int("hue", 0)?,
                saturation: int("sat", int("saturation", 0)?)?,
                luminance: int("lum", int("luminance", 0)?)?,
                rect: None,
            },
            "noise" => E::Noise {
                seed,
                amplitude: byte("level", 0)?,
                monochrome: false,
            },
            "generateWhiteNoise" => E::WhiteNoise { seed },
            "overcolor" => {
                let [alpha, r, g, b] = (value(rt, h, "color")? as u32).to_be_bytes();
                let op = int("type", 2)?;
                let mode = match op {
                    1 | 2 | 12 | 13 => B::Normal,
                    3 | 14 => B::LinearDodge,
                    4 | 15 => B::LinearBurn,
                    5 | 16 => B::Multiply,
                    8 | 21 | 22 => B::ColorDodge,
                    9 | 25 => B::Darken,
                    10 | 24 => B::Lighten,
                    11 | 17 => B::Screen,
                    18 => B::Overlay,
                    19 => B::HardLight,
                    20 => B::SoftLight,
                    23 => B::ColorBurn,
                    26 | 27 => B::Difference,
                    28 => B::Exclusion,
                    _ => return Err(err("unknown overcolor operation")),
                };
                let opacity = if matches!(op,3..=5|8..=11) {
                    255
                } else {
                    ((u32::from(alpha) * u32::from(byte("opacity", 255)?) + 127) / 255) as u8
                };
                let operation = match op {
                    1 => Tint::Replace,
                    12 => Tint::AddAlpha,
                    22 | 27 => Tint::ScaleSource,
                    _ => Tint::Mix,
                };
                out.push(Filter::Tint {
                    rgb: [r, g, b],
                    opacity,
                    mode,
                    operation,
                });
                continue;
            }
            "boxBlur" => {
                let r = int("area", int("radius", 1)?)?.clamp(0, 64);
                count = int("iter", 1)?.max(1) as usize;
                E::BoxBlur {
                    rect: None,
                    area: [-r, -r, r, r],
                    alpha_weighted: true,
                }
            }
            "gaussianBlur" => E::GaussianBlur {
                sigma: (real("radius", 1.)?.abs() * 0.5 + 0.25).min(16.) as f32,
            },
            _ => return Err(err(format!("unknown effect {cmd}"))),
        };
        effect.validate().map_err(err)?;
        if out.len() + count > 64 {
            return Err(err("effect iteration limit"));
        }
        out.extend((0..count).map(|_| Filter::Image(Box::new(effect.clone()))));
    }
    if out.len() > 64 {
        return Err(err("filter limit"));
    }
    Ok(out)
}

fn mask(rt: &Rt, a: &[V]) -> Result<Mask> {
    let src = object(a)?;
    let (size, source) = match rt.host().gles.textures.get(&src.0) {
        Some(t) => t.clone(),
        None => crate::province_ex::pixels(rt, src, "GLESAdaptor mask")?,
    };
    Ok(Mask {
        size,
        source,
        origin: [arg(a, 1)?.to_real()? as f32, arg(a, 2)?.to_real()? as f32],
    })
}

pub(super) fn install(rt: &mut Rt, h: H) {
    for name in [
        "beginEffect",
        "endEffect",
        "beginMaskClip",
        "endMaskClip",
        "beginStencilClip",
        "endStencilClip",
    ] {
        rt.register_object_native(h, name, move |rt: &mut Rt, t, a: Vec<V>| {
            let h = this_of(rt, t, name)?;
            let is_mask = name.ends_with("MaskClip");
            let seed = rt.host().now as u32;
            let c = record(rt, h)?;
            if c.draws.len() + c.meshes.len() >= 1024 {
                return Err(err("capture command budget"));
            }
            let mut bytes = 0;
            let cmd = match name {
                "beginMaskClip" | "beginEffect" => {
                    if c.stack.len() >= 16 {
                        return Err(err("group nesting limit"));
                    }
                    c.stack.push(is_mask);
                    Command::Begin
                }
                "beginStencilClip" => {
                    let mask = mask(rt, &a)?;
                    bytes = mask.source.len();
                    Command::Stencil(Some((mask, arg(&a, 3)?.to_integer()?.clamp(1, 255) as u8)))
                }
                "endStencilClip" => Command::Stencil(None),
                _ => {
                    if c.stack.last() != Some(&is_mask) {
                        return Err(err("unbalanced capture group"));
                    }
                    let clip = c.clip;
                    let seed = seed.wrapping_add(c.draws.len() as u32);
                    let blend = blend(value(rt, h, "__blendMode")?)?;
                    let (mask, effects, opacity) = if is_mask {
                        let m = if matches!(a.first(), None | Some(V::Void | V::Null)) {
                            None
                        } else {
                            Some(mask(rt, &a)?)
                        };
                        bytes = m.as_ref().map_or(0, |m| m.source.len());
                        (m, vec![], 255)
                    } else {
                        let opacity = a
                            .get(1)
                            .filter(|v| !matches!(v, V::Void))
                            .map(V::to_integer)
                            .transpose()?
                            .unwrap_or(255)
                            .clamp(0, 255) as u8;
                        (None, commands(rt, &a, seed)?, opacity)
                    };
                    Command::Composite {
                        mask,
                        effects,
                        opacity,
                        blend,
                        clip,
                    }
                }
            };
            let c = record(rt, h)?;
            if bytes + c.bytes > 128 << 20 {
                return Err(err("capture mask budget"));
            }
            c.bytes += bytes;
            if matches!(cmd, Command::Composite { .. }) {
                c.stack.pop();
            }
            c.draws.push(cmd);
            Ok(V::Void)
        });
    }
}
