// SPDX-License-Identifier: MPL-2.0
//! RLD v1 image-backed cmdBillboard surfaces. The host owns the image and composition.
use crate::branch::number;
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::HostServices,
    state::ClientId,
};
use serde_json::{Value, json};

#[derive(Debug, PartialEq)]
pub(super) struct Surface {
    pub slot: u8,
    pub asset: String,
    pub origin: [i32; 2],
    pub level: u8,
}

/// cmdBillboard source 1 (UxAdvSystem::billboard 0x36390): a w×h surface
/// filled with one palette entry set to the record's COLORREF. Negative
/// sizes take the view's. Effect 9 fades channel 8 to the level over the
/// time (a zero time shows at once), 519 shows at level 0, others show
/// at the level.
#[derive(Debug, PartialEq)]
pub(super) struct Solid {
    pub slot: u8,
    pub origin: [i32; 2],
    pub size: [i32; 2],
    pub rgb: [u8; 3],
    pub level: u8,
    pub fade: Option<u32>,
    /// Surface property bits 0..1: an alpha plane cleared to 0.
    pub transparent: bool,
}

impl Solid {
    pub fn with_transparency(mut self, transparent: bool) -> Self {
        self.transparent = transparent;
        self
    }
    pub fn parse(raw: &[u8], extended: bool) -> Result<Self> {
        Self::parse_slots(raw, extended, 127)
    }
    /// `slots` bounds the native layer index (v1 127, 2011 208).
    pub fn parse_slots(raw: &[u8], extended: bool, slots: u8) -> Result<Self> {
        let count = if extended { 27 } else { 26 };
        let fields: Vec<_> = raw.splitn(count, |b| *b == b',').collect();
        ensure!(fields.len() == count, "short ExHibit solid billboard definition");
        let n = |i: usize| number(fields[i]);
        let text = fields[if extended { 21 } else { 20 }];
        ensure!(
            n(0)? == 1 && n(17)? == -1 && n(18)? == 0 && (!extended || n(19)? == 0)
                && (text.is_empty() || text == b"-1"),
            "unsupported ExHibit solid billboard properties"
        );
        let slot = u8::try_from(n(1)?).ok().filter(|s| *s < slots).context("unsupported ExHibit billboard layer")?;
        let color = n(3)?;
        ensure!((0..=0xff_ffff).contains(&color), "unsupported ExHibit billboard colour");
        let [r, g, b, _] = color.to_le_bytes();
        let origin = [n(4)?, n(5)?];
        ensure!(origin.iter().all(|v| (-32768..=32767).contains(v)), "unsupported ExHibit billboard encoded coordinates");
        let ms = u32::try_from(n(8)?).context("negative ExHibit billboard time")?;
        let level = u8::try_from(n(10)?).ok().filter(|l| *l <= 16).context("unsupported ExHibit billboard level")?;
        let effect = if ms == 0 && n(9)? == 9 { 1 } else { n(9)? };
        let (level, fade) = match effect {
            9 => (level, Some(ms)),
            519 => (0, None),
            _ => (level, None),
        };
        Ok(Self { slot, origin, size: [n(6)?, n(7)?], rgb: [r, g, b], level, fade, transparent: false })
    }
}

