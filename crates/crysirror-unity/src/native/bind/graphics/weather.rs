// SPDX-License-Identifier: MPL-2.0
//! The Enviro/WeatherMap D3D11 pass used by the 2018 player. Its pixel program
//! synthesizes two coverage channels from five gradient-noise octaves. It
//! samples no input texture, so a null Graphics.Blit source is valid.
use super::*;

use crate::native::world::Kind;
use crysirror_image::gradient_noise::{Axis, GradientPlane};

const FREQUENCIES: [f32; 5] = [1., 2.02, 4.100_599_8, 8.242_206, 16.566_833];

fn axes(uv: f32, wind: f32, offset: f32, speed: f32, tiling: i32) -> [Axis; 5] {
    let coordinate = ((wind * speed * 10. + uv) + offset) * 2. * tiling as f32;
    FREQUENCIES.map(|frequency| Axis::new(coordinate * frequency))
}

fn paint(pixels: &mut Pixels, m: &crate::native::gfx::MaterialData) {
    let speed = m.floats.get("_AnimSpeedScale").copied().unwrap_or(0.);
    let tiling = m.floats.get("_Tiling").copied().unwrap_or(10.) as i32;
    let coverage = m.floats.get("_Coverage").copied().unwrap_or(0.5);
    let wind = m.colors.get("_WindDir").copied().unwrap_or_default();
    let location = m.colors.get("_Location").copied().unwrap_or_default();
    let plane = GradientPlane::shared();
    let w = pixels.width as usize;
    let h = pixels.height as f32;
    let xs: Vec<_> = (0..w)
        .map(|i| {
            axes(
                (i as f32 + 0.5) / w as f32,
                wind.x,
                location.x,
                speed,
                tiling,
            )
        })
        .collect();
    let encode = |v: f32| (255. * v.clamp(0., 1.)).round() as u8;
    let rows = |first: usize, lines: &mut [u8]| {
        for (i, line) in lines.chunks_exact_mut(w * 4).enumerate() {
            let y = axes(
                1. - ((first + i) as f32 + 0.5) / h,
                wind.y,
                location.y,
                speed,
                tiling,
            );
            for (texel, x) in line.chunks_exact_mut(4).zip(&xs) {
                let n = plane.sample(x[0], y[0]) * 2.2
                    + plane.sample(x[1], y[1]) * 1.1
                    + plane.sample(x[2], y[2]) * 0.55
                    + plane.sample(x[3], y[3]) * 0.275
                    + plane.sample(x[4], y[4]) * 0.1375;
                texel.copy_from_slice(&[encode(n * 2. + coverage), 0, encode(n + coverage), 0]);
            }
        }
    };
    if w == 0 {
        return;
    }
    // Rows are independent; bands run on scoped workers where threads exist.
    let height = pixels.rgba.len() / (w * 4);
    let workers = if cfg!(target_family = "wasm") {
        1
    } else {
        std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(16)
    };
    if workers <= 1 || height < 64 {
        rows(0, std::sync::Arc::make_mut(&mut pixels.rgba).as_mut_slice());
        return;
    }
    let band = height.div_ceil(workers);
    std::thread::scope(|scope| {
        for (index, lines) in std::sync::Arc::make_mut(&mut pixels.rgba)
            .chunks_mut(band * w * 4)
            .enumerate()
        {
            let rows = &rows;
            scope.spawn(move || rows(index * band, lines));
        }
    });
}

/// Enviro/ShadowCookie ps_4_0 samples t0.r, then broadcasts
/// mad(-red, cb0[2].x, 1) to all channels. Both images are top-down.
/// The weather source is a linear, single-level render texture.
fn cookie(src: &Pixels, dst: &mut Pixels, intensity: f32, point: bool) -> R<()> {
    let (sw, sh) = (src.width as usize, src.height as usize);
    let (dw, dh) = (dst.width as usize, dst.height as usize);
    let valid = |w: usize, h: usize, size: usize| {
        w > 0 && h > 0 && w.checked_mul(h).and_then(|n| n.checked_mul(4)) == Some(size)
    };
    if !valid(sw, sh, src.rgba.len()) || !valid(dw, dh, dst.rgba.len()) {
        return Err(crate::native::host("invalid shadow cookie extent"));
    }
    let rgba = std::sync::Arc::make_mut(&mut dst.rgba);
    let encode = |r: f32| (255.0 - r * intensity).clamp(0., 255.).round_ties_even() as u8;
    if (sw, sh) == (dw, dh) {
        for (pixel, red) in rgba.chunks_exact_mut(4).zip(src.rgba.iter().step_by(4)) {
            pixel.fill(encode(*red as f32));
        }
        return Ok(());
    }
    let texel = |x: i32, y: i32| {
        let x = x.clamp(0, sw as i32 - 1) as usize;
        let y = y.clamp(0, sh as i32 - 1) as usize;
        [src.rgba[(y * sw + x) * 4] as f32; 4]
    };
    for (y, row) in rgba.chunks_exact_mut(dw * 4).enumerate() {
        let v = (y as f32 + 0.5) * sh as f32 / dh as f32;
        for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
            let u = (x as f32 + 0.5) * sw as f32 / dw as f32;
            let red = if point {
                texel(u as i32, v as i32)[0]
            } else {
                crysirror_image::mip_sampler::bilinear_at(u - 0.5, v - 0.5, texel)[0]
            };
            pixel.fill(encode(red));
        }
    }
    Ok(())
}

