// SPDX-License-Identifier: MPL-2.0
//! krkr2 dec49af9 layerExDraw/manual.tjs and LayerExDraw.cpp.
//! Use the documented dictionary values. The old callback accidentally
//! read the enumeration flags and also spelled transform as "tansform".
use super::*;
use crysirror_image::{
    bmp_encode::BmpDepth,
    raster_save::{Compression, Format, Palette, Transform},
};

pub(super) fn options(rt: &Rt, mime: &str, options: Option<ObjectHandle>) -> Result<SaveFormat> {
    let mime = mime.to_ascii_lowercase();
    let mut quality = 75;
    let mut depth = None;
    let mut transform = Transform::None;
    let mut interlaced = false;
    let mut progressive = false;
    let mut gif87 = false;
    let mut fax = None;
    let mut compression = Compression::None;
    if let Some(options) = options {
        for (key, value) in rt.object_members(options) {
            let v = value.to_integer()?;
            if v < 0 {
                continue;
            }
            match (key.as_str(), mime.as_str(), v) {
                ("quality", "image/jpeg", _) => quality = v.min(100) as u8,
                ("depth", _, _) => depth = Some(v),
                ("version", "image/gif", 9 | 10) => gif87 = v == 9,
                ("scanmethod", "image/gif", 7 | 8) => interlaced = v == 7,
                ("render", "image/jpeg", 11 | 12) => progressive = v == 11,
                ("compression", "image/tiff", 2) => compression = Compression::Lzw,
                ("compression", "image/tiff", 3 | 4) => fax = Some(v == 4),
                ("compression", "image/tiff", 5) => compression = Compression::PackBits,
                ("compression", "image/tiff" | "image/bmp", 6) => compression = Compression::None,
                ("transform" | "tansform", _, 13..=17) => {
                    transform = match v {
                        13 => Transform::Rotate90,
                        14 => Transform::Rotate180,
                        15 => Transform::Rotate270,
                        16 => Transform::FlipHorizontal,
                        _ => Transform::FlipVertical,
                    }
                }
                _ => {
                    return Err(unsupported(
                        "saveImage",
                        &format!("{mime} parameter {key}={v}"),
                    ));
                }
            }
        }
    }
    let palette = match depth {
        Some(1) => Some(Palette::Mono),
        Some(4) => Some(Palette::Windows16),
        Some(8) => Some(Palette::Dither252),
        _ => None,
    };
    let format = match (mime.as_str(), depth) {
        ("image/bmp", _) => Format::Bmp(match depth.unwrap_or(24) {
            1 => BmpDepth::Mono,
            4 => BmpDepth::Indexed16,
            8 => BmpDepth::Dither252,
            24 => BmpDepth::Bgr24,
            32 => BmpDepth::Bgra32,
            _ => return Err(unsupported("saveImage", "BMP depth")),
        }),
        ("image/jpeg", None | Some(24)) => Format::Jpeg {
            quality,
            progressive,
        },
        ("image/png", _) if palette.is_some() => Format::IndexedPng(palette.unwrap()),
        ("image/png", None | Some(24 | 32)) => Format::Png {
            alpha: depth != Some(24),
        },
        ("image/tiff", _) if fax.is_some() => {
            let group4 = fax.unwrap();
            if !matches!(depth, None | Some(1)) {
                return Err(unsupported("saveImage", "CCITT requires monochrome TIFF"));
            }
            Format::FaxTiff { group4 }
        }
        ("image/tiff", _) if palette.is_some() => {
            Format::IndexedTiff(palette.unwrap(), compression)
        }
        ("image/tiff", None | Some(24 | 32)) => Format::Tiff {
            alpha: depth != Some(24),
            compression,
        },
        ("image/gif", None | Some(8)) => Format::Gif { gif87, interlaced },
        _ => return Err(unsupported("saveImage", &format!("{mime} depth {depth:?}"))),
    };
    Ok(SaveFormat::Draw(format, transform))
}
