// SPDX-License-Identifier: MPL-2.0
//! RLD v1 enterClip on the active CG surface, using TmAsyncMagnify's integer edges.
use anyhow::{Context, Result, ensure};
use crysirror_core::{service::HostServices, state::ClientId};
use serde_json::{Value, json};

pub(super) struct Clip {
    from: [i32; 4],
    to: [i32; 4],
    shown: [i32; 4],
    source: [u32; 2],
    asset: String,
    started: Option<u64>,
    duration: u32,
    mode: i32,
    /// The late calcInt (0x22db40) interpolates through sub_1022DC80.
    late: bool,
}

fn edges([x, y, w, h]: [i32; 4], [sw, sh]: [u32; 2]) -> Result<[i32; 4]> {
    ensure!(
        x >= 0
            && y >= 0
            && w > 0
            && h > 0
            && i64::from(x) + i64::from(w) <= i64::from(sw)
            && i64::from(y) + i64::from(h) <= i64::from(sh)
            && sw <= i32::MAX as u32
            && sh <= i32::MAX as u32,
        "unsupported ExHibit clip outside source"
    );
    Ok([x, y, x + w, y + h])
}

// The v1 opening mode-9 record selects the oversized two-axis source path
// in UxAdvSystem::draw (0x37780), not a scaled nominal UV space. Its x86
// full-destination helper (0x8cab0 -> 0x8cb70) intersects source and destination
// independently; equal intersected sizes reduce to a direct copy.
pub(super) fn is_opening_draw(
    abi: u32,
    script: &str,
    pc: usize,
    id: i32,
    duration: u64,
    crop: [i32; 4],
    retain_clip: bool,
) -> bool {
    abi == 1
        && script.eq_ignore_ascii_case("F00A1101_2")
        && pc == 0x130
        && id == 1239
        && duration == 500
        && crop == [0, 0, 1600, 1200]
        && !retain_clip
}

pub(super) fn draw_uv(
    crop: [i32; 4],
    source: [u32; 2],
    canvas: [u32; 2],
    opening: bool,
) -> Result<[f32; 4]> {
    let [x, y, w, h] = crop;
    ensure!(
        x >= 0 && y >= 0 && w > 0 && h > 0,
        "invalid ExHibit CG crop"
    );
    let [x, y, w, h] = crop.map(|n| n as u32);
    let [sw, sh] = source;
    let mut right = x.checked_add(w).context("CG crop width overflow")?;
    let mut bottom = y.checked_add(h).context("CG crop height overflow")?;
    if opening {
        ensure!(
            crop == [0, 0, 1600, 1200] && source == [800, 600] && source == canvas,
            "unsupported ExHibit opening CG source {source:?} / canvas {canvas:?}"
        );
        right = right.min(sw);
        bottom = bottom.min(sh);
    }
    // A crop at least as large as the view on both axes is the native
    // full-destination reduction (0x8cab0); the host samples it with its
    // filtered UV path rather than the original's integer reduction.
    let reduces = right - x >= canvas[0] && bottom - y >= canvas[1];
    // Crops below a quarter of the view (the drawZoom start rectangle) are
    // outside the exact upsampler; the filtered UV path magnifies them.
    let magnifies = (right - x) * 4 <= canvas[0] && (bottom - y) * 4 <= canvas[1];
    ensure!(
        right <= sw && bottom <= sh && ([right - x, bottom - y] == canvas || reduces || magnifies),
        "unsupported ExHibit CG crop {crop:?} on {sw}x{sh}"
    );
    Ok([
        x as f32 / sw as f32,
        y as f32 / sh as f32,
        right as f32 / sw as f32,
        bottom as f32 / sh as f32,
    ])
}

