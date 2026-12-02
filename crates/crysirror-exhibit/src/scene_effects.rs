// SPDX-License-Identifier: MPL-2.0
//! Late scene effects: cmdManpu (0x101, 0x182d10), cmdFocus (0x107,
//! 0x17c6c0 with cmdFocus_blur 0x17d010), cmdFrame (0x10c, 0x17d390) and
//! cmdEnterRaster/cmdLeaveRaster (0x113/0x115, 0x1716d0/0x182450).
use crate::{Action, native_numbers::integer2011};
use anyhow::{Result, bail, ensure};

/// cmdManpu format 3: flags, character layer (1000 + id; flag 1 reads the
/// id), body for the relative position correction, an element index,
/// manpu number and category, x, y, a play parameter and a text. The image
/// is `res/g/ch/mp/<category:x><number:03x>` (flag 0x80: `.dlt`), drawn
/// into the character layer at the corrected position; flag 0x40 takes the
/// level from bits 8..15 (else 16).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Manpu {
    pub layer: i32,
    pub path: String,
    pub offset: [i32; 2],
    pub level: u8,
}

impl Manpu {
    pub fn parse(raw: &[u8], format: u8) -> Result<Self> {
        ensure!(format >= 3, "unsupported ExHibit manpu record format {format}");
        let f: Vec<&[u8]> = raw.splitn(10, |b| *b == b',').map(<[u8]>::trim_ascii).collect();
        ensure!(f.len() == 10, "short ExHibit manpu record");
        let n = |i: usize| integer2011(f[i]);
        let flags = n(0) as u32;
        // Bits 2/3 (0x1000000/0x2000000 element flags) change no pixels here;
        // bit 1 replaces the text, which a delta image does not draw.
        ensure!(flags & !0xffcf == 0 && flags & 0x80 != 0, "unsupported ExHibit manpu flags {flags:#x}");
        let id = n(1);
        let layer = if flags & 1 != 0 { id } else { id + 1000 };
        ensure!((1000..2000).contains(&layer), "unsupported ExHibit manpu character {id}");
        let (number, category) = (n(4), n(5));
        ensure!((0..0x1000).contains(&number) && (0..16).contains(&category), "unsupported ExHibit manpu image {category}/{number}");
        let level = if flags & 0x40 != 0 { ((flags >> 8) & 0xff).min(16) as u8 } else { 16 };
        Ok(Self { layer, path: format!("res/g/ch/mp/{category:x}{number:03x}.dlt"), offset: [n(6), n(7)], level })
    }
}

/// cmdFocus: flags, a snapshot layer (-1 none), a reserved word and the
/// mode's parameters. Mode 2 (flags & 15) lists the background strength
/// and one per depth block 0..4 (-1 leaves it); mode 1 focuses a
/// character: strength `base + 2·|block − focus|` up to a limit, the
/// background by flag bits 6..7 (1 none, 2 sharp, else as block −1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Focus {
    Blocks { background: i32, blocks: [i32; 5] },
    Character { cid: i32, base: i32, limit: i32, background: u32 },
}

impl Focus {
    pub fn parse(raw: &[u8]) -> Result<Self> {
        let f: Vec<&[u8]> = raw.splitn(4, |b| *b == b',').map(<[u8]>::trim_ascii).collect();
        ensure!(f.len() == 4, "short ExHibit focus record");
        let flags = integer2011(f[0]) as u32;
        ensure!(integer2011(f[1]) < 0, "unsupported ExHibit focus snapshot layer");
        let args: Vec<i32> = f[3].split(|b| *b == b',').map(|v| integer2011(v.trim_ascii())).collect();
        Ok(match flags & 15 {
            2 => {
                ensure!(args.len() == 6, "short ExHibit focus block list");
                Self::Blocks { background: args[0], blocks: [args[1], args[2], args[3], args[4], args[5]] }
            }
            1 => {
                ensure!(matches!(args.len(), 2 | 3), "short ExHibit focus character");
                let limit = args.get(2).copied().filter(|l| *l >= 0).unwrap_or(255);
                Self::Character { cid: args[0], base: args[1], limit, background: (flags >> 6) & 3 }
            }
            m => bail!("unsupported ExHibit focus mode {m}"),
        })
    }

    /// The strength for a depth block (None: unchanged) and the background.
    pub fn strengths(&self, focus_block: Option<i32>) -> ([Option<i32>; 5], Option<i32>) {
        match *self {
            Self::Blocks { background, blocks } => {
                (blocks.map(|b| (b >= 0).then_some(b)), (background >= 0).then_some(background))
            }
            Self::Character { base, limit, background, .. } => {
                let Some(focus) = focus_block else { return ([None; 5], None) };
                let at = |b: i32| if b == focus { 0 } else { (base + 2 * (b - focus).abs()).min(limit) };
                let blocks = std::array::from_fn(|b| Some(at(b as i32)));
                let background = match background {
                    1 => None,
                    2 => Some(0),
                    _ => Some((base + 2 * (focus + 1)).min(limit)),
                };
                (blocks, background)
            }
        }
    }
}

