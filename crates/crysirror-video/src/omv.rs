// SPDX-License-Identifier: MPL-2.0
//! Bounded OMV metadata and plane conversion, independent of any VM or host.
use anyhow::{Result, anyhow, bail, ensure};
pub const OMV_THEORA_TYPE_RGB: u32 = 0;
pub const OMV_THEORA_TYPE_RGBA: u32 = 1;
pub const OMV_THEORA_TYPE_YUV: u32 = 2;
#[derive(Debug, Clone)]
pub struct OmvHeader {
    pub header_size: u32,
    pub version: u32,
    pub theora_type: u32,
    pub display_width: u32,
    pub display_height: u32,
    pub frame_time_us: u32,
    pub max_data_size: u32,
    pub page_count_hint: u32,
    pub packet_count_hint: u32,
}
fn read_omv_header_from_bytes(buf: &[u8]) -> Result<OmvHeader> {
    if buf.len() < 0x58 {
        bail!("OMV header too small");
    }
    let header_size = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let version = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
    let theora_type = u32::from_le_bytes([buf[0x28], buf[0x29], buf[0x2a], buf[0x2b]]);
    let display_width = u32::from_le_bytes([buf[0x2c], buf[0x2d], buf[0x2e], buf[0x2f]]);
    let display_height = u32::from_le_bytes([buf[0x30], buf[0x31], buf[0x32], buf[0x33]]);
    let frame_time_us = u32::from_le_bytes([buf[0x3c], buf[0x3d], buf[0x3e], buf[0x3f]]);
    let max_data_size = u32::from_le_bytes([buf[0x40], buf[0x41], buf[0x42], buf[0x43]]);
    let page_count_hint = u32::from_le_bytes([buf[0x4c], buf[0x4d], buf[0x4e], buf[0x4f]]);
    let packet_count_hint = u32::from_le_bytes([buf[0x50], buf[0x51], buf[0x52], buf[0x53]]);
    if header_size < 0x58 {
        bail!("invalid OMV header size: {header_size:#x}");
    }
    if theora_type > OMV_THEORA_TYPE_YUV {
        bail!("invalid OMV theora type: {theora_type}");
    }
    if display_width == 0 || display_height == 0 {
        bail!(
            "invalid OMV display size: {}x{}",
            display_width,
            display_height
        );
    }
    Ok(OmvHeader {
        header_size,
        version,
        theora_type,
        display_width,
        display_height,
        frame_time_us,
        max_data_size,
        page_count_hint,
        packet_count_hint,
    })
}

fn extract_ogg_from_bytes(bytes: &[u8]) -> Result<Vec<u8>> {
    let needle = b"OggS";
    let pos = bytes
        .windows(needle.len())
        .position(|w| w == needle)
        .ok_or_else(|| anyhow!("OggS not found in OMV payload"))?;
    Ok(bytes[pos..].to_vec())
}

fn omv_plane_layout(
    frame_width: i32,
    frame_height: i32,
    fmt: i32,
) -> (usize, usize, usize, usize, usize) {
    // The decoder now transports the complete th_decode_ycbcr_out() planes,
    // not the Theora picture rectangle. Plane sizes therefore follow the
    // coded-frame geometry and pixel format regardless of the Siglus OMV
    // interpretation (RGB/RGBA/YUV). RGB/RGBA assets used by the original
    // engine are 4:4:4, so all three planes are full-size in those files.
    let w = frame_width.max(1) as usize;
    let h = frame_height.max(1) as usize;
    let y_len = w.saturating_mul(h);
    let (uv_w, uv_h) = yuv_plane_size(frame_width, frame_height, fmt);
    let uv_len = uv_w.saturating_mul(uv_h);
    (uv_w, uv_h, y_len, uv_len, uv_len)
}

