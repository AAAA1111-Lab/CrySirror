// SPDX-License-Identifier: MPL-2.0
//! Two-input block glitch with independent horizontal channel offsets.
//!
//! The destination keeps its pixels except inside chosen blocks, which take
//! red, green and blue from the source row at their own signed horizontal
//! offsets; alpha comes from the unshifted source pixel. Two layouts exist:
//!
//! - `Grid` tiles the region with blocks of the largest size; each block is
//!   copied plainly or, when a 10-bit draw is at or below `threshold`, with
//!   offsets. Offset reads clamp to the row.
//! - `Scatter` draws `threshold` blocks of random size in the given range at
//!   random positions; columns whose offset reads leave the row are skipped,
//!   and pixels outside the blocks are left as they are.
//!
//! Offsets per block follow `spread`: 0 draws each channel in
//! `0..=|amplitude|`, 1 draws one value in `0..=max(amplitudes)` for the
//! channels with a nonzero amplitude, 2 uses the amplitudes themselves, 3 no
//! offset. `sign` multiplies them: 0 a random sign per block, 2 negative,
//! otherwise positive. Randomness is a seeded xorshift stream, so a spec is
//! deterministic.
use crate::ImageSurface;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelShiftLayout {
    Grid,
    Scatter,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelShiftBlocks {
    pub layout: ChannelShiftLayout,
    /// `[x, y, w, h]` inside the destination.
    pub region: [i32; 4],
    /// Smallest and largest block `[w, h]`; the grid uses the largest.
    pub block: [[u32; 2]; 2],
    /// Grid: glitch probability numerator over 1024. Scatter: block count.
    pub threshold: u32,
    /// Red, green and blue amplitudes.
    pub amplitude: [i32; 3],
    pub spread: u8,
    pub sign: u8,
    pub seed: u64,
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 32) as u32 & 0x7fff_ffff
    }
    fn below(&mut self, n: u32) -> u32 {
        if n == 0 { 0 } else { self.next() % n }
    }
}

impl ChannelShiftBlocks {
    pub fn validate(&self) -> Result<()> {
        let [_, _, w, h] = self.region;
        ensure!(w > 0 && h > 0, "channel shift region");
        ensure!(self.block.iter().all(|b| b[0] > 0 && b[1] > 0)
            && self.block[0][0] <= self.block[1][0] && self.block[0][1] <= self.block[1][1], "channel shift block");
        ensure!(self.spread <= 3 && self.sign <= 3 && self.amplitude.iter().all(|a| a.unsigned_abs() <= 4096),
            "channel shift offsets");
        ensure!(self.layout == ChannelShiftLayout::Scatter || self.threshold <= 1023, "channel shift threshold");
        ensure!(self.layout == ChannelShiftLayout::Grid || self.threshold <= 100_000, "channel shift count");
        Ok(())
    }

    fn offsets(&self, rng: &mut Rng) -> [i32; 3] {
        let sign = match self.sign {
            0 => if rng.next() & 1 != 0 { 1 } else { -1 },
            2 => -1,
            _ => 1,
        };
        match self.spread {
            0 => self.amplitude.map(|a| if a == 0 { 0 } else { sign * rng.below(a.unsigned_abs() + 1) as i32 }),
            1 => {
                let max = self.amplitude.iter().map(|a| a.unsigned_abs()).max().unwrap_or(0);
                let v = sign * rng.below(max + 1) as i32;
                self.amplitude.map(|a| if a == 0 { 0 } else { v })
            }
            2 => self.amplitude.map(|a| a * sign),
            _ => [0; 3],
        }
    }