/// cmdFrame: frame (-1 keeps), flags, fade-in and fade-out times (-1:
/// sreg 21/22), a condition (flag 0x100). Flags & 0x33: 0x11 opens the
/// message window with the controls.
pub(super) fn frame(raw: &[u8]) -> Result<Action> {
    let f: Vec<&[u8]> = raw.splitn(5, |b| *b == b',').map(<[u8]>::trim_ascii).collect();
    ensure!(f.len() == 5, "short ExHibit frame record");
    let n = |i: usize| integer2011(f[i]);
    let flags = n(1);
    ensure!(flags & 0x100 == 0 && flags & !0x33 == 0 && flags & 0x33 == 0x11,
        "unsupported ExHibit frame flags {flags:#x}");
    Ok(Action::OpenFrame { frame: n(0), ms: n(2) })
}

/// cmdEnterRaster: channel, hex flags, first and last layer (RetouchCgId:
/// 0x1000000 | lid), amplitude, wavelength and period. The wave spans the
/// layer once (the shared row distortion of the 2011 raster).
pub(super) fn enter_raster(raw: &[u8]) -> Result<Vec<(u16, u8, Vec<i32>, Vec<Vec<u8>>)>> {
    let f: Vec<&[u8]> = raw.splitn(7, |b| *b == b',').map(<[u8]>::trim_ascii).collect();
    ensure!(f.len() == 7, "short ExHibit raster record");
    let n = |i: usize| integer2011(f[i]);
    let channel = n(0);
    ensure!((0..=1).contains(&channel) && n(1) == 0 && n(2) == n(3) && n(2) & 0x7f00_0000 == 0x0100_0000,
        "unsupported ExHibit raster channel, flags or layer range");
    let lid = n(2) & 0xff_ffff;
    let (amplitude, period) = (n(4), n(6));
    ensure!(period > 0 && n(5) > 0, "unsupported ExHibit raster period");
    Ok(vec![(0x93, 0, vec![channel, lid, period, 1, amplitude, 0], vec![]), (0x94, 0, vec![channel], vec![])])
}

/// cmdEnterBlink (2011 0xdd310): channel, then up to four eight-field
/// entries (layer, high and low level, rise, fall, high and low hold
/// times, cycles; 0 repeats). The level rises to `high`, holds, falls to
/// `low`, holds and repeats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Blink {
    pub lid: i32,
    pub levels: [i32; 2],
    /// Rise, fall, high hold and low hold.
    pub times: [u32; 4],
    pub cycles: u32,
}

impl Blink {
    pub fn parse(raw: &[u8], format: u8) -> Result<Vec<Self>> {
        let width = if format >= 1 { 8 } else { 7 };
        let entries = if format >= 2 { 4 } else { 3 };
        let f: Vec<i32> = raw.split(|b| *b == b',').map(|v| integer2011(v.trim_ascii())).collect();
        ensure!(f.len() > width * entries, "short ExHibit blink record");
        let mut out = Vec::new();
        for e in f[1..].chunks(width).take(entries) {
            if e[0] < 0 {
                continue;
            }
            ensure!(e[3..7].iter().all(|t| *t >= 0) && (0..=16).contains(&e[1]) && (0..=16).contains(&e[2]),
                "unsupported ExHibit blink levels or times");
            out.push(Self {
                lid: e[0],
                levels: [e[1], e[2]],
                times: [e[3] as u32, e[4] as u32, e[5] as u32, e[6] as u32],
                cycles: e.get(7).map_or(0, |c| (*c).max(0) as u32),
            });
        }
        Ok(out)
    }

    /// The level `age` ms after the start; None once the cycles end.
    pub fn level(&self, age: u64) -> Option<i32> {
        let [rise, fall, high, low] = self.times.map(u64::from);
        let period = (rise + fall + high + low).max(1);
        if self.cycles > 0 && age >= period * u64::from(self.cycles) {
            return None;
        }
        let t = age % period;
        let [hi, lo] = self.levels.map(i64::from);
        let lerp = |a: i64, b: i64, num: u64, den: u64| (a + (b - a) * num as i64 / den.max(1) as i64) as i32;
        Some(if t < rise {
            lerp(lo, hi, t, rise)
        } else if t < rise + high {
            hi as i32
        } else if t < rise + high + fall {
            lerp(hi, lo, t - rise - high, fall)
        } else {
            lo as i32
        })
    }
}