/// TmAsyncDraw (0x10720) effects of a v1 cmdDraw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Transition {
    /// Effect 9 blends in `steps` levels (UxAsyncSubsystem::draw turns a
    /// zero parameter into 16).
    Crossfade { steps: u32 },
    /// Effects 255 and 1 (and any other id outside the table) copy at once.
    Immediate,
    /// 11/13/15/17 slide the new image over the old one, 31/33/35/37 push
    /// both, 81–84 squeeze both into strips at opposite edges. `mode` is
    /// the native interpolation: linear, square, square root, log of time.
    Slide { direction: u8, outgoing: u8, squeeze: bool, mode: u8 },
    /// 18/19 split the old image into halves that part vertically or
    /// horizontally around the new image's growing centre band; 20 grows
    /// the new image from the centre on both axes over the old one.
    Centre { axes: [bool; 2], part: bool, mode: u8 },
    /// maskDraw (0x38630): effect 518 over rule image `res/g/gn/m/NNNN`,
    /// copying a pixel once its stored index is at or below 255·t/T
    /// (0x8b920). Only the linear interpolation is mapped.
    Rule { mask: i32 },
}

impl Transition {
    pub fn v1(effect: i32, param: i32) -> Result<Self> {
        // Shader directions: 0 down, 1 up, 2 right, 3 left.
        let slide = |direction, outgoing, squeeze| -> Result<Self> {
            ensure!((0..=3).contains(&param), "unsupported ExHibit draw interpolation {param}");
            Ok(Self::Slide { direction, outgoing, squeeze, mode: param as u8 })
        };
        match effect {
            9 => {
                ensure!((0..=255).contains(&param), "unsupported ExHibit blend step count");
                Ok(Self::Crossfade { steps: if param == 0 { 16 } else { param as u32 } })
            }
            11 | 31 => slide(3, if effect == 31 { 3 } else { 255 }, false),
            13 | 33 => slide(0, if effect == 33 { 0 } else { 255 }, false),
            15 | 35 => slide(2, if effect == 35 { 2 } else { 255 }, false),
            17 | 37 => slide(1, if effect == 37 { 1 } else { 255 }, false),
            81 => slide(2, 3, true),
            82 => slide(3, 2, true),
            83 => slide(0, 1, true),
            84 => slide(1, 0, true),
            18..=20 => {
                ensure!((0..=3).contains(&param), "unsupported ExHibit draw interpolation {param}");
                let axes = [effect != 18, effect != 19];
                Ok(Self::Centre { axes, part: effect != 20, mode: param as u8 })
            }
            518 | 520 => anyhow::bail!("unsupported ExHibit draw effect {effect}"),
            _ => Ok(Self::Immediate),
        }
    }

    /// Wait in milliseconds; immediate draws finish on their first pass.
    pub fn duration(self, ms: u64) -> u64 {
        if self == Self::Immediate { 0 } else { ms }
    }

    pub fn rule_mask(self) -> Option<i32> {
        match self {
            Self::Rule { mask } => Some(mask),
            _ => None,
        }
    }

    pub fn command(self, duration: u64, rule: Option<&str>) -> Option<Value> {
        if duration == 0 {
            return None;
        }
        let shape = |mode: u8| match mode {
            0 => json!({"kind": "linear"}),
            1 => json!({"kind": "quadratic_in"}),
            2 => json!({"kind": "square_root"}),
            _ => json!({"kind": "log_elapsed", "duration": duration.min(u64::from(u32::MAX))}),
        };
        let (effect, easing) = match self {
            Self::Immediate => return None,
            Self::Rule { .. } => (
                json!({"kind": "byte_rule", "asset": rule?, "invert": false, "soft": false,
                    "numerator": 255, "denominator": duration, "step_ms": 1}),
                json!("linear"),
            ),
            Self::Crossfade { steps } => (
                json!({"kind": "crossfade"}),
                json!({"progress": {"shape": {"kind": "steps", "segments": steps}}}),
            ),
            Self::Slide { direction, outgoing, squeeze, mode } => {
                let moving = if squeeze { 2 } else { 1 };
                let old = if outgoing == 255 { 0 } else { moving };
                let options = if squeeze {
                    vec![i32::from(direction), old, moving, i32::from(outgoing) + 1]
                } else {
                    vec![i32::from(direction), old, moving]
                };
                (json!({"kind": "siglus", "code": 200, "options": options}), json!({"progress": {"shape": shape(mode)}}))
            }
            Self::Centre { axes, part, mode } => (
                json!({"kind": "centre_reveal", "axes": axes, "part": part}),
                json!({"progress": {"shape": shape(mode)}}),
            ),
        };
        Some(json!({"op": "transition", "transition": {"effect": effect, "duration_ms": duration, "easing": easing}}))
    }
}

