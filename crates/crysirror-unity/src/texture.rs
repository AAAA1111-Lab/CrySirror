// SPDX-License-Identifier: MPL-2.0
//! Texture2D level-0 decoding to top-down RGBA8. Unity stores rows bottom-up.
use crate::classes::Texture2D;
use anyhow::{bail, ensure, Context, Result};
use crysirror_image::ImageSurface;

pub const ALPHA8: i32 = 1;
pub const ARGB4444: i32 = 2;
pub const RGB24: i32 = 3;
pub const RGBA32: i32 = 4;
pub const ARGB32: i32 = 5;
pub const RGB565: i32 = 7;
pub const DXT1: i32 = 10;
pub const DXT5: i32 = 12;

/// Level 0 as top-down RGBA8.
pub fn decode(t: &Texture2D) -> Result<ImageSurface> {
    ensure!(t.width > 0 && t.height > 0, "empty Unity texture {}", t.name);
    let (w, h) = (t.width as usize, t.height as usize);
    let pixels = w.checked_mul(h).context("Unity texture size")?;
    ensure!(pixels <= crysirror_image::MAX_DECODED_BYTES / 4, "Unity texture exceeds the decode limit");
    let take = |n: usize| t.data.get(..n).context("truncated Unity texture data");
    let mut rgba = Vec::with_capacity(pixels * 4);
    match t.format {
        ALPHA8 => take(pixels)?.iter().for_each(|a| rgba.extend([255, 255, 255, *a])),
        ARGB4444 => {
            for p in take(pixels * 2)?.chunks_exact(2) {
                let v = u16::from_le_bytes([p[0], p[1]]);
                let n = |s: u16| (((v >> s) & 0xf) as u8) * 17;
                rgba.extend([n(8), n(4), n(0), n(12)]);
            }
        }
        RGB24 => take(pixels * 3)?.chunks_exact(3).for_each(|p| rgba.extend([p[0], p[1], p[2], 255])),
        RGBA32 => rgba.extend_from_slice(take(pixels * 4)?),
        ARGB32 => take(pixels * 4)?.chunks_exact(4).for_each(|p| rgba.extend([p[1], p[2], p[3], p[0]])),
        RGB565 => {
            for p in take(pixels * 2)?.chunks_exact(2) {
                let v = u16::from_le_bytes([p[0], p[1]]);
                let r = (v >> 11) as u8;
                let g = ((v >> 5) & 63) as u8;
                let b = (v & 31) as u8;
                rgba.extend([(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2), 255]);
            }
        }
        DXT1 | DXT5 => {
            use crysirror_image::block_compressed::Block;
            let kind = if t.format == DXT1 { Block::Bc1 } else { Block::Bc3 };
            rgba = crysirror_image::decode_dxt_level(
                kind, t.width, t.height, take(kind.level_bytes(t.width, t.height))?,
            )?.rgba;
        }
        other => bail!("unsupported Unity texture format {other} ({})", t.name),
    }
    let row = w * 4;
    for y in 0..h / 2 {
        let (top, bottom) = rgba.split_at_mut((h - 1 - y) * row);
        top[y * row..][..row].swap_with_slice(&mut bottom[..row]);
    }
    Ok(ImageSurface { width: t.width, height: t.height, rgba })
}

/// Unity 5.6 standalone Texture2D, including its optional sibling .resS stream.
pub fn decode_56(bytes: &[u8], open: impl FnOnce(&str) -> Result<std::sync::Arc<dyn crysirror_core::service::AssetReader>>) -> Result<ImageSurface> {
    use crate::reader::Reader;
    let mut r = Reader::new(bytes);
    let name = r.string()?;
    let (width, height) = (r.u32()?, r.u32()?);
    ensure!(width > 0 && height > 0 && u64::from(width)*u64::from(height) <= 64 << 20, "Unity texture dimensions");
    let _size = r.u32()?;
    let format = r.i32()?;
    let mipmap = r.i32()? > 1;
    r.take(2)?;
    r.align()?;
    let image_count = r.i32()?;
    ensure!(image_count == 1 && r.i32()? == 2, "expected a single 2D image");
    let filter_mode = r.i32()?;
    r.take(8)?;
    let wrap_mode = r.i32()?;
    r.take(8)?;
    let embedded = r.bytes()?;
    let data = if !embedded.is_empty() {
        embedded.to_vec()
    } else {
        let offset = u64::from(r.u32()?);
        let size = r.u32()? as usize;
        let path = r.string()?;
        ensure!(size <= 256 << 20, "Unity texture stream size");
        let reader = open(&path)?;
        ensure!(offset + size as u64 <= reader.len()?, "Unity texture stream outside source");
        let mut out = vec![0; size];
        super::read_exact(reader.as_ref(), offset, &mut out)?;
        out
    };
    decode(&Texture2D { name, width, height, format, mipmap, image_count, filter_mode, wrap_mode, data })
}
