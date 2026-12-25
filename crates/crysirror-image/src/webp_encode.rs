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
    encode_checked(surface, options)
}

#[cfg(not(target_arch = "wasm32"))]
fn encode_checked(surface: &ImageSurface, options: Options) -> Result<Vec<u8>> {
    use libwebp_sys::WebPImageHint::*;
    let (w, h) = (surface.width, surface.height);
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

// wasm32-unknown-unknown has no C library. Keep the browser encoder on
// the shared Rust codecs and reject overrides they cannot represent.
#[cfg(any(target_arch = "wasm32", test))]
fn encode_portable(surface: &ImageSurface, o: Options) -> Result<Vec<u8>> {
    let byte = |v: i32, max: i32| -> Result<u8> {
        ensure!((0..=max).contains(&v), "invalid WebP parameter {v}");
        Ok(v as u8)
    };
    ensure!(
        (0.0..=100.0).contains(&o.quality)
            && o.target_psnr >= 0.0
            && o.target_size >= 0
            && o.segments >= 1,
        "invalid WebP encoding parameters"
    );
    let mut config = crate::WebpLossyOptions::new(o.quality);
    config.method = byte(o.method, 6)?;
    config.target_size = (o.target_size > 0).then_some(o.target_size as usize);
    config.target_psnr = (o.target_psnr > 0.).then_some(o.target_psnr);
    config.alpha_quality = byte(o.alpha_quality, 100)?;
    config.segments = byte(o.segments, 4)?;
    config.sns_strength = byte(o.sns_strength, 100)?;
    let level = (u16::from(byte(o.filter_strength, 100)?) * 63 + 50) / 100;
    config.filter_level = (byte(o.autofilter, 1)? == 0).then_some(level as u8);
    config.filter_sharpness = byte(o.filter_sharpness, 7)?;
    config.simple_filter = byte(o.filter_type, 1)? == 0;
    config.exact = byte(o.exact, 1)? != 0;
    let defaults = Options::default();
    macro_rules! require_defaults {
        ($($field:ident),*) => {
            $(ensure!(o.$field == defaults.$field, "WebP control {} requires libwebp", stringify!($field));)*
        };
    }
    require_defaults!(
        image_hint,
        alpha_compression,
        alpha_filtering,
        pass,
        show_compressed,
        preprocessing,
        partitions,
        partition_limit,
        emulate_jpeg_size,
        thread_level,
        low_memory,
        near_lossless,
        use_delta_palette,
        use_sharp_yuv,
        qmin,
        qmax
    );
    if byte(o.lossless, 1)? != 0 {
        return crate::encode_webp_lossless(surface);
    }
    crate::encode_webp_lossy(surface.width, surface.height, &surface.rgba, config)
}

#[cfg(target_arch = "wasm32")]
use encode_portable as encode_checked;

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

#[test]
fn browser_webp_modes_and_unsupported_controls() -> Result<()> {
    let surface = ImageSurface {
        width: 2,
        height: 1,
        rgba: vec![21, 32, 43, 0, 6, 7, 8, 255],
    };
    for lossless in [0, 1] {
        let data = encode_portable(
            &surface,
            Options {
                lossless,
                quality: 82.0,
                exact: 1,
                ..Options::default()
            },
        )?;
        let pixels = image::load_from_memory(&data)?.to_rgba8();
        assert_eq!(pixels.dimensions(), (2, 1));
        assert_eq!((pixels.as_raw()[3], pixels.as_raw()[7]), (0, 255));
        if lossless != 0 {
            assert_eq!(pixels.as_raw(), &surface.rgba);
        }
    }
    for options in [
        Options {
            segments: 0,
            ..Options::default()
        },
        Options {
            near_lossless: 70,
            ..Options::default()
        },
    ] {
        assert!(encode_portable(&surface, options).is_err());
    }
    Ok(())
}