pub(super) fn draw_commands(
    paint: Value,
    size: [u32; 2],
    uv: Option<[f32; 4]>,
    duration: u64,
) -> Value {
    draw_commands_with(paint, size, uv, duration, Transition::Crossfade { steps: 16 }, None)
}

pub(super) fn draw_commands_with(
    paint: Value,
    [width, height]: [u32; 2],
    uv: Option<[f32; 4]>,
    duration: u64,
    transition: Transition,
    rule: Option<&str>,
) -> Value {
    let mut layers = Vec::new();
    if let Some(command) = transition.command(duration, rule) {
        layers.push(command);
    }
    let mut layer = json!({
        "id": 1,
        "order": [0, 0],
        "rect": [0, 0, width, height],
        "paint": paint,
    });
    if let Some(uv) = uv {
        layer["uv"] = json!(uv);
    }
    layers.push(json!({"op": "put", "layer": layer}));
    json!({"layers": layers})
}

pub(super) fn solid_paint(id: i32) -> Value {
    // draw converts the signed CG word to COLORREF, then 0x8b1f0
    // writes its three channels to an opaque 24-bit surface.
    let [b, g, r, _] = id.to_le_bytes();
    json!({"kind": "solid", "color": [r, g, b, 255]})
}

pub(super) fn offset(delta: i32, elapsed: u32, duration: u32, mode: i32) -> i32 {
    if elapsed >= duration {
        return delta;
    }
    if elapsed == 0 {
        return 0;
    }
    let n = i64::from(delta).abs();
    let step = match mode {
        // FCAsyncEffect::calcInt squares the two unsigned clock words before widening.
        1 => {
            n * i64::from(elapsed.wrapping_mul(elapsed))
                / i64::from(duration.wrapping_mul(duration))
        }
        2 => ((elapsed as f64 * n as f64 * n as f64 / duration as f64).sqrt()) as i64,
        3 => (n as f64 * (elapsed as f64).ln() / (duration as f64).ln()) as i64,
        _ => n * i64::from(elapsed) / i64::from(duration),
    };
    delta.signum() * step.clamp(0, n) as i32
}

/// UxAdvSystem::draw surface filters (0x37780, surfaceFilter 0x38bf0) on
/// the CG before cropping, as shared image effects in native order:
/// quarter turn (0x10 counter-clockwise, 0x20 clockwise), flips (0x400
/// vertical, 0x800 horizontal), tone (4 grey, 8 sepia (250, 227, 217) over
/// the (30R + 59G + 11B) / 100 luminance), then a 3×3 (0x40) or 5×5 (0x80)
/// box blur. Returns the effects and the size after the turn.
pub(super) fn surface_filter(bits: u32, [w, h]: [u32; 2]) -> Result<(Value, [u32; 2])> {
    ensure!(bits & !0xcfc == 0 && bits & 0x30 != 0x30, "unsupported ExHibit draw filter {bits:#x}");
    let mut effects = Vec::new();
    let mut size = [w, h];
    if bits & 0x30 != 0 {
        effects.push(json!({"kind":"rotate","degrees": if bits & 0x10 != 0 { 270 } else { 90 }}));
        size = [h, w];
    }
    if bits & 0xc00 != 0 {
        effects.push(json!({"kind":"flip","horizontal": bits & 0x800 != 0,"vertical": bits & 0x400 != 0}));
    }
    let tint = if bits & 4 != 0 { Some([255u32, 255, 255]) } else if bits & 8 != 0 { Some([250, 227, 217]) } else { None };
    if let Some(t) = tint {
        let table: Vec<[u32; 4]> = (0..256u32).map(|i| [i * t[0] / 255, i * t[1] / 255, i * t[2] / 255, 255]).collect();
        effects.push(json!({"kind":"luma_lookup","spec":{"table":table,"preserve_alpha":true,
            "index":{"kind":"weighted_rgb_divided","coefficients":[30,59,11],"divisor":100}}}));
    }
    if bits & 0xc0 != 0 {
        let r = if bits & 0x40 != 0 { 1 } else { 2 };
        effects.push(json!({"kind":"box_blur_clamped","spec":{"radii":[r,r],"passes":1}}));
    }
    Ok((json!(effects), size))
}

