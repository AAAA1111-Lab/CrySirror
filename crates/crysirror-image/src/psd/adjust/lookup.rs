// SPDX-License-Identifier: MPL-2.0
//! 8BIM phfl and clrL. Layouts follow psd-tools fe4cf82a and the ag-psd
//! 27.0.0 additionalInfo handlers. Never resolve file names from a PSD.
use super::*;

fn lab(l: f32, a: f32, b: f32) -> [f32; 3] {
    // Lab to D50 XYZ, then D50-adapted sRGB.
    let f = |v: f32| {
        if v > 6. / 29. {
            v * v * v
        } else {
            (v - 4. / 29.) * 108. / 841.
        }
    };
    let t = (l + 16.) / 116.;
    let (x, y, z) = (0.96422 * f(t + a / 500.), f(t), 0.82521 * f(t - b / 200.));
    [
        3.133856 * x - 1.616867 * y - 0.490615 * z,
        -0.978768 * x + 1.916142 * y + 0.033454 * z,
        0.071945 * x - 0.228991 * y + 1.405243 * z,
    ]
    .map(|v| {
        let v = v.clamp(0., 1.);
        if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        }
    })
}

pub(super) fn photo(c: &mut Cursor<'_>) -> Result<Option<Adjustment>> {
    if c.u16()? != 2 {
        return Ok(None);
    }
    let space = c.u16()?;
    let channels = [c.u16()?, c.u16()?, c.u16()?, c.u16()?];
    let [x, y, z, k] = channels.map(|n| n as f32 / 65535.);
    let filter = match space {
        0 => [x, y, z],
        1 => [0., 4., 2.].map(|offset| {
            let phase = (x * 6. + offset) % 6.;
            z * (1. - y * phase.min(4. - phase).clamp(0., 1.))
        }),
        2 => [x * k, y * k, z * k],
        7 => lab(
            channels[0] as f32 / 100.,
            channels[1] as i16 as f32 / 100.,
            channels[2] as i16 as f32 / 100.,
        ),
        8 => [(channels[0] as f32 / 10000.).min(1.); 3],
        _ => return Ok(None),
    };
    let density = c.u32()?.min(100) as f32 / 100.;
    let keep = c.u8()? != 0;
    // Approximate transmissive glass by attenuating each channel. Reuse
    // the color-balance luminosity policy after the per-channel transfer.
    let lut = filter
        .map(|f| std::array::from_fn(|i| (i as f32 * (1. - density * (1. - f))).round() as u8));
    Ok(Some(Adjustment::Balance(Box::new(lut), keep)))
}