    pub fn apply(&self, destination: &ImageSurface, source: &ImageSurface) -> Result<ImageSurface> {
        self.validate()?;
        destination.validate()?;
        source.validate()?;
        ensure!(destination.width == source.width && destination.height == source.height, "channel shift sizes");
        let (w, h) = (destination.width as i32, destination.height as i32);
        let [rx, ry, rw, rh] = self.region;
        let (x0, y0) = (rx.clamp(0, w), ry.clamp(0, h));
        let (x1, y1) = ((rx + rw).clamp(0, w), (ry + rh).clamp(0, h));
        let mut out = destination.clone();
        let mut rng = Rng(self.seed.max(1));
        let at = |x: i32, y: i32| ((y * w + x) * 4) as usize;
        let shifted = |out: &mut ImageSurface, bx: i32, by: i32, bw: i32, bh: i32, s: [i32; 3], clamp: bool| {
            for y in by..by + bh {
                for x in bx..bx + bw {
                    let read = |o: i32| if clamp { Some((x + o).clamp(0, w - 1)) } else { Some(x + o).filter(|v| (0..w).contains(v)) };
                    let (Some(r), Some(g), Some(b)) = (read(s[0]), read(s[1]), read(s[2])) else { continue };
                    let d = at(x, y);
                    out.rgba[d] = source.rgba[at(r, y)];
                    out.rgba[d + 1] = source.rgba[at(g, y) + 1];
                    out.rgba[d + 2] = source.rgba[at(b, y) + 2];
                    out.rgba[d + 3] = source.rgba[at(x, y) + 3];
                }
            }
        };
        match self.layout {
            ChannelShiftLayout::Grid => {
                let [bw, bh] = self.block[1].map(|v| v as i32);
                let mut y = y0;
                while y < y1 {
                    let h = bh.min(y1 - y);
                    let mut x = x0;
                    while x < x1 {
                        let wdt = bw.min(x1 - x);
                        let glitch = self.threshold > 0 && rng.next() & 0x3ff <= self.threshold;
                        if glitch {
                            let s = self.offsets(&mut rng);
                            shifted(&mut out, x, y, wdt, h, s, true);
                        } else {
                            for row in y..y + h {
                                let (a, b) = (at(x, row), at(x + wdt, row));
                                out.rgba[a..b].copy_from_slice(&source.rgba[a..b]);
                            }
                        }
                        x += bw;
                    }
                    y += bh;
                }
            }
            ChannelShiftLayout::Scatter => {
                let (rw, rh) = (x1 - x0, y1 - y0);
                if rw <= 0 || rh <= 0 {
                    return Ok(out);
                }
                let [[mw, mh], [xw, xh]] = self.block.map(|b| b.map(|v| v as i32));
                for _ in 0..self.threshold {
                    let bw = (mw + rng.below((xw - mw + 1) as u32) as i32).min(rw);
                    let bh = (mh + rng.below((xh - mh + 1) as u32) as i32).min(rh);
                    let bx = x0 + rng.below((rw - bw + 1) as u32) as i32;
                    let by = y0 + rng.below((rh - bh + 1) as u32) as i32;
                    let s = self.offsets(&mut rng);
                    shifted(&mut out, bx, by, bw, bh, s, false);
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surface(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> ImageSurface {
        let mut rgba = Vec::new();
        for y in 0..h {
            for x in 0..w {
                rgba.extend(f(x, y));
            }
        }
        ImageSurface { width: w, height: h, rgba }
    }

    #[test]
    fn fixed_offsets_split_channels_and_scatter_skips_out_of_row_reads() -> Result<()> {
        let src = surface(8, 2, |x, _| [x as u8 * 10, x as u8 * 10 + 1, x as u8 * 10 + 2, 255]);
        let dst = surface(8, 2, |_, _| [0, 0, 0, 7]);
        let mut spec = ChannelShiftBlocks {
            layout: ChannelShiftLayout::Grid, region: [0, 0, 8, 2], block: [[1, 1], [4, 2]],
            threshold: 1023, amplitude: [2, 0, -1], spread: 2, sign: 1, seed: 5,
        };
        let out = spec.apply(&dst, &src)?;
        // Pixel 1: red from 3, green from 1, blue from 0 (clamped reads).
        assert_eq!(&out.rgba[4..8], &[30, 11, 2, 255]);
        // Pixel 7: red and green clamp to the row's last pixel.
        assert_eq!(&out.rgba[28..32], &[70, 71, 62, 255]);
        spec.threshold = 0;
        assert_eq!(spec.apply(&dst, &src)?.rgba, src.rgba);
        spec.layout = ChannelShiftLayout::Scatter;
        spec.threshold = 1;
        spec.block = [[8, 1], [8, 1]];
        let out = spec.apply(&dst, &src)?;
        // Columns 0 (blue reads -1) and 6,7 (red reads 8,9) keep the destination.
        let row = if out.rgba[3] == 255 || out.rgba[7] == 255 { 0 } else { 1 };
        let p = |x: usize| &out.rgba[(row * 8 + x) * 4..(row * 8 + x) * 4 + 4];
        assert_eq!(p(0), &[0, 0, 0, 7]);
        assert_eq!(p(1), &[30, 11, 2, 255]);
        assert_eq!(p(6), &[0, 0, 0, 7]);
        Ok(())
    }
}