/// A draw rectangle in CG pixels after the filter's quarter turn of a
/// `width`×`height` CG (correctDrawSrcRect's input).
pub(super) fn turned_crop(bits: u32, [x, y, w, h]: [i32; 4], [width, height]: [u32; 2]) -> [i32; 4] {
    if w <= 0 {
        return [x, y, w, h];
    }
    if bits & 0x10 != 0 {
        [y, width as i32 - (x + w), h, w]
    } else if bits & 0x20 != 0 {
        [height as i32 - (y + h), x, h, w]
    } else {
        [x, y, w, h]
    }
}

/// The scene layer showing CG rectangle `[x, y, w, h]` stretched over the view.
pub(super) fn scene_put(asset: &str, [sw, sh]: [u32; 2], [x, y, w, h]: [i32; 4], [vw, vh]: [u32; 2]) -> Value {
    let edges = [x, y, x + w, y + h];
    let uv = std::array::from_fn::<_, 4, _>(|i| edges[i] as f32 / [sw, sh][i % 2] as f32);
    json!({"op":"put","layer":{"id":1,"order":[0,0],"rect":[0,0,vw,vh],"uv":uv,"paint":{"kind":"image","asset":asset}}})
}

impl Clip {
    pub fn new(
        asset: String,
        source: [u32; 2],
        from: [i32; 4],
        to: [i32; 4],
        duration: u32,
        mode: i32,
    ) -> Result<Self> {
        ensure!(
            mode != 1 || duration == 0 || duration.wrapping_mul(duration) != 0,
            "invalid ExHibit quadratic clip duration"
        );
        let from = edges(from, source)?;
        let to = edges(to, source)?;
        Ok(Self {
            from,
            to,
            shown: from,
            asset,
            source,
            started: None,
            duration,
            mode,
            late: false,
        })
    }
    /// Interpolate with the late residents' calcInt (modes 0..=5).
    pub fn late(mut self) -> Self {
        self.late = true;
        self
    }
    fn sample(&self, elapsed: u32) -> [i32; 4] {
        std::array::from_fn(|i| {
            if self.late {
                if elapsed >= self.duration {
                    return self.to[i];
                }
                return self.from[i]
                    + crate::panel_animation::late_move(self.mode, 0, self.to[i] - self.from[i], elapsed, self.duration);
            }
            self.from[i] + offset(self.to[i] - self.from[i], elapsed, self.duration, self.mode)
        })
    }
    /// The [x, y, w, h] the magnification is heading for.
    pub fn target(&self) -> [i32; 4] {
        let [l, t, r, b] = self.to;
        [l, t, r - l, b - t]
    }
    pub fn crop(&self) -> [i32; 4] {
        let [l, t, r, b] = self.shown;
        [l, t, r - l, b - t]
    }
    pub fn present(
        &mut self,
        h: &mut dyn HostServices,
        client: ClientId,
        canvas: [u32; 2],
    ) -> Result<bool> {
        let now = h.now_ms();
        let elapsed = now
            .saturating_sub(*self.started.get_or_insert(now))
            .min(u64::from(self.duration)) as u32;
        let next = self.sample(elapsed);
        if next != self.shown {
            let [l, t, r, b] = next;
            let payload = json!({"layers":[scene_put(&self.asset, self.source, [l, t, r - l, b - t], canvas)]});
            h.submit_engine(client, 1, &serde_json::to_vec(&payload)?)?;
            self.shown = next;
        }
        Ok(elapsed == self.duration)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opening_oversized_draw_intersects_to_full_source_not_scaled_uv() -> Result<()> {
        let authored = [0, 0, 1600, 1200];
        let screen = [800, 600];
        assert!(is_opening_draw(
            1,
            "f00a1101_2",
            0x130,
            1239,
            500,
            authored,
            false
        ));
        assert_eq!(draw_uv(authored, screen, screen, true)?, [0., 0., 1., 1.]);
        assert!(draw_uv(authored, screen, screen, false).is_err());
        assert!(draw_uv(authored, [1600, 1200], screen, true).is_err());
        assert!(draw_uv([1, 0, 1600, 1200], screen, screen, true).is_err());
        assert!(draw_uv(authored, screen, [640, 480], true).is_err());
        assert!(!is_opening_draw(
            3,
            "F00A1101_2",
            0x130,
            1239,
            500,
            authored,
            false
        ));
        assert!(!is_opening_draw(
            1,
            "F00A1101_2",
            0x134,
            1239,
            500,
            authored,
            false
        ));
        assert!(!is_opening_draw(
            1,
            "F00A1101_2",
            0x130,
            1239,
            500,
            authored,
            true
        ));
        assert!(!is_opening_draw(
            1, "other", 0x130, 1239, 500, authored, false
        ));
        assert_eq!(
            draw_uv([10, 30, 800, 600], [1000, 750], screen, false)?,
            [0.01, 0.04, 0.81, 0.84]
        );
        assert!(draw_uv([0, 0, 799, 600], screen, screen, false).is_err());
        Ok(())
    }

    #[test]
    fn opening_draw_replaces_only_the_background_on_the_shared_compositor() -> Result<()> {
        let asset = "res/g/ev/12/1239.gyu";
        let canvas = [800, 600];
        let uv = draw_uv([0, 0, 1600, 1200], canvas, canvas, true)?;
        let command = draw_commands(json!({"kind":"image","asset":asset}), canvas, Some(uv), 500);
        let ops = command["layers"].as_array().context("draw operations")?;
        assert_eq!(ops.len(), 2);
        assert_eq!(ops[0]["transition"]["duration_ms"], 500);
        assert_eq!(
            ops[0]["transition"]["easing"]["progress"]["shape"]["segments"],
            16
        );
        assert_eq!(ops[1]["layer"]["id"], 1);
        assert_eq!(ops[1]["layer"]["rect"], json!([0, 0, 800, 600]));
        assert_eq!(ops[1]["layer"]["uv"], json!([0., 0., 1., 1.]));
        assert_eq!(ops[1]["layer"]["paint"]["asset"], asset);
        Ok(())
    }

    #[test]
    fn late_magnify_uses_the_late_curve() -> Result<()> {
        let c = Clip::new("cg".into(), [1920, 1080], [0, 0, 1920, 1080], [640, 360, 1280, 720], 500, 4)?.late();
        // Mode 4 runs at 3d/2T to T/2, reaching 3/4 of the way.
        assert_eq!(c.sample(250), [480, 270, 1920, 1080]);
        assert_eq!(c.sample(500), [640, 360, 1920, 1080]);
        Ok(())
    }

    #[test]
    fn native_title_pan_samples_integer_source_edges() -> Result<()> {
        let clip = Clip::new(
            "cg".into(),
            [800, 1100],
            [0, 500, 800, 600],
            [0, 0, 800, 600],
            2500,
            1,
        )?;
        assert_eq!(clip.sample(0), [0, 500, 800, 1100]);
        assert_eq!(clip.sample(1250), [0, 375, 800, 975]);
        assert_eq!(clip.sample(2499), [0, 1, 800, 601]);
        assert_eq!(clip.sample(2500), [0, 0, 800, 600]);
        assert_eq!(offset(300, 25, 100, 2), 150);
        assert_eq!(offset(-300, 10, 100, 3), -150);
        Ok(())
    }
}