#[derive(Clone, Debug)]
pub(in crate::psd) struct Cube {
    side: usize,
    samples: Vec<[f32; 3]>,
    min: [f32; 3],
    max: [f32; 3],
    reverse: bool,
}
pub(super) fn lookup(c: &mut Cursor<'_>) -> Result<Option<Adjustment>> {
    if c.u16()? != 1 || c.u32()? != 16 || c.rest() > 32 << 20 {
        return Ok(None);
    }
    let Ok(d) = descriptor(c) else {
        return Ok(None);
    };
    let Some(Item::Raw(bytes)) = d.get("LUT3DFileData") else {
        return Ok(None);
    };
    if matches!(d.get("LUTFormat"),Some(Item::Enum(t)) if t!="LUTFormatCUBE") {
        return Ok(None);
    }
    let reversed = |key| matches!(d.get(key),Some(Item::Enum(t)) if t=="bgrOrder");
    Ok(
        Cube::parse(bytes, reversed("dataOrder"), reversed("tableOrder"))
            .map(|v| Adjustment::Lookup(std::sync::Arc::new(v))),
    )
}
fn triple(mut words: std::str::SplitAsciiWhitespace<'_>) -> Option<[f32; 3]> {
    let mut values = [0f32; 3];
    for v in &mut values {
        *v = words.next()?.parse().ok()?;
        if !v.is_finite() {
            return None;
        }
    }
    words.next().is_none().then_some(values)
}
impl Cube {
    fn parse(bytes: &[u8], data_bgr: bool, reverse: bool) -> Option<Self> {
        let text = std::str::from_utf8(bytes)
            .ok()?
            .trim_start_matches('\u{feff}')
            .trim_end_matches('\0');
        let mut cube = Self {
            side: 0,
            samples: Vec::new(),
            min: [0.; 3],
            max: [1.; 3],
            reverse,
        };
        for line in text.lines() {
            let line = line.split('#').next()?.trim();
            let mut words = line.split_ascii_whitespace();
            match words.next() {
                None | Some("TITLE") => continue,
                Some("LUT_3D_SIZE") if cube.side == 0 => {
                    cube.side = words.next()?.parse().ok()?;
                    if !(2..=100).contains(&cube.side) || words.next().is_some() {
                        return None;
                    }
                }
                Some("DOMAIN_MIN") => cube.min = triple(words)?,
                Some("DOMAIN_MAX") => cube.max = triple(words)?,
                Some("LUT_3D_INPUT_RANGE") => {
                    cube.min = [words.next()?.parse().ok()?; 3];
                    cube.max = [words.next()?.parse().ok()?; 3];
                    if words.next().is_some() {
                        return None;
                    }
                }
                _ => {
                    if cube.samples.len() >= cube.side.pow(3) {
                        return None;
                    }
                    let mut v = triple(line.split_ascii_whitespace())?;
                    if data_bgr {
                        v.swap(0, 2)
                    }
                    cube.samples.push(v);
                }
            }
        }
        if cube.side == 0
            || cube.samples.len() != cube.side.pow(3)
            || (0..3).any(|i| {
                let range = cube.max[i] - cube.min[i];
                !range.is_finite() || range <= 0.
            })
        {
            return None;
        }
        Some(cube)
    }
    pub(super) fn apply(&self, rgb: [u8; 3]) -> [u8; 3] {
        let n = self.side;
        let mut point = std::array::from_fn::<_, 3, _>(|i| {
            ((rgb[i] as f32 / 255. - self.min[i]) / (self.max[i] - self.min[i])).clamp(0., 1.)
                * (n - 1) as f32
        });
        if self.reverse {
            point.swap(0, 2)
        }
        let [r, g, b] = point.map(|x| (x as usize).min(n - 2));
        let [x, y, z] = [
            point[0] - r as f32,
            point[1] - g as f32,
            point[2] - b as f32,
        ];
        let base = (b * n + g) * n + r;
        let mix = |a: f32, b: f32, t: f32| a * (1. - t) + b * t;
        std::array::from_fn(|ch| {
            let row = |i: usize| mix(self.samples[i][ch], self.samples[i + 1][ch], x);
            let plane = |i| mix(row(i), row(i + n), y);
            (255. * mix(plane(base), plane(base + n * n), z).clamp(0., 1.)).round() as u8
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_cube_descriptor_and_boundary_samples() -> Result<()> {
        let text=b"TITLE \"invert red\"\nLUT_3D_SIZE 2\n1 0 0\n0 0 0\n1 1 0\n0 1 0\n1 0 1\n0 0 1\n1 1 1\n0 1 1\n";
        let mut body = vec![0, 1, 0, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0, 0];
        body.extend(b"null");
        body.extend(1u32.to_be_bytes());
        body.extend(13u32.to_be_bytes());
        body.extend(b"LUT3DFileDatatdta");
        body.extend((text.len() as u32).to_be_bytes());
        body.extend(text);
        let op = Adjustment::parse(b"clrL", &body)?.unwrap();
        assert_eq!(op.apply([255, 255, 0]), [0, 255, 0]);
        assert_eq!(op.apply([100, 75, 239]), [155, 75, 239]);
        assert!(Cube::parse(&text[..text.len() - 4], false, false).is_none());
        assert!(Cube::parse(b"LUT_3D_SIZE 10000", false, false).is_none());
        Ok(())
    }
    #[test]
    fn photo_density_and_lab_neutral() -> Result<()> {
        let mut bytes = [0, 2, 0, 0, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 50, 0];
        assert_eq!(
            Adjustment::parse(b"phfl", &bytes)?.unwrap().apply([200; 3]),
            [200, 100, 100]
        );
        bytes[3] = 7;
        bytes[4..6].copy_from_slice(&10000u16.to_be_bytes());
        assert_eq!(
            Adjustment::parse(b"phfl", &bytes)?.unwrap().apply([200; 3]),
            [200; 3]
        );
        assert!(Adjustment::parse(b"phfl", &bytes[..16]).is_err());
        Ok(())
    }
}