fn convert_omv_frame_to_size(
    data: &[u8],
    frame_width: i32,
    frame_height: i32,
    fmt: i32,
    display_width: i32,
    display_height: i32,
    theora_type: u32,
    output_width: usize,
    output_height: usize,
) -> Vec<u8> {
    // tona3 does not apply Theora pic_x/pic_y to OMV video. It asks
    // th_decode_ycbcr_out() for the decoded planes, starts at plane.data, and
    // advances each row by the plane stride while using the OMV header's
    // theora_size as the visible rectangle. `data` is the same set of full
    // decoded planes repacked tightly, so frame_width/frame_height are the
    // source strides here and display_width/display_height are the output size.
    let (uv_w, _uv_h, y_plane_len, u_plane_len, _v_plane_len) =
        omv_plane_layout(frame_width, frame_height, fmt);
    let planes = PackedOmvPlanes {
        data,
        offsets: [0, y_plane_len, y_plane_len.saturating_add(u_plane_len)],
        widths: [frame_width.max(1) as usize, uv_w, uv_w],
    };
    convert_omv_planes_to_size(
        &planes,
        frame_width,
        frame_height,
        fmt,
        display_width,
        display_height,
        theora_type,
        output_width,
        output_height,
    )
}

trait OmvPlanes {
    /// Plane `pli`'s sample at (`x`, `y`), or `default` outside it.
    fn sample(&self, pli: usize, x: usize, y: usize, default: u8) -> u8;

    /// Row `y` of plane `pli` as `len` bytes, when byte `x` of it is
    /// `sample(pli, x, y, _)` for every `x < len` (None otherwise).
    fn row(&self, pli: usize, y: usize, len: usize) -> Option<&[u8]>;
}

/// The planes repacked tightly one after another (worker messages).
struct PackedOmvPlanes<'a> {
    data: &'a [u8],
    offsets: [usize; 3],
    widths: [usize; 3],
}

impl OmvPlanes for PackedOmvPlanes<'_> {
    fn sample(&self, pli: usize, x: usize, y: usize, default: u8) -> u8 {
        get_plane_sample(
            self.data,
            self.offsets[pli],
            self.widths[pli],
            x,
            y,
            default,
        )
    }

    fn row(&self, pli: usize, y: usize, len: usize) -> Option<&[u8]> {
        let width = self.widths[pli];
        if width == 0 {
            return None;
        }
        let start = self.offsets[pli].checked_add(y.checked_mul(width)?)?;
        self.data.get(start..start.checked_add(len)?)
    }
}

fn bilinear_omv_sample(
    planes: &impl OmvPlanes,
    pli: usize,
    x: (usize, usize, u32),
    y: (usize, usize, u32),
    default: u8,
) -> u8 {
    let (x0, x1, fx) = x;
    let (y0, y1, fy) = y;
    let p00 = u64::from(planes.sample(pli, x0, y0, default));
    let p10 = u64::from(planes.sample(pli, x1, y0, default));
    let p01 = u64::from(planes.sample(pli, x0, y1, default));
    let p11 = u64::from(planes.sample(pli, x1, y1, default));
    const ONE: u64 = 1 << 16;
    let fx = u64::from(fx);
    let fy = u64::from(fy);
    let top = p00 * (ONE - fx) + p10 * fx;
    let bottom = p01 * (ONE - fx) + p11 * fx;
    ((top * (ONE - fy) + bottom * fy + (1 << 31)) >> 32) as u8
}

fn convert_omv_planes_to_size(
    planes: &impl OmvPlanes,
    frame_width: i32,
    frame_height: i32,
    fmt: i32,
    display_width: i32,
    display_height: i32,
    theora_type: u32,
    output_width: usize,
    output_height: usize,
) -> Vec<u8> {
    let mut rgba = Vec::new();
    convert_omv_planes_into(
        planes,
        frame_width,
        frame_height,
        fmt,
        display_width,
        display_height,
        theora_type,
        output_width,
        output_height,
        &mut rgba,
    );
    rgba
}

