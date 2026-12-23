// SPDX-License-Identifier: MPL-2.0
//! `PRT` bitmaps: 8-bit palette or 24-bit BGR rows, bottom-up and padded to four
//! bytes, optionally followed by a top-down 8-bit alpha plane.

use crate::bytes::{self, MAX_UNPACKED};
use anyhow::{Result, bail, ensure};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// Placement stored by version 0x66 images; `offset[0]` is the left edge inside an
    /// image of `base_width`.
    pub offset: [i32; 2],
    pub base_width: u32,
    pub has_alpha: bool,
    pub rgba: Vec<u8>,
}

pub fn decode(data: &[u8]) -> Result<Image> {
    ensure!(data.starts_with(b"PRT\0"), "not a PRT image");
    let version = bytes::u16(data, 4)?;
    ensure!(
        matches!(version, 0x65 | 0x66),
        "unknown PRT version {version:#x}"
    );
    let bits = bytes::u16(data, 6)?;
    let palette_at = usize::from(bytes::u16(data, 8)?);
    let pixels_at = usize::from(bytes::u16(data, 0xa)?);
    let mut width = u32::from(bytes::u16(data, 0xc)?);
    let mut height = u32::from(bytes::u16(data, 0xe)?);
    let base_width = width;
    let has_alpha = bytes::u32(data, 0x10)? != 0;
    let mut offset = [0; 2];
    if version == 0x66 {
        offset = [
            bytes::u32(data, 0x14)? as i32,
            bytes::u32(data, 0x18)? as i32,
        ];
        let wide = [bytes::u32(data, 0x1c)?, bytes::u32(data, 0x20)?];
        width = if wide[0] != 0 { wide[0] } else { width };
        height = if wide[1] != 0 { wide[1] } else { height };
    }
    ensure!(
        width > 0 && height > 0 && u64::from(width) * u64::from(height) <= MAX_UNPACKED as u64 / 4,
        "invalid PRT size {width}x{height}"
    );
    let (w, h) = (width as usize, height as usize);
    let bytes_per_pixel = match bits {
        8 => 1,
        24 => 3,
        _ => bail!("PRT with {bits} bits per pixel is not implemented"),
    };
    let stride = (w * bytes_per_pixel).next_multiple_of(4);
    let color = bytes::slice(data, pixels_at, stride * h)?;
    let alpha = if has_alpha {
        Some(bytes::slice(data, pixels_at + stride * h, w * h)?)
    } else {
        None
    };
    let palette = if bits == 8 {
        Some(bytes::slice(data, palette_at, 0x400)?)
    } else {
        None
    };
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = &color[(h - 1 - y) * stride..];
        let alpha_row = alpha.map(|plane| &plane[y * w..]);
        for x in 0..w {
            let bgr = match palette {
                Some(palette) => &palette[usize::from(row[x]) * 4..],
                None => &row[x * 3..],
            };
            rgba.extend([bgr[2], bgr[1], bgr[0], alpha_row.map_or(255, |row| row[x])]);
        }
    }
    Ok(Image {
        width,
        height,
        offset,
        base_width,
        has_alpha,
        rgba,
    })
}
