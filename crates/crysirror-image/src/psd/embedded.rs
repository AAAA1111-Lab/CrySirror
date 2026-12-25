// SPDX-License-Identifier: MPL-2.0
//! PlLd/SoLd and document resource framing, per ag-psd 27.0.0
//! additionalInfo and psd-tools fe4cf82a psd.linked_layer. Offsets refer
//! only to this document. File names and external links are never opened.
use super::*;
use std::ops::Range;

#[derive(Default, Debug, Clone)]
pub(super) struct Resources {
    objects: BTreeMap<String, Range<usize>>,
    pub(super) patterns: BTreeMap<String, Range<usize>>,
    depth: u8,
}

pub(super) fn pascal(c: &mut Cursor<'_>) -> Result<String> {
    let n = c.u8()? as usize;
    Ok(std::str::from_utf8(c.take(n)?)?
        .trim_end_matches('\0')
        .to_owned())
}

#[derive(Clone, Debug)]
pub(super) struct Placement {
    id: String,
    corners: [[f32; 2]; 4],
}

impl Placement {
    fn new(id: String, corners: [[f32; 2]; 4]) -> Result<Self> {
        ensure!(
            !id.is_empty()
                && corners
                    .iter()
                    .flatten()
                    .all(|v| v.is_finite() && v.abs() <= MAX_SIDE as f32),
            "PSD smart object transform"
        );
        Ok(Self { id, corners })
    }

    pub(super) fn legacy(c: &mut Cursor<'_>) -> Result<Self> {
        ensure!(c.key()? == *b"plcL" && c.u32()? == 3, "PSD PlLd version");
        let id = pascal(c)?;
        c.skip(16)?;
        let mut corners = [[0.; 2]; 4];
        for v in corners.iter_mut().flatten() {
            *v = c.f64()? as f32;
        }
        Self::new(id, corners)
    }

    pub(super) fn modern(c: &mut Cursor<'_>) -> Result<Self> {
        ensure!(
            c.key()? == *b"soLD" && matches!(c.u32()?, 4 | 5) && c.u32()? == 16,
            "PSD SoLd version"
        );
        let d = descriptor(c)?;
        let id = d
            .get("Idnt")
            .and_then(Item::text)
            .context("PSD placement ID")?;
        let Some(Item::List(values)) = d.get("nonAffineTransform").or_else(|| d.get("Trnf")) else {
            bail!("PSD placement transform")
        };
        ensure!(values.len() == 8, "PSD placement corners");
        let mut corners = [[0.; 2]; 4];
        for (v, item) in corners.iter_mut().flatten().zip(values) {
            *v = item.number().context("PSD placement coordinate")? as f32;
        }
        Self::new(id, corners)
    }

    pub(super) fn bounds(&self) -> Rect {
        let axis = |i: usize| self.corners.map(|pt| pt[i]);
        let min = |i| axis(i).into_iter().fold(f32::INFINITY, f32::min).floor() as i32;
        let max = |i| axis(i).into_iter().fold(f32::NEG_INFINITY, f32::max).ceil() as i32;
        Rect {
            left: min(0),
            right: max(0),
            top: min(1),
            bottom: max(1),
        }
    }
}

fn linked(c: &mut Cursor<'_>) -> Result<(String, Range<usize>)> {
    let kind = c.key()?;
    let version = c.u32()?;
    ensure!(
        matches!(&kind, b"liFD" | b"liFE") && (1..=8).contains(&version),
        "PSD link kind"
    );
    let id = pascal(c)?;
    let units = c.u32()? as usize;
    c.skip(units.checked_mul(2).context("PSD file name length")?)?;
    c.skip(8)?;
    let size = c.len(true)?;
    if c.u8()? != 0 {
        ensure!(c.u32()? == 16, "PSD open descriptor");
        descriptor(c)?;
    }
    if &kind == b"liFE" {
        ensure!(version >= 3 && c.u32()? == 16, "PSD external preview");
        descriptor(c)?;
        if version > 3 {
            c.skip(16)?;
        }
        c.skip(8)?;
    }
    ensure!(
        size > 0 && size <= crate::MAX_DECODED_BYTES,
        "PSD embedded length"
    );
    let start = c.p;
    c.skip(size)?;
    Ok((id, start..c.p))
}

impl Resources {
    pub(super) fn index(&mut self, key: &[u8; 4], body: &[u8], base: usize) {
        let pattern = matches!(key, b"Patt" | b"Pat2" | b"Pat3");
        if !pattern && !matches!(key, b"lnkD" | b"lnk2" | b"lnk3" | b"lnkE") {
            return;
        }
        let mut c = Cursor::new(body, 0);
        for _ in 0..4096 {
            let Ok(len) = c.len(!pattern) else { break };
            let offset = base + c.p;
            let Ok(record) = c.take(len) else { break };
            let mut r = Cursor::new(record, 0);
            if pattern {
                if let Ok((id, _)) = pattern::header(&mut r) {
                    self.patterns.insert(id, offset..offset + len);
                }
            } else if let Ok((id, range)) = linked(&mut r) {
                self.objects
                    .insert(id, offset + range.start..offset + range.end);
            }
            if c.skip((4 - len % 4) % 4).is_err() {
                break;
            }
        }
    }

    pub(super) fn render(
        &self,
        bytes: &[u8],
        placement: &Placement,
        rect: &Rect,
        budget: &mut u64,
    ) -> Result<Vec<u8>> {
        let range = self
            .objects
            .get(&placement.id)
            .context("PSD smart object has neither cached pixels nor embedded data")?;
        let data = &bytes[range.clone()];
        let source = if data.starts_with(b"8BPS") {
            ensure!(self.depth < 4, "PSD smart object nesting");
            let mut nested = Document::parse(data)?;
            nested.embedded.depth = self.depth + 1;
            let (width, height) = (nested.width, nested.height);
            let cost = u64::from(width) * u64::from(height);
            ensure!(
                cost <= crate::effects::MAX_EFFECT_PIXELS
                    && cost * u64::from(nested.channels) <= 128 << 20,
                "PSD smart object surface"
            );
            *budget = budget
                .checked_sub(cost)
                .context("PSD smart object budget")?;
            let rgba = nested
                .composite_with_budget([0, 0, width, height], budget)?
                .context("empty PSD smart object")?;
            crate::ImageSurface {
                width,
                height,
                rgba,
            }
        } else {
            let image = crate::decode_standard(data)?;
            *budget = budget
                .checked_sub(u64::from(image.width) * u64::from(image.height))
                .context("PSD embedded image budget")?;
            image
        };
        let quad = placement
            .corners
            .map(|[x, y]| [x - rect.left as f32, y - rect.top as f32]);
        Ok(source
            .perspective_into(
                quad,
                [rect.width() as u32, rect.height() as u32],
                &|| Ok(()),
            )?
            .rgba)
    }
}
