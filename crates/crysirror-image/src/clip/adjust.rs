// SPDX-License-Identifier: MPL-2.0
//! FilterLayerInfo and glow modes from the pinned clipparse clipcomposite.cpp.
use super::*;

pub(super) fn glow(dst: &mut [u8], src: &[u8], alpha: u32, dodge: bool) {
    let sa = alpha as f64 / 255.;
    let da = dst[3] as f64 / 255.;
    let out = sa + da * (1. - sa);
    if out == 0. {
        dst.fill(0);
        return;
    }
    for i in 0..3 {
        let b = dst[i] as f64 / 255.;
        let s = src[i] as f64 * sa / 255.;
        let g = if !dodge {
            (b + s).min(1.)
        } else if s >= 1. {
            1.
        } else {
            (b / (1. - s)).min(1.)
        };
        dst[i] = (((1. - da) * s + da * g) * 255. / out).round() as u8;
    }
    dst[3] = (out * 255.).round() as u8;
}

fn hue(p: &mut [u8], degrees: i32) {
    let [r, g, b] = [p[0], p[1], p[2]].map(f64::from);
    let min = r.min(g).min(b);
    let max = r.max(g).max(b);
    let delta = max - min;
    if delta == 0. {
        return;
    }
    let sector = if max == r {
        (g - b) / delta
    } else if max == g {
        (b - r) / delta + 2.
    } else {
        (r - g) / delta + 4.
    };
    let h = (sector + f64::from(degrees) / 60.).rem_euclid(6.);
    let x = min + delta * (1. - (h.rem_euclid(2.) - 1.).abs());
    let rgb = match h as u8 {
        0 => [max, x, min],
        1 => [x, max, min],
        2 => [min, max, x],
        3 => [min, x, max],
        4 => [x, min, max],
        _ => [max, min, x],
    };
    p[..3].copy_from_slice(&rgb.map(|v| v.round() as u8));
}

// The points are Bezier controls, not samples. Walk the same increasing
// parameter grid as clipparse without retaining all 20,001 samples.
fn curve(payload: &[u8], check: &dyn Fn() -> Result<()>) -> Result<[u8; 256]> {
    let count = u16::from_be_bytes(slice(payload, 0, 2)?.try_into()?) as usize;
    ensure!((2..=64).contains(&count), "CLIP tone curve control count");
    let mut coeff = 1.;
    let mut points = Vec::with_capacity(count);
    for (i, p) in slice(payload, 2, count * 4)?.chunks_exact(4).enumerate() {
        if i > 0 {
            coeff *= (count - i) as f64 / i as f64;
        }
        points.push((
            coeff,
            f64::from(u16::from_be_bytes([p[0], p[1]])) / 257.,
            f64::from(u16::from_be_bytes([p[2], p[3]])) / 257.,
        ));
    }
    let mut lut = [0; 256];
    let (_, mut x0, mut y0) = points[0];
    let mut v = 0;
    for k in 1..=20000 {
        if k % 512 == 0 {
            check()?;
        }
        let t = k as f64 / 20000.;
        let (mut x, mut y) = (0., 0.);
        for (i, &(c, a, b)) in points.iter().enumerate() {
            let weight = c * (1. - t).powi((count - i - 1) as i32) * t.powi(i as i32);
            x += weight * a;
            y += weight * b;
        }
        while v < 256 && (v as f64 <= x || k == 20000) {
            let u = if x > x0 {
                ((v as f64 - x0) / (x - x0)).clamp(0., 1.)
            } else {
                0.
            };
            lut[v] = (y0 + u * (y - y0)).round() as u8;
            v += 1;
        }
        (x0, y0) = (x, y);
    }
    Ok(lut)
}

pub(super) fn apply(blob: &[u8], rgba: &mut [u8], check: &dyn Fn() -> Result<()>) -> Result<()> {
    let kind = word(blob, 0)?;
    let data = slice(blob, 8, word(blob, 4)? as usize)?;
    let table = match kind {
        1 => {
            let brightness = word(data, 0)? as i32;
            std::array::from_fn(|i| (i as i32).saturating_add(brightness).clamp(0, 255) as u8)
        }
        3 => curve(data, check)?,
        4 if data.len() >= 12 => {
            let degrees = word(data, 0)? as i32;
            for row in rgba.chunks_mut(65536) {
                check()?;
                for pixel in row.chunks_exact_mut(4) {
                    hue(pixel, degrees);
                }
            }
            return Ok(());
        }
        6 => std::array::from_fn(|i| 255 - i as u8),
        8 => {
            let cutoff = word(data, 0)? as i32;
            std::array::from_fn(|i| if i as i32 >= cutoff { 255 } else { 0 })
        }
        _ => bail!("unsupported or truncated CLIP filter {kind}"),
    };
    for row in rgba.chunks_mut(65536) {
        check()?;
        for p in row.chunks_exact_mut(4) {
            for c in &mut p[..3] {
                *c = table[*c as usize];
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glow_uses_premultiplied_source_and_filters_leave_alpha_intact() -> Result<()> {
        let mut p = [128, 32, 0, 255];
        glow(&mut p, &[255, 0, 0, 128], 128, false);
        assert_eq!(p, [255, 32, 0, 255]);
        glow(&mut p, &[0, 255, 0, 128], 128, true);
        assert_eq!(p, [255, 64, 0, 255]);
        let mut p = [255, 0, 0, 73];
        apply(
            &[
                0, 0, 0, 4, 0, 0, 0, 12, 0, 0, 0, 120, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            &mut p,
            &|| Ok(()),
        )?;
        assert_eq!(p, [0, 255, 0, 73]);
        apply(
            &[
                0, 0, 0, 3, 0, 0, 0, 10, 0, 2, 0, 0, 255, 255, 255, 255, 0, 0,
            ],
            &mut p,
            &|| Ok(()),
        )?;
        assert_eq!(p, [255, 0, 255, 73]);
        assert!(apply(&[0, 0, 0, 3, 0, 0, 0, 10], &mut p, &|| Ok(())).is_err());
        Ok(())
    }
}