/// Match the cooked program as well as its name. A different shader build
/// using the same material properties is not assumed to run the same code.
pub(super) fn try_blit(
    e: &Engine,
    vm: &mut Runtime,
    src: Option<i32>,
    material: Option<i32>,
    target: Option<i32>,
    pass: i32,
) -> R<bool> {
    let (Some(mat), Some(dst)) = (material, target) else {
        return Ok(false);
    };
    if !matches!(pass, -1 | 0) {
        return Ok(false);
    }
    let m = super::super::material::material(e, vm, mat)?;
    let Some(shader) = m.shader else {
        return Ok(false);
    };
    let (vs, ps, shadow) = match e.world()?.obj(shader)?.name.as_str() {
        "Enviro/WeatherMap" => ((420, 0x2e2427f5), (12560, 0x56c987e3), false),
        "Enviro/ShadowCookie" => ((420, 0xeda8725f), (180, 0x1de8ad67), true),
        _ => return Ok(false),
    };
    let known = e.gfx()?.weather_programs.get(&shader).copied();
    let matches = match known {
        Some(known) => known,
        None => {
            let world = e.world()?;
            let known = matches!(&world.obj(shader)?.kind, Kind::Asset(a) if a.fields.as_ref().is_some_and(|f| crate::native::shader_program::matches_pair(f,vs,ps)));
            drop(world);
            e.gfx()?.weather_programs.insert(shader, known);
            known
        }
    };
    if !matches {
        return Ok(false);
    }
    let source = if shadow {
        let Some(id) = src.or_else(|| m.textures.get("_MainTex").and_then(|t| t.texture)) else {
            return Ok(false);
        };
        // PreInit samples a freshly constructed weather RT before the
        // first RenderWeatherMap. Material sampling is its first use.
        if super::super::rendertexture::is_render_texture(e.world()?.obj(id)?.class) {
            super::super::rendertexture::ensure_pixels(e, id)?;
        }
        let Some(src) = super::super::material::pixels(e, id)? else {
            return Ok(false);
        };
        let point =
            super::super::props::get_num(e, id, "m_TextureSettings.m_FilterMode", 1.)? == 0.;
        let intensity = m
            .floats
            .get("_shadowIntensity")
            .copied()
            .or_else(|| e.gfx().ok()?.global_floats.get("_shadowIntensity").copied())
            .unwrap_or(0.);
        Some((src, intensity, point))
    } else {
        None
    };
    super::super::rendertexture::ensure_pixels(e, dst)?;
    let mut gfx = e.gfx()?;
    let revision = gfx.revision();
    let px = gfx
        .textures
        .get_mut(&dst)
        .ok_or_else(|| crate::native::host("missing weather map target"))?;
    if let Some((src, intensity, point)) = source {
        cookie(&src, px, intensity, point)?;
    } else {
        paint(px, &m);
    }
    px.revision = revision;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::gfx::MaterialData;

    #[test]
    fn cookie_red_channel_filter_and_source_ownership() {
        let src = Pixels {
            width: 2,
            height: 1,
            rgba: vec![0, 48, 93, 255, 255, 0, 1, 0].into(),
            revision: 0,
        };
        let mut dst = src.clone();
        cookie(&src, &mut dst, 0.5, false).unwrap();
        assert_eq!(&dst.rgba[..], &[255, 255, 255, 255, 128, 128, 128, 128]);
        assert_eq!(src.rgba[1], 48);
        dst.width = 1;
        dst.rgba = vec![0; 4].into();
        cookie(&src, &mut dst, 1., false).unwrap();
        assert_eq!(&dst.rgba[..], &[128; 4]);
        cookie(&src, &mut dst, 1., true).unwrap();
        assert_eq!(&dst.rgba[..], &[0; 4]);
    }

    #[test]
    fn coverage_pixels_match_the_original_d3d11_program() {
        let mut m = MaterialData::default();
        m.floats.extend([
            ("_AnimSpeedScale".into(), 0.75),
            ("_Tiling".into(), 3.),
            ("_Coverage".into(), 0.4),
        ]);
        m.colors.extend([
            ("_WindDir".into(), Vec4::new(0.06, -0.03, 0., 0.)),
            ("_Location".into(), Vec4::new(-0.25, 0.875, 0., 0.)),
        ]);
        let mut pixels = Pixels {
            width: 4,
            height: 2,
            rgba: vec![255; 32].into(),
            revision: 1,
        };
        paint(&mut pixels, &m);
        // Independent execution of the shipped ps_4_0 instruction stream at
        // the eight pixel centers, including both saturated red values.
        assert_eq!(
            pixels.rgba,
            std::sync::Arc::new(
                [
                    255, 0, 186, 0, 189, 0, 146, 0, 205, 0, 154, 0, 24, 0, 63, 0, 25, 0, 63, 0,
                    252, 0, 177, 0, 228, 0, 165, 0, 255, 0, 198, 0,
                ]
                .to_vec()
            )
        );
    }
}