fn convert_omv_planes_into(
    planes: &impl OmvPlanes,
    frame_width: i32,
    frame_height: i32,
    fmt: i32,
    display_width: i32,
    display_height: i32,
    theora_type: u32,
    output_width: usize,
    output_height: usize,
    rgba: &mut Vec<u8>,
) {
    let sw = frame_width.max(1) as usize;
    let sh = frame_height.max(1) as usize;
    let dw = display_width.max(1) as usize;
    let dh = display_height.max(1) as usize;
    let (uv_w, uv_h) = yuv_plane_size(frame_width, frame_height, fmt);

    rgba.resize(
        output_width.saturating_mul(output_height).saturating_mul(4),
        0,
    );
    // Source column of each output column, and how much of a row they
    // span: rows are then read as slices (per-pixel sampling with a division
    // and bounds checks took longer than decoding a 1080p frame).
    let source_x: Vec<usize> = (0..output_width)
        .map(|out_x| out_x * dw / output_width)
        .collect();
    let row_len = source_x.last().map_or(0, |&x| x + 1);

    match (theora_type, fmt) {
        (OMV_THEORA_TYPE_RGB, _) => {
            for out_y in 0..output_height {
                let y = out_y * dh / output_height;
                if let (Some(b_row), Some(g_row), Some(r_row)) = (
                    planes.row(0, y, row_len),
                    planes.row(1, y, row_len),
                    planes.row(2, y, row_len),
                ) {
                    let out_row =
                        &mut rgba[out_y * output_width * 4..(out_y + 1) * output_width * 4];
                    for (px, &x) in out_row.chunks_exact_mut(4).zip(&source_x) {
                        px[0] = r_row[x];
                        px[1] = g_row[x];
                        px[2] = b_row[x];
                        px[3] = 0xff;
                    }
                    continue;
                }
                for out_x in 0..output_width {
                    let x = out_x * dw / output_width;
                    let b = planes.sample(0, x, y, 0);
                    let g = planes.sample(1, x, y, 0);
                    let r = planes.sample(2, x, y, 0);
                    let out = (out_y * output_width + out_x) * 4;
                    rgba[out] = r;
                    rgba[out + 1] = g;
                    rgba[out + 2] = b;
                    rgba[out + 3] = 0xff;
                }
            }
        }
        (OMV_THEORA_TYPE_RGBA, _) => {
            // Original layout: visible B/G/R occupy the first `dh` rows of
            // the three 4:4:4 planes. Alpha follows below that visible region:
            // top third in Y, middle third in U, bottom third in V.
            let alpha_h = dh.div_ceil(3);
            let alpha_h_2 = alpha_h * 2;
            for out_y in 0..output_height {
                let y = out_y * dh / output_height;
                let (a_pli, local_y) = if y < alpha_h {
                    (0, y)
                } else if y < alpha_h_2 {
                    (1, y - alpha_h)
                } else {
                    (2, y - alpha_h_2)
                };
                let alpha_y = dh.saturating_add(local_y);
                if let (Some(b_row), Some(g_row), Some(r_row), Some(a_row)) = (
                    planes.row(0, y, row_len),
                    planes.row(1, y, row_len),
                    planes.row(2, y, row_len),
                    planes.row(a_pli, alpha_y, row_len),
                ) {
                    let out_row =
                        &mut rgba[out_y * output_width * 4..(out_y + 1) * output_width * 4];
                    for (px, &x) in out_row.chunks_exact_mut(4).zip(&source_x) {
                        px[0] = r_row[x];
                        px[1] = g_row[x];
                        px[2] = b_row[x];
                        px[3] = a_row[x];
                    }
                    continue;
                }
                for out_x in 0..output_width {
                    let x = out_x * dw / output_width;
                    let b = planes.sample(0, x, y, 0);
                    let g = planes.sample(1, x, y, 0);
                    let r = planes.sample(2, x, y, 0);
                    let a = planes.sample(a_pli, x, alpha_y, 0xff);
                    let out = (out_y * output_width + out_x) * 4;
                    rgba[out] = r;
                    rgba[out + 1] = g;
                    rgba[out + 2] = b;
                    rgba[out + 3] = a;
                }
            }
        }
        (_, siglus_omv_decoder::TH_PF_444) => {
            // This is the exact tona3 YUV path: all three source planes are
            // sampled at the same x/y and the float result is truncated by the
            // C++ `(int)` cast before clamping.
            for out_y in 0..output_height {
                let y = out_y * dh / output_height;
                for out_x in 0..output_width {
                    let x = out_x * dw / output_width;
                    let yv = planes.sample(0, x, y, 0) as f32;
                    let u = planes.sample(1, x, y, 128) as f32 - 128.0;
                    let v = planes.sample(2, x, y, 128) as f32 - 128.0;
                    let out = (out_y * output_width + out_x) * 4;
                    rgba[out] = clamp_f(yv + 1.40200 * v);
                    rgba[out + 1] = clamp_f(yv - 0.34414 * u - 0.71414 * v);
                    rgba[out + 2] = clamp_f(yv + 1.77200 * u);
                    rgba[out + 3] = 0xff;
                }
            }
        }
        _ => {
            // Siglus-authored RGB/RGBA/YUV OMVs are 4:4:4 in the original
            // decoder path. Retain the existing 4:2:0/4:2:2 compatibility
            // fallback for nonstandard files, but base it on the full coded
            // frame rather than the Theora picture rectangle.
            let chroma_x: Vec<_> = (0..dw)
                .map(|x| centred_resample_coordinate(x, uv_w, sw))
                .collect();
            let chroma_y: Vec<_> = (0..dh)
                .map(|y| centred_resample_coordinate(y, uv_h, sh))
                .collect();

            for out_y in 0..output_height {
                let y = out_y * dh / output_height;
                let y_coord = chroma_y[y];
                for out_x in 0..output_width {
                    let x = out_x * dw / output_width;
                    let yv = planes.sample(0, x, y, 0) as f32;
                    let x_coord = chroma_x[x];
                    let u = bilinear_omv_sample(planes, 1, x_coord, y_coord, 128) as f32 - 128.0;
                    let v = bilinear_omv_sample(planes, 2, x_coord, y_coord, 128) as f32 - 128.0;

                    let out = (out_y * output_width + out_x) * 4;
                    rgba[out] = clamp_f(yv + 1.40200 * v);
                    rgba[out + 1] = clamp_f(yv - 0.34414 * u - 0.71414 * v);
                    rgba[out + 2] = clamp_f(yv + 1.77200 * u);
                    rgba[out + 3] = 0xff;
                }
            }
        }
    }
}

