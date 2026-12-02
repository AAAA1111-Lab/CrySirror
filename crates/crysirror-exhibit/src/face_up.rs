// SPDX-License-Identifier: MPL-2.0
//! The late cmdFaceUp (0x17ab70), the layer-draw half admitted.
//!
//! Field 0 holds the flags; fields 1..11 the cover billboard (bit 28),
//! fields 12..25 a layer draw (bit 29), fields 26.. six character entries
//! (bit 30). The draw creates the layer at the view size when its size is
//! not positive, paints a CG, grey level, colour or image file
//! (bits 12/13), and shows it at once, fades it on channel 8 over the
//! field-24 time, or reveals it through the field-25 rule (bit 20,
//! tmInitAlphaTransition on channel 1, waiting).
use crate::{branch, view_definitions};
use anyhow::{Context, Result, bail, ensure};

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Paint {
    Image(String),
    Solid([u8; 3]),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct FaceUp {
    pub slot: u8,
    pub origin: [i32; 2],
    /// Non-positive sizes take the view's.
    pub size: [i32; 2],
    pub level: u8,
    pub paint: Paint,
    pub ms: u32,
    /// The rule image number under res/g/gn/m.
    pub rule: Option<i32>,
    /// RetouchCharacterManager::clearAll(255, 500, 0) (bit 23).
    pub clear_characters: bool,
}

fn rule_number(raw: &[u8]) -> Result<i32> {
    let name = std::str::from_utf8(raw)?.replace('\\', "/");
    name.strip_prefix("res/g/gn/m/")
        .and_then(|n| n.strip_suffix(".gyu"))
        .and_then(|n| n.parse().ok())
        .context("unsupported ExHibit face-up rule image")
}

impl FaceUp {
    pub fn parse(raw: &[u8]) -> Result<Self> {
        let f: Vec<&[u8]> = raw.splitn(68, |b| *b == b',').collect();
        ensure!(f.len() == 68, "unsupported ExHibit face-up field count");
        let n = |i: usize| branch::number(f[i]);
        let flags = n(0)? as u32;
        // Admitted: the draw (29), its source mode (12/13), the rule
        // reveal (20) and clearAll (23). Cover billboards, characters,
        // source rectangles, palettes, filters and mirrors are not.
        ensure!(flags & (1 << 29) != 0 && flags & !(1 << 29 | 3 << 12 | 1 << 20 | 1 << 23) == 0,
            "unsupported ExHibit face-up flags {flags:#x}");
        let slot = view_definitions::layer_late(n(12)?)?;
        let slot = u8::try_from(slot).context("unsupported ExHibit face-up layer")?;
        let level = u8::try_from(n(17)?).ok().filter(|l| *l <= 16).context("unsupported ExHibit face-up level")?;
        let paint = match flags >> 12 & 3 {
            0 if f[18].starts_with(b"0x") => {
                let rgb = crate::native_numbers::integer2011(f[18]) as u32;
                let [b, g, r, _] = rgb.to_le_bytes();
                Paint::Solid([r, g, b])
            }
            0 => match n(18)? {
                cg @ 256.. => Paint::Image(format!("res/g/ev/{:02}/{cg:04}.gyu", cg / 100)),
                grey @ 0..=255 => Paint::Solid([grey as u8; 3]),
                other => bail!("unsupported ExHibit face-up CG {other}"),
            },
            3 => {
                let name = std::str::from_utf8(f[18])?.replace('\\', "/");
                Paint::Image(crysirror_core::path::VfsPath::new(crysirror_core::path::Mount::Asset, &name)?.relative().to_owned())
            }
            mode => bail!("unsupported ExHibit face-up source mode {mode}"),
        };
        let ms = u32::try_from(n(24)?).context("negative ExHibit face-up time")?;
        let rule = if flags & 1 << 20 != 0 { Some(rule_number(f[25])?) } else { None };
        Ok(Self {
            slot,
            origin: [n(13)?, n(14)?],
            size: [n(15)?, n(16)?],
            level,
            paint,
            ms,
            rule,
            clear_characters: flags & 1 << 23 != 0,
        })
    }
}

/// The 2011 cmdFaceUp format 3 (68 fields) with a cover (bit 28) and a
/// CG close-up (bit 29) as 2011 records: the cover snapshot (field 4 list)
/// on the field-1 layer, the CG billboard on the field-12 layer cropped to
/// fields 19..22 (bits 14/15) and stretched to the view, tinted by field 23
/// (bit 16), then the cover removed over the field-10 time.
pub(super) fn expand_2011(raw: &[u8]) -> Result<Vec<(u16, u8, Vec<i32>, Vec<Vec<u8>>)>> {
    let f: Vec<&[u8]> = raw.splitn(68, |b| *b == b',').collect();
    ensure!(f.len() == 68, "unsupported ExHibit 2011 face-up field count");
    let n = |i: usize| branch::number(f[i]);
    let flags = n(0)? as u32;
    ensure!(flags & !(3 << 28 | 7 << 14) == 0 && flags & 1 << 29 != 0,
        "unsupported ExHibit 2011 face-up flags {flags:#x}");
    let mut r = Vec::new();
    let cover = n(1)?;
    let cover_ms = n(10)?.max(0);
    if flags & 1 << 28 != 0 {
        let list = std::str::from_utf8(f[4])?;
        r.push((0x5e, 0x41, vec![], vec![format!(
            "3,{cover},0,0,0,0,-1,-1,0,255,16,0,-2,0,0,0,0,-1,536870912,0,{list},0,0,-1,-1,-1,0,0,0,0,font").into_bytes()]));
    }
    let cg = n(18)?;
    ensure!(cg >= 256, "unsupported ExHibit 2011 face-up source {cg}");
    let level = n(17)?;
    let crop = if flags & 3 << 14 != 0 { [n(19)?, n(20)?, n(21)?, n(22)?] } else { [0, 0, -1, -1] };
    let (mut property, tint) = (0x2000_0000u32 | 0x800, 0);
    let tint = if flags & 1 << 16 != 0 {
        property |= 0x100_0000;
        n(23)?
    } else {
        tint
    };
    let [x, y, w, h] = [n(13)?, n(14)?, n(15)?, n(16)?];
    let size = |v: i32, view: i32| if v > 0 { v } else { view };
    let [vw, vh] = crate::midori_background::VIEW.map(|v| v as i32);
    r.push((0x5e, 0x41, vec![], vec![format!(
        "0,{},{cg},0,{x},{y},{},{},0,255,{level},0,-2,0,0,0,0,-1,{property},{tint},*,{},{},{},{},-1,0,0,0,0,font",
        n(12)?, size(w, vw), size(h, vh), crop[0], crop[1], crop[2], crop[3]).into_bytes()]));
    if flags & 1 << 28 != 0 {
        r.push((0x5f, 0x21, vec![], vec![format!("{cover},{cover_ms},0,*").into_bytes()]));
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(flags: &str, source: &str) -> String {
        let mut f = vec![flags, "-2", "0", "0", "*", "0", "0", "-1", "-1", "0", "-1", "*",
            "611", "0", "0", "-1", "-1", "16", source, "0", "0", "-1", "-1", "0", "800", r"res\g\gn\m\0119.gyu"];
        for _ in 0..6 {
            f.extend(["-1", "0", "0", "0", "0", "-12345", "-12345"]);
        }
        f.join(",")
    }

    #[test]
    fn late_draw_resolves_cg_path_and_rule_sources() -> Result<()> {
        let cg = FaceUp::parse(record("537919488", "9570").as_bytes())?;
        assert_eq!((cg.slot, cg.level, cg.ms, cg.rule), (103, 16, 800, Some(119)));
        assert_eq!(cg.paint, Paint::Image("res/g/ev/95/9570.gyu".into()));
        let path = FaceUp::parse(record("537931776", r"res\g\ev\other\white.gyu").as_bytes())?;
        assert_eq!(path.paint, Paint::Image("res/g/ev/other/white.gyu".into()));
        let grey = FaceUp::parse(record("536870912", "128").as_bytes())?;
        assert_eq!((grey.paint, grey.rule), (Paint::Solid([128; 3]), None));
        // The cover billboard half (bit 28) is not admitted.
        assert!(FaceUp::parse(record("805306368", "9570").as_bytes()).is_err());
        Ok(())
    }
}
