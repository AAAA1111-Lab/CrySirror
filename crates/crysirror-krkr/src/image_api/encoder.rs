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

// uyjulian/krglhwebp 93a814e6, TVPSaveAsWebP reads the third argument
// as WebPConfig metadata. The drawing preset starts at quality 100.
pub(super) fn webp(rt: &Rt, meta: Option<ObjectHandle>) -> Result<SaveFormat> {
    let mut config = crysirror_image::WebpLossyOptions::new(100.);
    config.sns_strength = 25;
    config.filter_sharpness = 6;
    let mut lossless = false;
    let mut filter = Some(6); // drawing strength 10 scaled from 100 to 63
    let mut automatic = false;
    if let Some(h) = meta {
        for (key, value) in rt.object_members(h) {
            let invalid = || TjsError::runtime(format!("invalid WebP option {key}"));
            let byte = |max: u8| -> Result<u8> {
                let n = u8::try_from(value.to_integer()?).map_err(|_| invalid())?;
                if n > max {
                    return Err(invalid());
                }
                Ok(n)
            };
            match key.as_str() {
                "lossless" => lossless = byte(1)? != 0,
                "quality" => {
                    config.quality = value.to_real()? as f32;
                    if !(0.0..=100.0).contains(&config.quality) {
                        return Err(invalid());
                    }
                }
                "method" => config.method = byte(6)?,
                "target_size" => {
                    let n = usize::try_from(value.to_integer()?).map_err(|_| invalid())?;
                    config.target_size = (n != 0).then_some(n);
                }
                "target_PSNR" => {
                    let n = value.to_real()? as f32;
                    if !n.is_finite() || n < 0. {
                        return Err(invalid());
                    }
                    config.target_psnr = (n != 0.).then_some(n);
                }
                "alpha_quality" => config.alpha_quality = byte(100)?,
                "exact" => config.exact = byte(1)? != 0,
                "segments" => {
                    config.segments = byte(4)?;
                    if config.segments == 0 {
                        return Err(invalid());
                    }
                }
                "sns_strength" => config.sns_strength = byte(100)?,
                "filter_type" => config.simple_filter = byte(1)? == 0,
                "filter_sharpness" => config.filter_sharpness = byte(7)?,
                "filter_strength" => filter = Some(((u16::from(byte(100)?) * 63 + 50) / 100) as u8),
                "autofilter" => automatic = byte(1)? != 0,
                _ => (),
            }
        }
    }
    if !automatic {
        config.filter_level = filter
    }
    Ok(SaveFormat::WebP((!lossless).then_some(config)))
}