fn get_plane_sample(
    data: &[u8],
    plane_off: usize,
    plane_width: usize,
    x: usize,
    y: usize,
    default: u8,
) -> u8 {
    if plane_width == 0 {
        return default;
    }
    data.get(
        plane_off
            .saturating_add(y.saturating_mul(plane_width))
            .saturating_add(x),
    )
    .copied()
    .unwrap_or(default)
}

fn centred_resample_coordinate(
    output_index: usize,
    input_len: usize,
    output_len: usize,
) -> (usize, usize, u32) {
    if input_len <= 1 || output_len <= 1 {
        return (0, 0, 0);
    }

    // Map pixel centres instead of aligning sample corners. For a 2:1
    // subsampled plane this maps the first luma pixel to -0.25 chroma pixels
    // (clamped at the edge), and then advances by 0.5 per output pixel.
    let numerator = (2_i128 * output_index as i128 + 1) * input_len as i128 * (1_i128 << 15);
    let mut position = numerator / output_len as i128 - (1_i128 << 15);
    let max_position = ((input_len - 1) as i128) << 16;
    position = position.clamp(0, max_position);

    let i0 = (position >> 16) as usize;
    let i1 = (i0 + 1).min(input_len - 1);
    let fraction = (position & 0xFFFF) as u32;
    (i0, i1, fraction)
}

fn clamp_f(v: f32) -> u8 {
    if v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        v as u8
    }
}

fn yuv_plane_size(width: i32, height: i32, fmt: i32) -> (usize, usize) {
    let w = width.max(1) as usize;
    let h = height.max(1) as usize;
    match fmt {
        siglus_omv_decoder::TH_PF_420 => (w / 2, h / 2),
        siglus_omv_decoder::TH_PF_422 => (w / 2, h),
        siglus_omv_decoder::TH_PF_444 => (w, h),
        _ => (w / 2, h / 2),
    }
}

