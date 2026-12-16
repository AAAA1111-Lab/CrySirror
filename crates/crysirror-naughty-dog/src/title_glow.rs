// SPDX-License-Identifier: MPL-2.0
//! The installed BCAS20097 menu's native bright-pass input bank. This is
//! deliberately separate from threshold/knee PBR glow and from tone mapping.
use crate::dc::{Memory, sid};

pub const TITLE_REGION: u32 = sid("*menu-temple-render-settings-01*");
/// Original retail defaults initialized by c9230, offsets +124/+128/+132.
/// No developer override is accepted by this fixed ordinary-title path.
pub const RETAIL_MULTIPLIER: f32 = 0.22;
pub fn stock_kernel() -> [f32; 9] {
    // 782B58 with radius=8 and width control=0.2:
    // sigma = ((control + 1) * (radius / 3)) + 1.0e-6.
    let sigma = (0.2f32 + 1.0) * (8.0 * (1.0 / 3.0)) + 1.0e-6;
    let scale = 1.0 / (-2.0 * sigma * sigma);
    let weights = std::array::from_fn::<_, 9, _>(|i| ((i * i) as f32 * scale).exp());
    // The original counts the centre once, other positions twice.
    let sum = weights.into_iter().fold(0.0f32, |a, b| a + b);
    let normalize = 1.0 / (sum * 2.0 - weights[0]);
    weights.map(|x| x * normalize)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Author {
    // +5A0, +500, +4F0, +4F4, +4F8, +4FC, +504, +508, +50C.
    lanes: [f32; 9],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bank {
    /// PPU 78326C..7832DC: values at +168..200. Keep pre and post
    /// controls separate, not a single mix or an exposure multiplier.
    pub lanes: [f32; 9],
}

pub(crate) fn read_record(m: &Memory, at: u32, region: u32) -> anyhow::Result<Option<Author>> {
    if region != TITLE_REGION {
        return Ok(None);
    }
    let offsets = [
        0x5a0, 0x500, 0x4f0, 0x4f4, 0x4f8, 0x4fc, 0x504, 0x508, 0x50c,
    ];
    let mut lanes = [0.0; 9];
    for (q, offset) in lanes.iter_mut().zip(offsets) {
        *q = m.f32(at + offset)?;
    }
    Ok(lanes
        .iter()
        .all(|q| q.is_finite())
        .then_some(Author { lanes }))
}

impl Author {
    /// Use the current manual exposure multiplier and known original post
    /// enable controls from the owner, not caller's meter or scene alpha.
    /// In retail title the global coefficient comes from c9230 +132.
    pub fn publish(self, exposure: f32, global: f32) -> Option<Bank> {
        if !exposure.is_finite() || exposure <= 0.0 || !global.is_finite() || global < 0.0 {
            return None;
        }
        let mut lanes = self.lanes;
        lanes[0] /= exposure;
        lanes[1] *= global;
        lanes[2] *= global;
        lanes
            .iter()
            .all(|q| q.is_finite())
            .then_some(Bank { lanes })
    }
}

impl Bank {
    /// Native BrightPass C23C00 +480 core, before its eighth-size
    /// packing. Only finite, nonnegative half channels are supported in
    /// this CPU reference path. The half input API preserves actual SPU
    /// lower-lane handling, including its non-IEEE shortcut for zeros.
    /// Four inputs are (TL, TR, BL, BR); green/blue/alpha are not luma.
    pub fn bright_2x2(self, rgba: [[u16; 4]; 4]) -> Option<[f32; 4]> {
        if !rgba.iter().flatten().all(|v| *v < 0x7c00) {
            return None;
        }
        let [threshold, admit, reject, gain, offset, power, _, _, _] = self.lanes;
        if power <= 0.0 {
            return None;
        }
        let out: [f32; 4] = std::array::from_fn(|i| {
            let [a, b, c, d] = rgba.map(|v| f32::from_bits(0x3800_0000 + (u32::from(v[i]) << 13)));
            ((a + b) + (c + d)) * 0.25
        });
        // Original SPU +880/+8B0/+900: RGB .21250/.71540/.07210.
        let luma = out[2].mul_add(0.07210, out[1].mul_add(0.71540, out[0] * 0.21250));
        let select = if luma > threshold { admit } else { reject };
        let centre = f32::from_bits(0x4e7e_0000);
        let shaped = out.map(|x| {
            let v = (x * select).mul_add(gain, offset);
            // +6B8/+710/+790 etc.: unsigned SPU convert, not pow().
            let bits = ((v.to_bits() as f32) - centre).mul_add(power, centre) as u32;
            f32::from_bits(bits)
        });
        shaped
            .iter()
            .all(|q| q.is_finite() && *q >= 0.0)
            .then_some(shaped)
    }

    /// Produce one real low-resolution HDR seed: sixteen separate 2x2
    /// half-resolution inputs of the authored BrightPass, then native A80
    /// packing. Keeping the nonlinear transform before the second reduction
    /// is important: averaging HDR first changes concentrated highlights.
    pub fn seed_8x8(self, rgba: [[u16; 4]; 64]) -> Option<[u16; 4]> {
        let mut bright = [[0.; 4]; 16];
        for (i, out) in bright.iter_mut().enumerate() {
            let at = 16 * (i / 4) + 2 * (i % 4);
            *out = self.bright_2x2([rgba[at], rgba[at + 1], rgba[at + 8], rgba[at + 9]])?;
        }
        Self::pack_eighth(bright)
    }

    /// Native A80: the completed 4x4 of bright half-resolution outputs,
    /// not a set of 16 unfiltered full-resolution texels. Emit an eighth-
    /// sized HDR sample, clamped to the real floor and truncated (not
    /// round-to-nearest) into the half destination.
    pub fn pack_eighth(bright: [[f32; 4]; 16]) -> Option<[u16; 4]> {
        if !bright.iter().flatten().all(|q| q.is_finite() && *q >= 0.0) {
            return None;
        }
        let values = std::array::from_fn::<_, 4, _>(|c| {
            let row = |y: usize| {
                let [a, b, d, e]: [f32; 4] = std::array::from_fn(|x| bright[y * 4 + x][c]);
                (a + b) + (d + e)
            };
            (((row(0) + row(1)) + (row(2) + row(3))) * 0.0625).max(1e-4)
        });
        if !values.iter().all(|q| *q <= 65504.0) {
            return None;
        }
        Some(values.map(|x| ((x.to_bits() - 0x3800_0000) >> 13) as u16))
    }
}

#[cfg(all(test, feature = "runtime"))]
mod tests {
    use super::*;
    use crate::{adapter::tests::installed_archive, dc::Dc, game::ModuleSource, render_settings};

    #[test]
    #[ignore = "requires the retail BCAS20097 archive"]
    fn installed_p662_title_bright_pass_author_and_native_inputs() -> anyhow::Result<()> {
        let archive = installed_archive("title-native-brightpass", "dc1.psarc")?;
        let mut dc = Dc::default();
        dc.load(
            sid("render-settings"),
            &ModuleSource::read(&archive, "render-settings")?,
        )?;
        let menu = render_settings::read(&dc, TITLE_REGION)?.unwrap();
        let train = render_settings::read(&dc, 0xf8cd5e96)?.unwrap();
        assert_eq!(TITLE_REGION, 0xc26c65c1);
        assert!(train.title_glow.is_none());
        assert!(menu.blend(&train, 0.5).title_glow.is_none());
        let author = menu.title_glow.unwrap();
        let exposure = menu.tonemap.manual_exposure.exp2();
        // Original c9230 +132 supplied verbatim to the producer, independent
        // of the title data or the GPU's metered exposure.
        let bank = author.publish(exposure, RETAIL_MULTIPLIER).unwrap();
        let native_kernel = [
            0.1256306171,
            0.1196436659,
            0.1033409461,
            0.0809549838,
            0.0575179234,
            0.0370639153,
            0.0216614659,
            0.0114818765,
            0.0055198385,
        ];
        assert!(
            stock_kernel()
                .into_iter()
                .zip(native_kernel)
                .all(|(a, b)| (a - b).abs() < 3e-8)
        );
        assert_eq!(bank.lanes, [0., 0.374, 0., 0.25, 0., 1.4, 1., 0., 1.2]);
        assert!(author.publish(0.0, 0.22).is_none());
        let bright = [0x4900, 0x4200, 0x3c00, 0x3c00];
        let dark = [0, 0, 0, 0x3c00];
        let native = [
            0.9090003967285156,
            0.17135047912597656,
            0.034200191497802734,
            0.034200191497802734,
        ];
        let actual = bank.bright_2x2([bright; 4]).unwrap();
        assert_eq!(actual, native);
        assert_eq!(
            bank.bright_2x2([[0x4900, 0x4200, 0x3c00, 0]; 4]).unwrap()[..3],
            actual[..3]
        );
        let packed = Bank::pack_eighth([actual; 16]).unwrap();
        assert_eq!(
            packed.map(crate::anim::half),
            [0.90869140625, 0.1712646484375, 0.0341796875, 0.0341796875]
        );
        let off = author.publish(exposure, 0.).unwrap();
        assert_eq!(off.bright_2x2([bright; 4]), Some([0.; 4]));
        assert_eq!(Bank::pack_eighth([[0.; 4]; 16]), Some([0x068d; 4]));
        let base = bank.bright_2x2([dark; 4]).unwrap();
        assert_eq!(Bank::pack_eighth([base; 16]).unwrap()[..3], [0x068d; 3]);
        let mut raised = author;
        raised.lanes[0] = 0.1;
        let raised = raised.publish(exposure, 0.22).unwrap();
        assert_eq!(
            raised.bright_2x2([[0x2d1f, 0x2d1f, 0x2d1f, 0x3c00]; 4]),
            Some([0.; 4])
        );
        assert_eq!(raised.bright_2x2([bright; 4]), Some(native));
        let original_one = bank
            .bright_2x2([[0x4800, 0x4000, 0x3c00, 0x3c00], [0; 4], [0; 4], [0; 4]])
            .unwrap();
        assert_eq!(
            original_one,
            [
                0.09340143203735352,
                0.013238251209259033,
                0.005057007074356079,
                0.005057007074356079
            ]
        );
        assert!(bank.bright_2x2([[0x7e00; 4]; 4]).is_none());
        let mut sparse = [[0; 4]; 64];
        sparse[8 * 5 + 3] = [0x4800, 0x4000, 0x3c00, 0x3c00];
        sparse[8 * 2 + 1] = [0x4000, 0x4600, 0x3800, 0];
        assert_eq!(
            bank.seed_8x8(sparse),
            Some([0x1ed3, 0x1cc9, 0x0f12, 0x0d2d])
        );
        assert_eq!(off.seed_8x8(sparse), Some([0x068d; 4]));
        // Exact binary fractions used by the independent mixed native tile.
        let half_n = |n: usize, shift: usize| -> u16 {
            if n == 0 {
                return 0;
            }
            let high = n.ilog2() as usize;
            ((15 + high - shift) << 10 | ((n << (10 - high)) & 1023)) as u16
        };
        let mut varied = std::array::from_fn(|i| {
            let y = i / 8;
            let x = i % 8;
            [
                half_n(x + y, 5),
                half_n(y, 4),
                half_n(x ^ y, 6),
                half_n((x + y) % 2, 0),
            ]
        });
        varied[8 * 5 + 3] = sparse[8 * 5 + 3];
        varied[8 * 2 + 1] = sparse[8 * 2 + 1];
        assert_eq!(
            bank.seed_8x8(varied),
            Some([0x21f2, 0x2120, 0x14f9, 0x22e0])
        );
        Ok(())
    }
}