/// cmdLayerFilter (2011 0x1030e0): a count and `lid;type;p1;p2;p3;p4`
/// entries. Type 3 tints by p1 (0xRRGGBB) over the luminance
/// (sub_10164030); -1 is the viewport.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LayerFilter {
    pub lid: i32,
    pub tint: u32,
}

impl LayerFilter {
    pub fn parse(raw: &[u8]) -> Result<Vec<Self>> {
        let f: Vec<&[u8]> = raw.split(|b| *b == b',').map(<[u8]>::trim_ascii).collect();
        let count = integer2011(f.first().copied().unwrap_or_default());
        ensure!(count >= 0 && f.len() == count as usize + 1, "unsupported ExHibit layer filter layout");
        f[1..].iter().map(|e| {
            let p: Vec<i32> = e.split(|b| *b == b';').map(|v| integer2011(v.trim_ascii())).collect();
            ensure!(p.len() == 6 && p[1] == 3 && p[3..] == [0, 0, 0], "unsupported ExHibit layer filter {:?}", String::from_utf8_lossy(e));
            Ok(Self { lid: p[0], tint: p[2] as u32 & 0xff_ffff })
        }).collect()
    }

    /// The tint as the shared layer filter: grey by the native weights,
    /// then scaled by (c + 1) / 256 (exact for a grey tint).
    pub fn filter(&self) -> serde_json::Value {
        let [b, g, r, _] = self.tint.to_le_bytes();
        let scale = |c: u8| (f32::from(c) + 1.0) / 256.0;
        serde_json::json!({"luma_weights":[0.30, 0.59, 0.11], "mono":1.0,
            "multiply":[scale(r), scale(g), scale(b)]})
    }
}

/// cmdZoomSnap (2011 0xe7d40 → zoomSnap 0xc4740): target layer, centre,
/// two zoom offsets and their interpolation, a source layer with snapshot
/// flags, a copy count, a blend weight and a fade time (-1 none). The
/// stacked zoomed copies become the shared radial blur over a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ZoomSnap {
    pub lid: i32,
    pub center: [i32; 2],
    pub spread: i32,
    pub fade: i32,
}

impl ZoomSnap {
    pub fn parse(raw: &[u8]) -> Result<Self> {
        let f: Vec<i32> = raw.split(|b| *b == b',').map(|v| integer2011(v.trim_ascii())).collect();
        ensure!(f.len() == 11, "unsupported ExHibit zoom snap layout");
        ensure!(f[8] > 0 && (f[3] != 0 || f[4] != 0), "unsupported ExHibit zoom snap copy count or zoom");
        Ok(Self { lid: f[0], center: [f[1], f[2]], spread: (f[3] - f[4]).abs(), fade: f[10] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_effect_records_split_their_native_fields() -> Result<()> {
        let m = Manpu::parse(b"4289,1007,2,0,1,2,217,236,33,*", 3)?;
        assert_eq!(m, Manpu { layer: 1007, path: "res/g/ch/mp/2001.dlt".into(), offset: [217, 236], level: 16 });
        assert_eq!(Manpu::parse(b"4289,1006,11,0,0xb,3,41,215,33,*", 3)?.path, "res/g/ch/mp/300b.dlt");
        let f = Focus::parse(b"50178,-1,0,5,-1,-1,-1,5,-1")?;
        assert_eq!(f.strengths(None), ([None, None, None, Some(5), None], Some(5)));
        let c = Focus::Character { cid: 3, base: 2, limit: 6, background: 0 };
        assert_eq!(c.strengths(Some(1)), ([Some(4), Some(0), Some(4), Some(6), Some(6)], Some(6)));
        assert_eq!(frame(b"-1,17,0,0,*")?, Action::OpenFrame { frame: -1, ms: 0 });
        let r = enter_raster(b"0,0,16777521,16777521,12,1080,3000")?;
        assert_eq!(r[0].2, vec![0, 305, 3000, 1, 12, 0]);
        let b = Blink::parse(b"0,600,12,4,1600,1200,800,800,0,-1,0,0,0,0,0,0,0,-1,0,0,0,0,0,0,0,-1,0,0,0,0,0,0,0", 2)?;
        assert_eq!(b, vec![Blink { lid: 600, levels: [12, 4], times: [1600, 1200, 800, 800], cycles: 0 }]);
        assert_eq!([b[0].level(0), b[0].level(800), b[0].level(2000), b[0].level(3000), b[0].level(4400)], [Some(4), Some(8), Some(12), Some(8), Some(4)]);
        assert_eq!(LayerFilter::parse(b"1,2000;3;15461355;0;0;0")?, vec![LayerFilter { lid: 2000, tint: 0xebebeb }]);
        assert_eq!(ZoomSnap::parse(b"700,316,192,20,-10,0,1,9,24,1,-1")?, ZoomSnap { lid: 700, center: [316, 192], spread: 30, fade: -1 });
        Ok(())
    }
}