pub fn header(bytes: &[u8]) -> Result<OmvHeader> {
    let header = read_omv_header_from_bytes(bytes)?;
    crysirror_image::rgba_len(header.display_width, header.display_height)?;
    Ok(header)
}
pub fn embedded_ogg(bytes: &[u8]) -> Result<Vec<u8>> {
    ensure!(bytes.len() <= 1024 * 1024 * 1024, "OMV encoded byte budget");
    extract_ogg_from_bytes(bytes)
}
pub fn packed_len(width: i32, height: i32, fmt: i32) -> Result<usize> {
    ensure!(
        (1..=8192).contains(&width) && (1..=8192).contains(&height),
        "Theora coded size"
    );
    ensure!(
        matches!(
            fmt,
            siglus_omv_decoder::TH_PF_420
                | siglus_omv_decoder::TH_PF_422
                | siglus_omv_decoder::TH_PF_444
        ),
        "unsupported Theora chroma layout"
    );
    if fmt != siglus_omv_decoder::TH_PF_444 {
        ensure!(width % 2 == 0, "subsampled Theora coded width");
    }
    if fmt == siglus_omv_decoder::TH_PF_420 {
        ensure!(height % 2 == 0, "subsampled Theora coded height");
    }
    let (_, _, y, u, v) = omv_plane_layout(width, height, fmt);
    let n = y + u + v;
    ensure!(n <= 64 * 1024 * 1024, "Theora plane budget");
    Ok(n)
}
pub fn to_rgba(
    data: &[u8],
    width: i32,
    height: i32,
    fmt: i32,
    display_width: i32,
    display_height: i32,
    kind: u32,
) -> Result<Vec<u8>> {
    to_rgba_offset(data, width, height, fmt, display_width, display_height, kind, 0, 0)
}

/// Theora display-window conversion for a frame whose picture starts at
/// (`pic_x`, `pic_y`) inside the coded frame. OMV files ignore the offset
/// (native tona3 behaviour) but a plain Ogg/Theora stream positions its
/// display window explicitly, so those must honour it or the picture is
/// cropped from the wrong origin.
#[allow(clippy::too_many_arguments)]
pub fn to_rgba_offset(
    data: &[u8],
    width: i32,
    height: i32,
    fmt: i32,
    display_width: i32,
    display_height: i32,
    kind: u32,
    pic_x: i32,
    pic_y: i32,
) -> Result<Vec<u8>> {
    ensure!(
        data.len() == packed_len(width, height, fmt)?,
        "Theora plane input length"
    );
    crysirror_image::rgba_len(
        u32::try_from(display_width)?,
        u32::try_from(display_height)?,
    )?;
    ensure!(kind <= OMV_THEORA_TYPE_YUV, "OMV plane interpretation");
    ensure!(
        display_width <= width && display_height <= height,
        "OMV display exceeds coded frame"
    );
    ensure!(pic_x >= 0 && pic_y >= 0, "Theora picture offset negative");
    ensure!(
        pic_x
            .checked_add(display_width)
            .is_some_and(|end| end <= width)
            && pic_y
                .checked_add(display_height)
                .is_some_and(|end| end <= height),
        "Theora picture window exceeds coded frame"
    );
    if kind != OMV_THEORA_TYPE_YUV {
        ensure!(
            fmt == siglus_omv_decoder::TH_PF_444,
            "OMV RGB planes require full chroma resolution"
        );
    }
    if kind == OMV_THEORA_TYPE_RGBA {
        ensure!(
            pic_x == 0 && pic_y == 0,
            "OMV RGBA alpha layout does not support picture offsets"
        );
        ensure!(
            height >= display_height + (display_height + 2) / 3,
            "OMV alpha rows exceed coded frame"
        );
    }
    Ok(convert_omv_frame_to_size_offset(
        data,
        width,
        height,
        fmt,
        display_width,
        display_height,
        kind,
        display_width.max(1) as usize,
        display_height.max(1) as usize,
        pic_x,
        pic_y,
    ))
}

/// Zero-copy view of tightly packed planes shifted to a Theora (`pic_x`, `pic_y`)
/// picture origin. Samples beyond the shifted plane extent clamp to the last
/// valid pixel of that plane rather than reading zeroed chroma (which would
/// tint the right/bottom edge green in 4:2:0/4:2:2 bilinear resampling).
struct OffsetOmvPlanes<'a> {
    data: &'a [u8],
    offsets: [usize; 3],
    strides: [usize; 3],
    origin_x: [usize; 3],
    origin_y: [usize; 3],
    vis_w: [usize; 3],
    vis_h: [usize; 3],
}

