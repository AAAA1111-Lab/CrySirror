// SPDX-License-Identifier: MPL-2.0
//! PowerVR texture containers (`.pvr` version 2 and 3) and ETC1 `.pkm`
//! files as cocos2d-x reads them (`platform/CCImage.cpp`
//! `initWithPVRv2Data`/`initWithPVRv3Data`/`initWithETCData`, MIT): the top
//! mip level of the uncompressed formats (RGBA8888, BGRA8888, RGBA4444,
//! RGBA5551, RGB565, RGB888, A8, I8/L8, AI88/LA88), PVRTC 2/4 bpp and ETC1,
//! decoded to straight-alpha RGBA. PVR v3 files flagged premultiplied
//! (and v2 files when the caller says so, `setPVRImagesHavePremultipliedAlpha`)
//! are converted back to straight alpha.
use crate::block_compressed::{self, Block};
use crate::{ImageSurface, MAX_DECODED_BYTES};
use anyhow::{Context, Result, bail, ensure};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Rgba8888,
    Bgra8888,
    Rgba4444,
    Rgba5551,
    Rgb565,
    Rgb888,
    A8,
    L8,
    La88,
    Block(Block),
}

fn u32le(b: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(b.get(at..at + 4).context("truncated PVR header")?.try_into()?))
}

pub fn is_pvr(bytes: &[u8]) -> bool {
    bytes.get(44..48) == Some(b"PVR!") || bytes.starts_with(&[0x50, 0x56, 0x52, 0x03])
}
pub fn is_pkm(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PKM ")
}

fn unpack(format: Format, w: u32, h: u32, data: &[u8]) -> Result<ImageSurface> {
    let pixels = (w as usize).checked_mul(h as usize).context("texture size")?;
    ensure!(pixels > 0 && pixels * 4 <= MAX_DECODED_BYTES, "texture exceeds the decode limit");
    let bpp = match format {
        Format::Rgba8888 | Format::Bgra8888 => 4,
        Format::Rgba4444 | Format::Rgba5551 | Format::Rgb565 | Format::La88 => 2,
        Format::Rgb888 => 3,
        Format::A8 | Format::L8 => 1,
        Format::Block(b) => return block_compressed::decode(b, w, h, data),
    };
    ensure!(data.len() >= pixels * bpp, "truncated PVR pixel data");
    let mut rgba = Vec::with_capacity(pixels * 4);
    let x4 = |v: u16| (v as u8 & 15) * 17;
    let x5 = |v: u16| { let c = (v & 31) as u8; (c << 3) | (c >> 2) };
    let x6 = |v: u16| { let c = (v & 63) as u8; (c << 2) | (c >> 4) };
    for i in 0..pixels {
        let p = &data[i * bpp..i * bpp + bpp];
        let px: [u8; 4] = match format {
            Format::Rgba8888 => [p[0], p[1], p[2], p[3]],
            Format::Bgra8888 => [p[2], p[1], p[0], p[3]],
            Format::Rgb888 => [p[0], p[1], p[2], 255],
            Format::A8 => [255, 255, 255, p[0]],
            Format::L8 => [p[0], p[0], p[0], 255],
            Format::La88 => [p[0], p[0], p[0], p[1]],
            _ => {
                let v = u16::from_le_bytes([p[0], p[1]]);
                match format {
                    Format::Rgba4444 => [x4(v >> 12), x4(v >> 8), x4(v >> 4), x4(v)],
                    Format::Rgba5551 => [x5(v >> 11), x5(v >> 6), x5(v >> 1), if v & 1 != 0 { 255 } else { 0 }],
                    _ => [x5(v >> 11), x6(v >> 5), x5(v), 255],
                }
            }
        };
        rgba.extend_from_slice(&px);
    }
    Ok(ImageSurface { width: w, height: h, rgba })
}

