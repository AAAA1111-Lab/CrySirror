// SPDX-License-Identifier: MPL-2.0
//! RGB composite fallback for PSDs without a merged preview. Adjustment
//! records are the 8BIM additional layer data used by libpsd (a2b1f666).
use super::*;

#[derive(Clone, Debug)]
pub(super) enum Adjustment {
    Invert,
    Threshold(u8),
    Posterize(u16),
    Levels(Box<[[u8; 256]; 3]>),
    Brightness(i16, i16),
}
impl Adjustment {
    pub(super) fn parse(key: &[u8; 4], body: &[u8]) -> Result<Option<Self>> {
        let mut c = Cursor::new(body, 0);
        Ok(Some(match key {
            b"nvrt" => Self::Invert,
            b"thrs" => Self::Threshold(u8::try_from(c.u16()?)?),
            b"post" => {
                let n = c.u16()?;
                ensure!((2..=255).contains(&n), "PSD posterize levels");
                Self::Posterize(n)
            }
            b"brit" => Self::Brightness(c.i16()?, c.i16()?),
            b"levl" => {
                ensure!(c.u16()? == 2, "PSD levels version");
                let mut curve = || -> Result<[u8; 256]> {
                    let (lo, hi, out_lo, out_hi, gamma) =
                        (c.u16()?, c.u16()?, c.u16()?, c.u16()?, c.u16()?);
                    ensure!(
                        lo < hi && hi <= 255 && out_lo <= 255 && out_hi <= 255 && gamma > 0,
                        "PSD levels parameters"
                    );
                    Ok(std::array::from_fn(|i| {
                        let t = ((i as f64 - lo as f64) / (hi - lo) as f64)
                            .clamp(0., 1.)
                            .powf(100. / gamma as f64);
                        (out_lo as f64 + t * (out_hi as f64 - out_lo as f64)).round() as u8
                    }))
                };
                let master = curve()?;
                let channels = [curve()?, curve()?, curve()?];
                Self::Levels(Box::new(
                    channels.map(|table| table.map(|i| master[i as usize])),
                ))
            }
            _ => return Ok(None),
        }))
    }
    fn apply(&self, rgb: [u8; 3]) -> [u8; 3] {
        match self {
            Self::Invert => rgb.map(|v| 255 - v),
            Self::Threshold(n) => {
                let [r, g, b] = rgb.map(u32::from);
                [if (299 * r + 587 * g + 114 * b + 500) / 1000 >= u32::from(*n) {
                    255
                } else {
                    0
                }; 3]
            }
            Self::Posterize(n) => rgb.map(|v| {
                let steps = u32::from(n - 1);
                (((u32::from(v) * steps + 127) / 255 * 255 + steps / 2) / steps) as u8
            }),
            Self::Levels(t) => std::array::from_fn(|i| t[i][rgb[i] as usize]),
            Self::Brightness(b, c) => {
                let slope = ((1. + f64::from(*c).clamp(-100., 99.99) / 100.)
                    * std::f64::consts::FRAC_PI_4)
                    .tan();
                rgb.map(|v| {
                    let value = f64::from(v) / 255.;
                    let offset = if *b < 0 { value } else { 1. - value } * f64::from(*b) / 100.;
                    (((value + offset - 0.5) * slope + 0.5) * 255.).round() as u8
                })
            }
        }
    }
}
impl Document {
    /// Crop the author's composite, or render a flat RGB layer stack when
    /// no preview was saved. Never apply an adjustment to the preview twice.
    pub fn composite_region(&self, [x, y, w, h]: [u32; 4]) -> Result<Option<Vec<u8>>> {
        ensure!(
            w > 0
                && h > 0
                && x.checked_add(w).is_some_and(|v| v <= self.width)
                && y.checked_add(h).is_some_and(|v| v <= self.height),
            "PSD composite region"
        );
        if let Some(all) = self.merged_rgba()? {
            if [w, h] == [self.width, self.height] {
                return Ok(Some(all));
            }
            let mut dst = Vec::with_capacity((w * h * 4) as usize);
            for row in y..y + h {
                let start = ((row * self.width + x) * 4) as usize;
                dst.extend_from_slice(&all[start..start + w as usize * 4]);
            }
            return Ok(Some(dst));
        }
        if self.layers.is_empty() {
            return Ok(None);
        }
        ensure!(self.color_mode == MODE_RGB, "PSD fallback requires RGB");
        check_size(w, h)?;
        let mut dst = vec![0u8; (w * h * 4) as usize];
        let mut budget = MAX_PIXELS;
        for (index, l) in self.layers.iter().enumerate() {
            if !l.visible() || l.opacity == 0 {
                continue;
            }
            ensure!(
                l.clipping == 0 && l.blend_mode == BlendMode::Normal && l.parent.is_none(),
                "unsupported PSD fallback blend or group"
            );
            let alpha = (u32::from(l.opacity) * u32::from(l.fill_opacity) + 127) / 255;
            match l.layer_type {
                LayerType::Adjust => {
                    budget = budget
                        .checked_sub(u64::from(w) * u64::from(h))
                        .context("PSD adjustment budget")?;
                    let op = l
                        .adjustment
                        .as_ref()
                        .context("unsupported PSD adjustment")?;
                    let mask = if l.mask.present && !l.mask.disabled() && l.has_mask_channel() {
                        Some(self.layer_rgba(index, ImageMode::Mask)?)
                    } else {
                        None
                    };
                    for (i, px) in dst.chunks_exact_mut(4).enumerate() {
                        if px[3] == 0 {
                            continue;
                        }
                        let weight = if let Some((rect, data)) = &mask {
                            let mx = i64::from(x + i as u32 % w) - i64::from(rect.left);
                            let my = i64::from(y + i as u32 / w) - i64::from(rect.top);
                            let m = if mx >= 0
                                && mx < i64::from(rect.width())
                                && my >= 0
                                && my < i64::from(rect.height())
                            {
                                data[((my * rect.width() as i64 + mx) * 4) as usize]
                            } else {
                                l.mask.default_color
                            };
                            (alpha * u32::from(m) + 127) / 255
                        } else {
                            alpha
                        };
                        let color = op.apply([px[0], px[1], px[2]]);
                        for (d, v) in px.iter_mut().zip(color) {
                            *d = ((u32::from(*d) * (255 - weight) + u32::from(v) * weight + 127)
                                / 255) as u8
                        }
                    }
                }
                LayerType::Normal => {
                    budget = budget
                        .checked_sub(l.rect.width() as u64 * l.rect.height() as u64)
                        .context("PSD layer budget")?;
                    let (r, src) = self.layer_rgba(index, ImageMode::MaskedImage)?;
                    for row in r.top.max(y as i32)..r.bottom.min((y + h) as i32) {
                        for col in r.left.max(x as i32)..r.right.min((x + w) as i32) {
                            let s = (((row - r.top) * r.width() + col - r.left) * 4) as usize;
                            let d = (((row as u32 - y) * w + col as u32 - x) * 4) as usize;
                            let a = (u32::from(src[s + 3]) * alpha + 127) / 255;
                            let b = (u32::from(dst[d + 3]) * (255 - a) + 127) / 255;
                            if a > 0 {
                                for j in 0..3 {
                                    dst[d + j] = ((u32::from(src[s + j]) * a
                                        + u32::from(dst[d + j]) * b
                                        + (a + b) / 2)
                                        / (a + b))
                                        as u8;
                                }
                                dst[d + 3] = (a + b) as u8;
                            }
                        }
                    }
                }
                _ => anyhow::bail!("unsupported PSD fallback layer type"),
            }
        }
        Ok(Some(dst))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adjustment_tables() {
        for (key, data, expected) in [
            (b"nvrt", &[][..], [245, 105, 5]),
            (b"thrs", &[0, 90][..], [255; 3]),
            (b"post", &[0, 2][..], [0, 255, 255]),
            (b"brit", &[0, 0, 0, 0][..], [10, 150, 250]),
        ] {
            assert_eq!(
                Adjustment::parse(key, data)
                    .unwrap()
                    .unwrap()
                    .apply([10, 150, 250]),
                expected
            );
        }
        let mut levels = vec![0, 2];
        for _ in 0..4 {
            levels.extend_from_slice(&[0, 0, 0, 255, 0, 0, 0, 255, 0, 100]);
        }
        assert_eq!(
            Adjustment::parse(b"levl", &levels)
                .unwrap()
                .unwrap()
                .apply([10, 150, 250]),
            [10, 150, 250]
        );
    }
}