impl OmvPlanes for OffsetOmvPlanes<'_> {
    fn sample(&self, pli: usize, x: usize, y: usize, default: u8) -> u8 {
        let vw = self.vis_w[pli];
        let vh = self.vis_h[pli];
        if vw == 0 || vh == 0 {
            return default;
        }
        let sx = self.origin_x[pli] + x.min(vw - 1);
        let sy = self.origin_y[pli] + y.min(vh - 1);
        get_plane_sample(self.data, self.offsets[pli], self.strides[pli], sx, sy, default)
    }

    fn row(&self, pli: usize, y: usize, len: usize) -> Option<&[u8]> {
        let stride = self.strides[pli];
        if stride == 0 || y >= self.vis_h[pli] || len > self.vis_w[pli] {
            return None;
        }
        let sy = self.origin_y[pli].checked_add(y)?;
        let start = self.offsets[pli]
            .checked_add(sy.checked_mul(stride)?)?
            .checked_add(self.origin_x[pli])?;
        self.data.get(start..start.checked_add(len)?)
    }
}

/// Convert a frame whose Theora display window starts at (`pic_x`, `pic_y`)
/// inside the coded frame.
///
/// The shared conversion reads the visible rectangle from the plane origin
/// (native tona3 behaviour, correct for OMV where the header carries the size).
/// A plain Ogg/Theora stream instead positions its picture explicitly, so the
/// planes are viewed from that origin with edge clamping and zero extra copies.
#[allow(clippy::too_many_arguments)]
fn convert_omv_frame_to_size_offset(
    data: &[u8],
    frame_width: i32,
    frame_height: i32,
    fmt: i32,
    display_width: i32,
    display_height: i32,
    theora_type: u32,
    output_width: usize,
    output_height: usize,
    pic_x: i32,
    pic_y: i32,
) -> Vec<u8> {
    if pic_x <= 0 && pic_y <= 0 {
        return convert_omv_frame_to_size(
            data,
            frame_width,
            frame_height,
            fmt,
            display_width,
            display_height,
            theora_type,
            output_width,
            output_height,
        );
    }
    let (uv_w, uv_h, y_len, u_len, _v_len) = omv_plane_layout(frame_width, frame_height, fmt);
    let full_w = frame_width.max(1) as usize;
    let full_h = frame_height.max(1) as usize;
    let ox = (pic_x.max(0) as usize).min(full_w.saturating_sub(1));
    let oy = (pic_y.max(0) as usize).min(full_h.saturating_sub(1));
    let cx = (ox >> chroma_shift_x(fmt)).min(uv_w.saturating_sub(1));
    let cy = (oy >> chroma_shift_y(fmt)).min(uv_h.saturating_sub(1));
    let planes = OffsetOmvPlanes {
        data,
        offsets: [0, y_len, y_len.saturating_add(u_len)],
        strides: [full_w, uv_w, uv_w],
        origin_x: [ox, cx, cx],
        origin_y: [oy, cy, cy],
        vis_w: [full_w.saturating_sub(ox), uv_w.saturating_sub(cx), uv_w.saturating_sub(cx)],
        vis_h: [full_h.saturating_sub(oy), uv_h.saturating_sub(cy), uv_h.saturating_sub(cy)],
    };
    convert_omv_planes_to_size(
        &planes,
        frame_width,
        frame_height,
        fmt,
        display_width,
        display_height,
        theora_type,
        output_width,
        output_height,
    )
}

fn chroma_shift_x(fmt: i32) -> u32 {
    use siglus_omv_decoder::*;
    match fmt {
        TH_PF_420 | TH_PF_422 => 1,
        _ => 0,
    }
}

