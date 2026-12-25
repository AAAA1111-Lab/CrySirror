// SPDX-License-Identifier: MPL-2.0
//! Drawing preset and advanced libwebp encoder controls.
use crate::{ImageSurface, rgba_len};
use anyhow::{Result, ensure};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub lossless: i32,
    pub quality: f32,
    pub method: i32,
    pub image_hint: i32,
    pub target_size: i32,
    pub target_psnr: f32,
    pub segments: i32,
    pub sns_strength: i32,
    pub filter_strength: i32,
    pub filter_sharpness: i32,
    pub filter_type: i32,
    pub autofilter: i32,
    pub alpha_compression: i32,
    pub alpha_filtering: i32,
    pub alpha_quality: i32,
    pub pass: i32,
    pub show_compressed: i32,
    pub preprocessing: i32,
    pub partitions: i32,
    pub partition_limit: i32,
    pub emulate_jpeg_size: i32,
    pub thread_level: i32,
    pub low_memory: i32,
    pub near_lossless: i32,
    pub exact: i32,
    pub use_delta_palette: i32,
    pub use_sharp_yuv: i32,
    pub qmin: i32,
    pub qmax: i32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            lossless: 0,
            quality: 100.0,
            method: 4,
            image_hint: 0,
            target_size: 0,
            target_psnr: 0.0,
            segments: 4,
            sns_strength: 25,
            filter_strength: 10,
            filter_sharpness: 6,
            filter_type: 1,
            autofilter: 0,
            alpha_compression: 1,
            alpha_filtering: 1,
            alpha_quality: 100,
            pass: 1,
            show_compressed: 0,
            preprocessing: 0,
            partitions: 0,
            partition_limit: 0,
            emulate_jpeg_size: 0,
            thread_level: 0,
            low_memory: 0,
            near_lossless: 100,
            exact: 0,
            use_delta_palette: 0,
            use_sharp_yuv: 0,
            qmin: 0,
            qmax: 100,
        }
    }
}

pub fn encode(surface: &ImageSurface, options: Options) -> Result<Vec<u8>> {
    use libwebp_sys::WebPImageHint::*;
    let (w, h) = (surface.width, surface.height);
    ensure!(
        (1..=16383).contains(&w)
            && (1..=16383).contains(&h)
            && rgba_len(w, h)? == surface.rgba.len()
            && surface.rgba.len() <= 64 << 20,
        "invalid WebP surface"
    );
    ensure!(
        options.quality.is_finite() && options.target_psnr.is_finite(),
        "nonfinite WebP control"
    );
    let config = webp::WebPConfig {
        image_hint: match options.image_hint {
            0 => WEBP_HINT_DEFAULT,
            1 => WEBP_HINT_PICTURE,
            2 => WEBP_HINT_PHOTO,
            3 => WEBP_HINT_GRAPH,
            _ => anyhow::bail!("invalid WebP image_hint"),
        },
        lossless: options.lossless,
        quality: options.quality,
        method: options.method,
        target_size: options.target_size,
        target_PSNR: options.target_psnr,
        segments: options.segments,
        sns_strength: options.sns_strength,
        filter_strength: options.filter_strength,
        filter_sharpness: options.filter_sharpness,
        filter_type: options.filter_type,
        autofilter: options.autofilter,
        alpha_compression: options.alpha_compression,
        alpha_filtering: options.alpha_filtering,
        alpha_quality: options.alpha_quality,
        pass: options.pass,
        show_compressed: options.show_compressed,
        preprocessing: options.preprocessing,
        partitions: options.partitions,
        partition_limit: options.partition_limit,
        emulate_jpeg_size: options.emulate_jpeg_size,
        thread_level: options.thread_level,
        low_memory: options.low_memory,
        near_lossless: options.near_lossless,
        exact: options.exact,
        use_delta_palette: options.use_delta_palette,
        use_sharp_yuv: options.use_sharp_yuv,
        qmin: options.qmin,
        qmax: options.qmax,
    };
    let bytes = webp::Encoder::from_rgba(&surface.rgba, w, h)
        .encode_advanced(&config)
        .map_err(|e| anyhow::anyhow!("WebP encode failed: {e:?}"))?;
    Ok(bytes.to_vec())
}

#[test]
fn lossless_exact_keeps_hidden_rgb() -> Result<()> {
    let input = ImageSurface {
        width: 2,
        height: 1,
        rgba: vec![21, 32, 43, 0, 6, 7, 8, 255],
    };
    let data = encode(
        &input,
        Options {
            lossless: 1,
            exact: 1,
            method: 6,
            ..Options::default()
        },
    )?;
    assert_eq!(
        image::load_from_memory(&data)?.to_rgba8().as_raw(),
        &input.rgba
    );
    assert!(
        encode(
            &input,
            Options {
                pass: 11,
                ..Options::default()
            }
        )
        .is_err()
    );
    Ok(())
}
