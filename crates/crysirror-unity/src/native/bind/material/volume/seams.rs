// SPDX-License-Identifier: MPL-2.0
//! Adjacent face texels share a direction at an edge. Group them using
//! integer face coordinates so corners are averaged once across three faces.
use super::*;
use crate::native::math::f32_arg;
fn direction(face: usize, x: i32, y: i32, r: i32) -> [i32; 3] {
    match face {
        0 => [r, y, -x],
        1 => [-r, y, x],
        2 => [x, r, -y],
        3 => [x, -r, y],
        4 => [x, y, r],
        _ => [-x, y, -r],
    }
}
fn smooth(pixels: &mut [Pixel], n: usize, width: usize) {
    use std::collections::HashMap;
    let mut groups = HashMap::<[i32; 3], Vec<usize>>::new();
    for ring in 0..width.min(n.div_ceil(2)) {
        groups.clear();
        let span = n - 1 - 2 * ring;
        for face in 0..6 {
            for row in 0..=span {
                let step = if row == 0 || row == span { 1 } else { span };
                for col in (0..=span).step_by(step) {
                    let d = direction(
                        face,
                        (2 * col) as i32 - span as i32,
                        (2 * row) as i32 - span as i32,
                        span as i32,
                    );
                    groups
                        .entry(d)
                        .or_default()
                        .push((face * n + row + ring) * n + col + ring);
                }
            }
        }
        for ids in groups.values() {
            let sum: [usize; 4] =
                std::array::from_fn(|c| ids.iter().map(|&i| pixels[i][c] as usize).sum());
            let scale = (width - ring) as f32 / width as f32;
            for &i in ids {
                for c in 0..4 {
                    let base = pixels[i][c] as f32;
                    pixels[i][c] =
                        (base + (sum[c] as f32 / ids.len() as f32 - base) * scale).round() as u8;
                }
            }
        }
    }
}
fn blend(a: &Volume, b: &Volume, weight: f32) -> R<Option<Volume>> {
    let [w, h, d] = a.dims;
    if a.dims != b.dims || d != 6 || w != h || !weight.is_finite() {
        return Ok(None);
    }
    let levels = a.published.len().min(b.published.len());
    let mut out = Volume::with_kind([w as i32, h as i32, 6], 4, levels as i32, true)?;
    let t = weight.clamp(0., 1.);
    for mip in 0..levels {
        let (Some(left), Some(right)) = (&a.published[mip], &b.published[mip]) else {
            if mip == 0 {
                return Ok(None);
            }
            out.apply(true, false)?;
            return Ok(Some(out));
        };
        let mut buf = Vec::new();
        buf.try_reserve_exact(left.len())
            .map_err(|_| host("cubemap blend allocation"))?;
        for (l, r) in left.iter().zip(right.iter()) {
            buf.push(std::array::from_fn(|i| {
                (l[i] as f32 + (r[i] as f32 - l[i] as f32) * t).round() as u8
            }))
        }
        out.write(mip as i32, buf)?;
    }
    out.apply(false, false)?;
    Ok(Some(out))
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(vm, e, CUBE, &["SmoothEdges"], 1, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        let width = usize::try_from(a[1].as_i32()?)
            .map_err(|_| host("negative cubemap smoothing width"))?;
        let mut g = e.gfx()?;
        let v = g
            .volumes
            .get_mut(&id)
            .ok_or_else(|| host("missing cubemap data"))?;
        let (_, dims) = v.level(0)?;
        if dims[2] != 6 || dims[0] != dims[1] {
            return Err(host("expected square cubemap faces"));
        }
        for (mip, level) in v.edits.iter_mut().enumerate() {
            if let Some(p) = level {
                smooth(
                    Arc::make_mut(p).as_mut_slice(),
                    (dims[0] >> mip).max(1),
                    width,
                );
            }
        }
        Ok(None)
    });
    on(
        vm,
        e,
        "UnityEngine.ReflectionProbe",
        &["BlendCubemap"],
        4,
        true,
        |e, _, a| {
            let (Some(left), Some(right), Some(target)) = ({
                let w = e.world()?;
                (w.try_id(&a[0]), w.try_id(&a[1]), w.try_id(&a[3]))
            }) else {
                return Ok(boolean(false));
            };
            let (w, h) = super::super::texture_size(e, target)?;
            if props::get_num(e, target, "m_Dimension", 2.)? != 3. || w != h {
                return Ok(boolean(false));
            }
            let mut g = e.gfx()?;
            let (Some(l), Some(r)) = (g.volumes.get(&left), g.volumes.get(&right)) else {
                return Ok(boolean(false));
            };
            if l.dims[0] != w as usize {
                return Ok(boolean(false));
            }
            let Some(out) = blend(l, r, f32_arg(&a[2])?)? else {
                return Ok(boolean(false));
            };
            g.volumes.insert(target, out);
            g.texture_updated(target);
            Ok(boolean(true))
        },
    );
}
#[test]
fn corner_average_and_face_interpolation() -> anyhow::Result<()> {
    let mut pixels = (0..6u8)
        .flat_map(|f| vec![[30 * f; 4]; 25])
        .collect::<Vec<_>>();
    smooth(&mut pixels, 5, 1);
    assert_eq!(pixels[12], [0; 4]);
    // +X left edge meets +Z right edge; its lower corner also meets -Y.
    assert_eq!(pixels[10], [60; 4]);
    assert_eq!(pixels[10], pixels[114]);
    assert_eq!(pixels[0], [70; 4]);
    let mut a = Volume::with_kind([2, 2, 6], 4, -1, true)?;
    let mut b = Volume::with_kind([2, 2, 6], 4, -1, true)?;
    a.write(0, vec![[10; 4]; 24])?;
    a.apply(true, true)?;
    b.write(0, vec![[90; 4]; 24])?;
    b.apply(true, true)?;
    let out = blend(&a, &b, 0.25)?.unwrap();
    assert_eq!(out.read_slice(1, 5)?, vec![[30; 4]]);
    Ok(())
}