fn unpremultiply(s: &mut ImageSurface) {
    for p in s.rgba.chunks_exact_mut(4) {
        let a = u32::from(p[3]);
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

/// The top level of a PVR v2/v3 texture. `v2_premultiplied` is the
/// application's `setPVRImagesHavePremultipliedAlpha` setting.
pub fn decode_pvr(bytes: &[u8], v2_premultiplied: bool) -> Result<ImageSurface> {
    if bytes.get(44..48) == Some(b"PVR!") {
        let header = u32le(bytes, 0)? as usize;
        let (h, w, flags) = (u32le(bytes, 4)?, u32le(bytes, 8)?, u32le(bytes, 16)?);
        let format = match flags & 0xff {
            0x10 => Format::Rgba4444,
            0x11 => Format::Rgba5551,
            0x12 => Format::Rgba8888,
            0x13 => Format::Rgb565,
            0x15 => Format::Rgb888,
            0x16 => Format::L8,
            0x17 => Format::La88,
            0x18 => Format::Block(Block::Pvrtc2),
            0x19 => Format::Block(Block::Pvrtc4),
            0x1a => Format::Bgra8888,
            0x1b => Format::A8,
            other => bail!("unsupported PVR v2 pixel format {other:#x}"),
        };
        let mut s = unpack(format, w, h, bytes.get(header..).context("truncated PVR data")?)?;
        if flags & 0x10000 != 0 {
            // kPVR2TextureFlagVerticalFlip: rows stored bottom-up.
            let row = w as usize * 4;
            let flipped: Vec<u8> = s.rgba.chunks_exact(row).rev().flatten().copied().collect();
            s.rgba = flipped;
        }
        if v2_premultiplied {
            unpremultiply(&mut s);
        }
        return Ok(s);
    }
    ensure!(bytes.len() >= 52 && u32le(bytes, 0)? == 0x0352_5650, "not a PVR texture");
    let flags = u32le(bytes, 4)?;
    let pixel = u64::from_le_bytes(bytes[8..16].try_into()?);
    let (h, w) = (u32le(bytes, 24)?, u32le(bytes, 28)?);
    let meta = u32le(bytes, 48)? as usize;
    let format = match pixel {
        0 | 1 => Format::Block(Block::Pvrtc2),
        2 | 3 => Format::Block(Block::Pvrtc4),
        6 => Format::Block(Block::Etc1),
        0x0808_0808_6172_6762 => Format::Bgra8888,
        0x0808_0808_6162_6772 => Format::Rgba8888,
        0x0404_0404_6162_6772 => Format::Rgba4444,
        0x0105_0505_6162_6772 => Format::Rgba5551,
        0x0005_0605_0062_6772 => Format::Rgb565,
        0x0008_0808_0062_6772 => Format::Rgb888,
        0x0000_0008_0000_0061 => Format::A8,
        0x0000_0008_0000_006c => Format::L8,
        0x0000_0808_0000_616c => Format::La88,
        other => bail!("unsupported PVR v3 pixel format {other:#018x}"),
    };
    let mut s = unpack(format, w, h, bytes.get(52 + meta..).context("truncated PVR data")?)?;
    if flags & 0x02 != 0 {
        unpremultiply(&mut s);
    }
    Ok(s)
}

/// An ETC1 `.pkm` file (16-byte big-endian header).
pub fn decode_pkm(bytes: &[u8]) -> Result<ImageSurface> {
    ensure!(is_pkm(bytes) && bytes.len() >= 16, "not a PKM texture");
    let be = |at: usize| u16::from_be_bytes([bytes[at], bytes[at + 1]]) as u32;
    let (ew, eh) = (be(8), be(10));
    let (w, h) = (be(12), be(14));
    let full = block_compressed::decode(Block::Etc1, ew, eh, &bytes[16..])?;
    if (w, h) == (ew, eh) {
        return Ok(full);
    }
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as usize {
        let at = y * ew as usize * 4;
        rgba.extend_from_slice(&full.rgba[at..at + w as usize * 4]);
    }
    Ok(ImageSurface { width: w, height: h, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pvr3_rgba4444_and_v2_rgb565_unpack() {
        let mut v3 = vec![0u8; 52];
        v3[0..4].copy_from_slice(&0x0352_5650u32.to_le_bytes());
        v3[8..16].copy_from_slice(&0x0404_0404_6162_6772u64.to_le_bytes());
        v3[24..28].copy_from_slice(&1u32.to_le_bytes());
        v3[28..32].copy_from_slice(&2u32.to_le_bytes());
        v3.extend_from_slice(&[0x0f, 0xf0, 0xff, 0x00]); // R=15,G=0,B=0,A=15 ; R=0,G=15...
        let s = decode_pvr(&v3, false).unwrap();
        assert_eq!((s.width, s.height), (2, 1));
        assert_eq!(&s.rgba[..4], &[255, 0, 0, 255]);
        assert_eq!(&s.rgba[4..8], &[0, 0, 255, 255]);

        let mut v2 = vec![0u8; 52];
        v2[0..4].copy_from_slice(&52u32.to_le_bytes());
        v2[4..8].copy_from_slice(&1u32.to_le_bytes());
        v2[8..12].copy_from_slice(&1u32.to_le_bytes());
        v2[16..20].copy_from_slice(&0x13u32.to_le_bytes());
        v2[44..48].copy_from_slice(b"PVR!");
        v2.extend_from_slice(&0x07e0u16.to_le_bytes());
        assert_eq!(decode_pvr(&v2, false).unwrap().rgba, vec![0, 255, 0, 255]);
    }
}
