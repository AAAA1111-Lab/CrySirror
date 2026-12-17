// SPDX-License-Identifier: MPL-2.0
//! Destination-reading byte kernels share the image worker's colour contract.
use super::*;
pub(super) fn uses_stored(p: &Primitive) -> bool {
    matches!(p.blend, Blend::StoredByte { .. })
        || match &p.paint {
            Paint::ProjectedMesh { frame, .. } => frame
                .parts
                .iter()
                .any(|part| matches!(part.blend, Some(Blend::StoredByte { .. }))),
            _ => false,
        }
}
pub(super) fn configure(record: &mut FilterGpu, blend: Blend, origin: [f32; 2], opacity: u8) {
    if let Blend::StoredByte {
        mode,
        force_source_opaque,
        force_output_opaque,
    } = blend
    {
        use crysirror_image::rgb_lut::ConstantByteBlend as M;
        let id = match mode {
            M::Normal => 1,
            M::Screen => 2,
            M::Multiply => 3,
            M::Difference => 4,
            M::Lighten => 5,
            M::Darken => 6,
            M::Add => 7,
            M::Subtract => 8,
            M::LinearBurn => 9,
            M::Overlay => 10,
            M::HardLight => 11,
            M::Exclusion => 12,
            M::LinearLight => 13,
            M::PinLight => 14,
            M::Scalar256 => 15,
            M::OpaqueScalar256 => 16,
            M::OpaqueScreen255 => 17,
            M::OpaqueMultiply255 => 18,
            M::MaskSeparate256 => 19,
            M::MaskPiecewise256{..} => 20,
            M::AlphaOver255 => 21,
            M::Table { .. } => 22,
        };
        // Exact binary fraction; do not overfill the packed flag/opacity word.
        let kind=match mode {
            M::MaskPiecewise256{weight}=>id as f32+f32::from(weight)/512.,
            // 15-bit payload: op (5 bits), opacity 0..=256 (9), alpha flag (1).
            M::Table{blend,opacity,alpha_channel}=>{
                let payload=u32::from(blend.index())|(u32::from(opacity.min(256))<<5)|(u32::from(alpha_channel)<<14);
                id as f32+payload as f32/32768.
            }
            _=>id as f32,
        };
        // Preserve non-blend bits (e.g. raw-view/HW-sampler flags) in i[3].
        let preserved = record.i[3] as u32 & !0xFF03;
        record.i = [
            kind,
            origin[0],
            origin[1],
            (preserved
                | u32::from(force_source_opaque)
                | (u32::from(force_output_opaque) << 1)
                | (u32::from(opacity) << 8)) as f32,
        ];
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum HwRawMode {
    Normal = 0,
    Screen = 1,
    Multiply = 2,
    Lighten = 3,
    Darken = 4,
    Add = 5,
    Subtract = 6,
}

pub(super) const HW_RAW_COUNT: usize = 7;

/// Maps `Blend::StoredByte` modes whose math is exact with fixed-function
/// blending on a non-sRGB (`FrameTex.raw`) view when output alpha is forced opaque.
pub(super) fn hw_raw_mode(blend: Blend) -> Option<HwRawMode> {
    use crysirror_image::rgb_lut::ConstantByteBlend as M;
    let Blend::StoredByte {
        mode,
        force_output_opaque: true,
        ..
    } = blend
    else {
        return None;
    };
    Some(match mode {
        M::Normal | M::OpaqueScalar256 | M::MaskSeparate256 => HwRawMode::Normal,
        M::Screen | M::OpaqueScreen255 => HwRawMode::Screen,
        M::Multiply => HwRawMode::Multiply,
        M::Lighten => HwRawMode::Lighten,
        M::Darken => HwRawMode::Darken,
        M::Add => HwRawMode::Add,
        M::Subtract => HwRawMode::Subtract,
        M::Difference
        | M::LinearBurn
        | M::Overlay
        | M::HardLight
        | M::Exclusion
        | M::LinearLight
        | M::PinLight
        | M::Scalar256
        | M::OpaqueMultiply255
        | M::AlphaOver255
        | M::MaskPiecewise256 { .. }
        | M::Table { .. } => return None,
    })
}

pub(super) fn preserves_opaque_frame_alpha(blend: Blend) -> bool {
    matches!(
        blend,
        Blend::Normal
            | Blend::StoredByte {
                force_output_opaque: true,
                ..
            }
    )
}

pub(super) fn needs_backdrop(p: &Primitive, frame_opaque: bool) -> bool {
    if matches!(p.paint, Paint::Backdrop { .. }) {
        return true;
    }
    let writing = p.coverage == crysirror_scene::layer::coverage::Operation::Write;
    match &p.paint {
        Paint::ProjectedMesh { frame, .. } => frame.parts.iter().any(|part| {
            let blend = part.blend.unwrap_or(p.blend);
            matches!(blend, Blend::StoredByte { .. })
                && (!frame_opaque || writing || hw_raw_mode(blend).is_none())
        }),
        _ => {
            matches!(p.blend, Blend::StoredByte { .. })
                && (!frame_opaque || writing || hw_raw_mode(p.blend).is_none())
        }
    }
}

pub(super) fn frame_needs_backdrop(frame: &[Primitive], initial_opaque: bool) -> bool {
    let mut opaque = initial_opaque;
    for p in frame {
        if needs_backdrop(p, opaque) {
            return true;
        }
        if p.coverage != crysirror_scene::layer::coverage::Operation::Write {
            let preserves = match &p.paint {
                Paint::ProjectedMesh { frame, .. } => frame
                    .parts
                    .iter()
                    .all(|part| preserves_opaque_frame_alpha(part.blend.unwrap_or(p.blend))),
                _ => preserves_opaque_frame_alpha(p.blend),
            };
            if !preserves {
                opaque = false;
            }
        }
    }
    false
}

pub(super) fn opaque_overwrite_blend(blend: Blend) -> bool {
    use crysirror_image::rgb_lut::ConstantByteBlend as M;
    matches!(
        blend,
        Blend::StoredByte {
            mode: M::Normal | M::OpaqueScalar256 | M::MaskSeparate256,
            force_output_opaque: true,
            ..
        }
    )
}

/// Computes the conservative backdrop-local `[x0, y0, x1, y1]` pixel rect touched
/// by `vertices` after clipping to `scissor = [sx0, sy0, sx1, sy1]`.
pub(super) fn draw_backdrop_rect(
    vertices: &[clip_sampling::LayerVertex],
    vp: geometry::Viewport,
    origin: [u32; 2],
    scissor: [u32; 4],
    backdrop_size: [u32; 2],
) -> Option<[u32; 4]> {
    if backdrop_size[0] == 0
        || backdrop_size[1] == 0
        || scissor[0] >= scissor[2]
        || scissor[1] >= scissor[3]
    {
        return None;
    }
    let (rx0, ry0, rx1, ry1) = if vertices.is_empty()
        || vertices.iter().any(|v| {
            !v.position[3].is_finite()
                || v.position[3] <= 1e-6
                || !v.position[0].is_finite()
                || !v.position[1].is_finite()
        }) {
        (scissor[0], scissor[1], scissor[2], scissor[3])
    } else {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for v in vertices {
            let inv_w = 1.0 / v.position[3];
            let nx = v.position[0] * inv_w;
            let ny = v.position[1] * inv_w;
            let px = vp.x + (nx * 0.5 + 0.5) * vp.width;
            let py = vp.y + (0.5 - ny * 0.5) * vp.height;
            min_x = min_x.min(px);
            min_y = min_y.min(py);
            max_x = max_x.max(px);
            max_y = max_y.max(py);
        }
        let sx0 = (min_x.floor() - 1.0).clamp(scissor[0] as f32, scissor[2] as f32) as u32;
        let sy0 = (min_y.floor() - 1.0).clamp(scissor[1] as f32, scissor[3] as f32) as u32;
        let sx1 = (max_x.ceil() + 1.0).clamp(scissor[0] as f32, scissor[2] as f32) as u32;
        let sy1 = (max_y.ceil() + 1.0).clamp(scissor[1] as f32, scissor[3] as f32) as u32;
        (sx0, sy0, sx1, sy1)
    };
    if rx0 >= rx1 || ry0 >= ry1 {
        return None;
    }
    // `quad.wgsl:407` clamps `floor(in.position.xy) - origin` into `0..backdrop_size`.
    let bx0 = rx0.saturating_sub(origin[0]).min(backdrop_size[0] - 1);
    let by0 = ry0.saturating_sub(origin[1]).min(backdrop_size[1] - 1);
    let bx1 = rx1
        .saturating_sub(origin[0])
        .clamp(bx0 + 1, backdrop_size[0]);
    let by1 = ry1
        .saturating_sub(origin[1])
        .clamp(by0 + 1, backdrop_size[1]);
    Some([bx0, by0, bx1, by1])
}

/// Tracks backdrop-local rectangles modified in the compose target since they
/// were last copied to `BACKDROP_KEY`.
pub(super) struct DirtyRects {
    rects: Vec<[u32; 4]>,
    bounds: [u32; 2],
}

impl DirtyRects {
    pub(super) fn full(bounds: [u32; 2]) -> Self {
        let mut s = Self {
            rects: Vec::with_capacity(16),
            bounds,
        };
        s.reset_full();
        s
    }

    pub(super) fn reset_full(&mut self) {
        self.rects.clear();
        if self.bounds[0] > 0 && self.bounds[1] > 0 {
            self.rects.push([0, 0, self.bounds[0], self.bounds[1]]);
        }
    }

    fn contains(outer: [u32; 4], inner: [u32; 4]) -> bool {
        outer[0] <= inner[0] && outer[1] <= inner[1] && outer[2] >= inner[2] && outer[3] >= inner[3]
    }

    fn intersects(a: [u32; 4], b: [u32; 4]) -> bool {
        a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
    }

    fn union(a: [u32; 4], b: [u32; 4]) -> [u32; 4] {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    }

    fn area(r: [u32; 4]) -> u64 {
        u64::from(r[2].saturating_sub(r[0])) * u64::from(r[3].saturating_sub(r[1]))
    }

    pub(super) fn mark_dirty(&mut self, rect: [u32; 4]) {
        if rect[0] >= rect[2] || rect[1] >= rect[3] {
            return;
        }
        if self.rects.iter().any(|&r| Self::contains(r, rect)) {
            return;
        }
        self.rects.retain(|&r| !Self::contains(rect, r));
        self.rects.push(rect);
        if self.rects.len() > 64 {
            let mut merged = self.rects[0];
            for &r in &self.rects[1..] {
                merged = Self::union(merged, r);
            }
            self.rects.clear();
            self.rects.push(merged);
        }
    }

    pub(super) fn take_sync_rects(&mut self, query: [u32; 4]) -> Vec<[u32; 4]> {
        if query[0] >= query[2] || query[1] >= query[3] || self.rects.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        let mut keep = Vec::new();
        for &r in &self.rects {
            if Self::intersects(r, query) {
                hits.push(r);
            } else {
                keep.push(r);
            }
        }
        if hits.is_empty() {
            return Vec::new();
        }
        let mut merged = hits[0];
        let mut sum_area = Self::area(hits[0]);
        for &r in &hits[1..] {
            merged = Self::union(merged, r);
            sum_area = sum_area.saturating_add(Self::area(r));
        }
        if hits.len() <= 8 && sum_area <= Self::area(merged) {
            self.rects = keep;
            hits
        } else {
            keep.retain(|&r| !Self::contains(merged, r));
            self.rects = keep;
            vec![merged]
        }
    }

    pub(super) fn take_all(&mut self) -> Vec<[u32; 4]> {
        self.take_sync_rects([0, 0, self.bounds[0], self.bounds[1]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_image::rgb_lut::ConstantByteBlend as M;

    fn make_vertex(px: f32, py: f32, canvas: [u32; 2]) -> clip_sampling::LayerVertex {
        clip_sampling::test_vertex([
            2.0 * px / canvas[0] as f32 - 1.0,
            1.0 - 2.0 * py / canvas[1] as f32,
            0.0,
            1.0,
        ])
    }

    #[test]
    fn dirty_rects_skip_disjoint_and_sync_overlapping() {
        let mut d = DirtyRects::full([1280, 720]);
        assert_eq!(d.take_sync_rects([0, 0, 100, 100]), vec![[0, 0, 1280, 720]]);
        assert!(d.take_sync_rects([0, 0, 100, 100]).is_empty());

        d.mark_dirty([10, 10, 50, 50]);
        d.mark_dirty([100, 100, 150, 150]);
        assert!(d.take_sync_rects([200, 200, 300, 300]).is_empty());
        assert_eq!(d.take_sync_rects([40, 40, 80, 80]), vec![[10, 10, 50, 50]]);
        assert_eq!(d.take_all(), vec![[100, 100, 150, 150]]);
        assert!(d.take_all().is_empty());
    }

    #[test]
    fn dirty_rects_coalesce_above_limit() {
        let mut d = DirtyRects::full([2000, 2000]);
        d.take_all();
        for i in 0..70u32 {
            d.mark_dirty([i * 10, 0, i * 10 + 5, 5]);
        }
        assert!(d.rects.len() <= 64);
        for i in 0..70u32 {
            let rect = [i * 10, 0, i * 10 + 5, 5];
            assert!(d.rects.iter().any(|&r| DirtyRects::contains(r, rect)));
        }
    }

    #[test]
    fn draw_backdrop_rect_handles_edges_and_clamping() {
        let vp = geometry::Viewport {
            x: 0.0,
            y: 80.0,
            width: 2560.0,
            height: 1440.0,
        };
        let verts = [
            make_vertex(0.0, 0.0, [1280, 720]),
            make_vertex(100.0, 50.0, [1280, 720]),
        ];
        // Positioned inside letterboxed origin [0, 80] and clamped safely at edges.
        let r =
            draw_backdrop_rect(&verts, vp, [0, 80], [0, 70, 2560, 1520], [2560, 1440]).unwrap();
        assert_eq!(r, [0, 0, 201, 101]);
    }

    #[test]
    fn opaque_overwrite_matches_only_destination_independent_modes() {
        assert!(opaque_overwrite_blend(Blend::StoredByte {
            mode: M::Normal,
            force_source_opaque: false,
            force_output_opaque: true,
        }));
        assert!(!opaque_overwrite_blend(Blend::StoredByte {
            mode: M::Normal,
            force_source_opaque: true,
            force_output_opaque: false,
        }));
        assert!(!opaque_overwrite_blend(Blend::StoredByte {
            mode: M::Add,
            force_source_opaque: true,
            force_output_opaque: true,
        }));
    }

    #[test]
    fn hw_raw_mode_maps_supported_opaque_modes_only() {
        for (mode, expected) in [
            (M::Normal, Some(HwRawMode::Normal)),
            (M::OpaqueScalar256, Some(HwRawMode::Normal)),
            (M::MaskSeparate256, Some(HwRawMode::Normal)),
            (M::Screen, Some(HwRawMode::Screen)),
            (M::OpaqueScreen255, Some(HwRawMode::Screen)),
            (M::Multiply, Some(HwRawMode::Multiply)),
            (M::Lighten, Some(HwRawMode::Lighten)),
            (M::Darken, Some(HwRawMode::Darken)),
            (M::Add, Some(HwRawMode::Add)),
            (M::Subtract, Some(HwRawMode::Subtract)),
            (M::Overlay, None),
            (M::Difference, None),
            (M::Scalar256, None),
            (M::OpaqueMultiply255, None),
            (M::MaskPiecewise256 { weight: 128 }, None),
        ] {
            assert_eq!(
                hw_raw_mode(Blend::StoredByte {
                    mode,
                    force_source_opaque: false,
                    force_output_opaque: true,
                }),
                expected
            );
            assert_eq!(
                hw_raw_mode(Blend::StoredByte {
                    mode,
                    force_source_opaque: true,
                    force_output_opaque: false,
                }),
                None
            );
        }
        assert_eq!(hw_raw_mode(Blend::Normal), None);
    }

    /// The hardware paths above are only exact where a texture really has two
    /// formats. GLES does not, so `hw_raw_mode` must never be consulted there:
    /// `Renderer::upload` leaves `raw_bind` empty and `configure_raw_sampling`
    /// then refuses, which is what keeps the fast path unreachable.
    #[test]
    fn gl_backend_has_no_distinct_srgb_views() {
        use crate::distinct_srgb_view_formats;
        assert!(!distinct_srgb_view_formats(wgpu::Backend::Gl));
        for backend in [
            wgpu::Backend::Vulkan,
            wgpu::Backend::Metal,
            wgpu::Backend::Dx12,
            wgpu::Backend::BrowserWebGpu,
        ] {
            assert!(distinct_srgb_view_formats(backend), "{backend:?}");
        }
    }

    #[test]
    fn raw_sampling_flags_in_i3_survive_stored_blend_and_leave_c3_clear() {
        let mut record = filter_gpu(&Default::default(), [0.; 4]);
        record.i[3] = (record.i[3] as u32 | Renderer::RAW_VIEW_FLAG | Renderer::RAW_HW_SAMPLER_FLAG) as f32;
        configure(
            &mut record,
            Blend::StoredByte {
                mode: crysirror_image::rgb_lut::ConstantByteBlend::Normal,
                force_source_opaque: true,
                force_output_opaque: true,
            },
            [12., 34.],
            200,
        );
        let word = record.i[3] as u32;
        assert_ne!(word & Renderer::RAW_VIEW_FLAG, 0);
        assert_ne!(word & Renderer::RAW_HW_SAMPLER_FLAG, 0);
        assert_eq!(word & 0x3, 0x3);
        assert_eq!((word >> 8) & 0xFF, 200);
        assert_eq!(record.c[3] as u32 & 16384, 0);
    }
}