fn chroma_shift_y(fmt: i32) -> u32 {
    use siglus_omv_decoder::*;
    match fmt {
        TH_PF_420 => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use siglus_omv_decoder::{TH_PF_420, TH_PF_444};

    #[test]
    fn native_bgr_planes_and_vertical_alpha_remain_distinct() {
        // Three visible rows followed by one alpha row in each B/G/R plane.
        let planes = [10, 11, 12, 40, 20, 21, 22, 50, 30, 31, 32, 60];
        assert_eq!(
            to_rgba(&planes, 1, 4, TH_PF_444, 1, 3, OMV_THEORA_TYPE_RGB).unwrap(),
            [30, 20, 10, 255, 31, 21, 11, 255, 32, 22, 12, 255]
        );
        assert_eq!(
            to_rgba(&planes, 1, 4, TH_PF_444, 1, 3, OMV_THEORA_TYPE_RGBA).unwrap(),
            [30, 20, 10, 40, 31, 21, 11, 50, 32, 22, 12, 60]
        );
    }

    #[test]
    fn invalid_planes_cannot_fall_back_to_another_layout() {
        assert!(packed_len(2, 2, 99).is_err());
        assert!(packed_len(1, 2, TH_PF_420).is_err());
        assert!(packed_len(8192, 8192, TH_PF_444).is_err());
        assert!(to_rgba(&[0; 11], 1, 4, TH_PF_444, 1, 3, OMV_THEORA_TYPE_RGBA).is_err());
        assert!(to_rgba(&[0; 12], 1, 4, TH_PF_444, 2, 3, OMV_THEORA_TYPE_RGB).is_err());
        assert!(to_rgba(&[0; 9], 1, 3, TH_PF_444, 1, 3, OMV_THEORA_TYPE_RGBA).is_err());
        assert!(embedded_ogg(b"no embedded stream").is_err());
        assert_eq!(
            embedded_ogg(b"container-prefixOggSsynthetic-payload").unwrap(),
            b"OggSsynthetic-payload"
        );
    }

    /// A plain Ogg/Theora stream may position its picture inside the coded
    /// frame. That is legal, so it must decode rather than be refused, and the
    /// visible window must come from the offset origin.
    #[test]
    fn a_picture_offset_shifts_the_visible_window() {
        // 4x2, 4:4:4: three full-resolution planes back to back. Row 0 of every
        // plane is 10..13 / 20..23 / 30..33 and row 1 is 40..43 / 50..53 / 60..63.
        let mut planes = Vec::new();
        for base in [10u8, 20, 30] {
            planes.extend((0..4).map(|i| base + i));
            planes.extend((0..4).map(|i| base + 30 + i));
        }
        // pic_y = 1 selects the second row of each plane: R=40, G=50, B=60.
        let rgba = to_rgba_offset(&planes, 4, 2, TH_PF_444, 4, 1, OMV_THEORA_TYPE_RGB, 0, 1)
            .expect("a picture offset is legal and must decode");
        assert_eq!(rgba.len(), 4 * 1 * 4);
        assert_eq!(&rgba[..4], &[60, 50, 40, 255]);

        // The same frame with no offset reads the first row: R=10, G=20, B=30.
        let rgba = to_rgba_offset(&planes, 4, 2, TH_PF_444, 4, 1, OMV_THEORA_TYPE_RGB, 0, 0)
            .expect("zero offset keeps the OMV behaviour");
        assert_eq!(&rgba[..4], &[30, 20, 10, 255]);
    }

    /// A 4:2:0 YUV stream with a non-zero pic_y (like 1080p in a 1088px coded
    /// frame) must not blend zeroed chroma into the bottom visible row.
    #[test]
    fn yuv420_picture_offset_keeps_bottom_edge_neutral() {
        // 16x16 coded frame, visible 16x8 starting at pic_y = 8.
        // Top half (outside display window) is zero; bottom half is neutral gray
        // (Y=128, U=128, V=128).
        let mut planes = vec![0u8; 16 * 16 + 8 * 8 + 8 * 8];
        for y in 8..16 {
            planes[y * 16..(y + 1) * 16].fill(128);
        }
        let u_off = 16 * 16;
        let v_off = u_off + 8 * 8;
        for y in 4..8 {
            planes[u_off + y * 8..u_off + (y + 1) * 8].fill(128);
            planes[v_off + y * 8..v_off + (y + 1) * 8].fill(128);
        }
        let rgba = to_rgba_offset(&planes, 16, 16, TH_PF_420, 16, 8, OMV_THEORA_TYPE_YUV, 0, 8)
            .expect("valid 4:2:0 offset must decode");
        assert_eq!(rgba.len(), 16 * 8 * 4);
        for px in rgba.chunks_exact(4) {
            assert_eq!(px, &[128, 128, 128, 255], "edge chroma must stay neutral gray");
        }
        // Out-of-bounds or negative picture offsets must be rejected.
        assert!(to_rgba_offset(&planes, 16, 16, TH_PF_420, 16, 8, OMV_THEORA_TYPE_YUV, 0, 9).is_err());
        assert!(to_rgba_offset(&planes, 16, 16, TH_PF_420, 16, 8, OMV_THEORA_TYPE_YUV, -1, 0).is_err());
    }
}