impl Surface {
    pub fn image_csv(raw: &[u8], extended: bool) -> Result<Self> {
        Self::image_csv_slots(raw, extended, 127)
    }
    pub fn image_csv_slots(raw: &[u8], extended: bool, slots: u8) -> Result<Self> {
        // splitParam preserves the final font descriptor (it has its own commas).
        let count = if extended { 27 } else { 26 };
        let fields: Vec<_> = raw.splitn(count, |b| *b == b',').collect();
        ensure!(fields.len() == count, "short ExHibit billboard definition");
        let n = |i: usize| number(fields[i]);
        let path_at = if extended { 20 } else { 19 };
        ensure!(n(0)? == 2, "unsupported ExHibit billboard source");
        let slot = n(1)?;
        ensure!(
            (0..i32::from(slots)).contains(&slot),
            "unsupported ExHibit billboard layer {slot}"
        );
        ensure!(
            n(17)? == -1 && n(18)? == 0 && (!extended || n(19)? == 0) && n(11)? == 0 && n(12)? == 0,
            "unsupported ExHibit billboard surface properties or relative positioning"
        );
        let text = fields[path_at + 1];
        ensure!(
            text.is_empty() || text == b"-1",
            "unsupported ExHibit billboard text"
        );
        let origin = [n(4)?, n(5)?];
        ensure!(
            origin.iter().all(|v| (-32768..=32767).contains(v)),
            "unsupported ExHibit billboard encoded coordinates"
        );
        let effect = n(9)?;
        let level = match effect {
            519 => 0,
            255 => u8::try_from(n(10)?)
                .ok()
                .filter(|n| *n <= 16)
                .context("unsupported ExHibit billboard blend level")?,
            _ => anyhow::bail!("unsupported ExHibit billboard effect {effect}"),
        };
        let asset = std::str::from_utf8(fields[path_at])?.replace('\\', "/");
        Ok(Self {
            slot: slot as u8,
            asset: VfsPath::new(Mount::Asset, &asset)?.relative().to_owned(),
            origin,
            level,
        })
    }
    /// cmdBillboard source 2 from the 2011/late field layout (after
    /// billboard_2011): the image file; effect 9 fades in to the field-10
    /// level over field 8, 1 and 255 show at once, 519 defines it hidden.
    /// The fade is returned as (milliseconds, target level).
    pub fn image_csv_2011(raw: &[u8], slots: u8) -> Result<(Self, Option<(u32, u8)>)> {
        let fields: Vec<_> = raw.splitn(27, |b| *b == b',').collect();
        ensure!(fields.len() == 27, "short ExHibit billboard definition");
        let n = |i: usize| number(fields[i]);
        let ms = n(8)?;
        let effect = n(9)?;
        ensure!(matches!(effect, 1 | 9 | 255 | 519), "unsupported ExHibit billboard effect {effect}");
        let level = u8::try_from(n(10)?).ok().filter(|l| *l <= 16).context("unsupported ExHibit billboard blend level")?;
        let fade = (effect == 9 && ms > 0).then(|| (ms as u32, level));
        let initial = if effect == 519 || fade.is_some() { 0 } else { level };
        // The ordinary parser admits only effects 255/519; pin the start level.
        let mut normal: Vec<Vec<u8>> = fields.iter().map(|f| f.to_vec()).collect();
        normal[9] = b"255".to_vec();
        normal[10] = initial.to_string().into_bytes();
        // Field 12 is the billboard parameter every 2011/late record and
        // cmdExitFaceUp pass as -2; the CG and solid paths ignore it too.
        ensure!(matches!(n(12)?, -2 | 0), "unsupported ExHibit billboard relative positioning");
        normal[12] = b"0".to_vec();
        let surface = Self::image_csv_slots(&normal.join(&b","[..]), true, slots)?;
        Ok((surface, fade))
    }

    fn layer(&self, [width, height]: [u32; 2], asset: &str) -> Value {
        json!({"id":256 + u32::from(self.slot),"order":[2,self.slot],
            "rect":[self.origin[0],self.origin[1],width,height],
            "opacity":self.level.saturating_mul(16),
            "paint":{"kind":"image","asset":asset}})
    }
    pub fn put(
        &self,
        host: &mut dyn HostServices,
        client: ClientId,
        size: [u32; 2],
        asset: &str,
    ) -> Result<()> {
        let layer = self.layer(size, asset);
        host.submit_engine(
            client,
            1,
            &serde_json::to_vec(&json!({"layers":[{"op":"put","layer":layer}]}))?,
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fields(slot: i32, x: i32, effect: i32, level: i32) -> String {
        format!(
            "2,{slot},0,0,{x},40,123,456,400,{effect},{level},0,0,0,0,0,0,-1,0,0,res\\sprite.gyu,-1,0,0,0,0,font,0,400"
        )
    }
    #[test]
    fn hidden_and_exposed_billboards_use_distinct_layers_and_actual_bitmap_size() -> Result<()> {
        let make = |s, x, e, l| Surface::image_csv(fields(s, x, e, l).as_bytes(), true);
        let hidden = make(40, 600, 519, 16)?.layer([184, 15], "image");
        let exposed = make(41, -800, 255, 16)?.layer([800, 100], "image");
        assert_eq!(hidden["opacity"], 0);
        assert_eq!(hidden["rect"], json!([600, 40, 184, 15]));
        assert_eq!(exposed["opacity"], 255);
        assert_eq!(exposed["rect"], json!([-800, 40, 800, 100]));
        assert_eq!(hidden["id"], 296);
        assert_eq!(exposed["order"], json!([2, 41]));
        assert_eq!(make(41, 8, 255, 5)?.layer([2, 2], "image")["opacity"], 80);
        assert!(make(127, 0, 255, 16).is_err());
        assert!(make(1, 0, 9, 16).is_err());
        assert!(make(1, 100000001, 519, 16).is_err());
        Ok(())
    }
}

/// cmdBillboard source 3 (2011): the composed view below a layer range
/// captured into a billboard (createSnapList 0x…, UxAdvSystem::billboard
/// 0x59000). The list "-1.0-N" names the viewport and layers 0..=N; it is
/// captured as the painter prefix below native layer N + 1. "-1" alone is
/// the viewport without layers.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Snapshot {
    pub slot: u8,
    /// First native layer excluded from the capture.
    pub below: i32,
    pub origin: [i32; 2],
    pub size: [i32; 2],
    pub level: u8,
    pub fade: Option<u32>,
    /// A list without the viewport: these layers alone over transparent
    /// black, in list order (`below` is then unused).
    pub layers: Vec<u8>,
}

/// createSnapList (2011 0xdd950): '.'-separated items, each -1 (the
/// viewport), a layer alias or an alias range "a-b". The capture is a
/// painter prefix, so the items must cover the viewport and layers 0..=N.
fn snap_prefix(list: &str, late: bool) -> Result<std::result::Result<i32, Vec<u8>>> {
    let mut viewport = false;
    let mut ranges = Vec::new();
    for item in list.split('.') {
        let item = item.trim();
        if item == "-1" {
            viewport = true;
            continue;
        }
        let ends: Vec<&str> = item.split(['-', ' ', '\t']).filter(|s| !s.is_empty()).collect();
        let alias = |s: &str| -> Result<i32> {
            let id = s.parse()?;
            if late { crate::view_definitions::layer_late(id) } else { crate::view_definitions::layer2011(id) }
        };
        let (a, b) = match ends[..] {
            [one] => (alias(one)?, alias(one)?),
            [a, b] => (alias(a)?, alias(b)?),
            _ => anyhow::bail!("unsupported ExHibit snapshot layer item {item:?}"),
        };
        ensure!((0..=255).contains(&a) && (0..=255).contains(&b), "unsupported ExHibit snapshot layer {item:?}");
        ranges.push((a.min(b), a.max(b)));
    }
    if !viewport {
        let mut layers = Vec::new();
        for (a, b) in ranges {
            for slot in a..=b {
                layers.push(u8::try_from(slot)?);
            }
        }
        ensure!(!layers.is_empty(), "empty ExHibit snapshot layer list");
        return Ok(Err(layers));
    }
    ranges.sort_unstable();
    let mut covered = -1;
    for (a, b) in ranges {
        ensure!(a <= covered + 1, "unsupported ExHibit non-prefix snapshot layer list {list:?}");
        covered = covered.max(b);
    }
    Ok(Ok(covered + 1))
}

impl Snapshot {
    #[cfg(test)]
    pub fn parse_2011(csv: &[u8], list: &[u8]) -> Result<Self> {
        Self::parse_profile(csv, list, false)
    }

    pub fn parse_profile(csv: &[u8], list: &[u8], late: bool) -> Result<Self> {
        let fields: Vec<_> = csv.splitn(27, |b| *b == b',').collect();
        ensure!(fields.len() == 27, "short ExHibit snapshot billboard");
        let n = |i: usize| number(fields[i]);
        ensure!(n(17)? == -1 && n(18)? == 0 && n(19)? == 0 && matches!(fields[21], b"-1" | b""),
            "unsupported ExHibit snapshot billboard properties");
        let slot = u8::try_from(n(1)?)?;
        let list = std::str::from_utf8(list).context("ExHibit snapshot list")?;
        let (list, _target) = list.split_once(';').unwrap_or((list, ""));
        let (below, layers) = match snap_prefix(list, late)? {
            Ok(below) => (below, Vec::new()),
            Err(layers) => (0, layers),
        };
        let level = u8::try_from(n(10)?).ok().filter(|l| *l <= 16).context("unsupported ExHibit snapshot level")?;
        let (level, fade) = match n(9)? {
            9 => (level, Some(u32::try_from(n(8)?)?)),
            1 | 255 => (level, None),
            other => anyhow::bail!("unsupported ExHibit snapshot effect {other}"),
        };
        Ok(Self { slot, below, origin: [n(4)?, n(5)?], size: [n(6)?, n(7)?], level, fade, layers })
    }
}
