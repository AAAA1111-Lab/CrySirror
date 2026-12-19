// SPDX-License-Identifier: MPL-2.0
//! Retail UC1 CameraControlZoom packets. The sequel's angle and distance
//! offsets are not interchangeable with these records.
use anyhow::{Context, Result, ensure};

use crate::dc::{Dc, sid};

const CLASS: u32 = 0x35cd_0de9;
const EXPORT_TYPE: u32 = 0xd075_9c7b;
const KEYS: [(&str, u32); 4] = [
    ("*camera-zoom-no-cover-pistol-offsets-right*", 0x14a3_c709),
    ("*camera-zoom-no-cover-pistol-offsets-left*", 0xb5ab_d4c4),
    ("*camera-zoom-no-cover-longgun-offsets-right*", 0x384d_79fd),
    ("*camera-zoom-no-cover-longgun-offsets-left*", 0x8966_048c),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Packet {
    pub(crate) id: u32,
    pub(crate) axes: [[f32; 3]; 2],
    steering: [f32; 2],
    pub(crate) pitch_limits: [f32; 2],
    live_basis_flags: [bool; 2],
    post_camera: [f32; 4],
    pub(crate) modifier_weight: f32,
}

impl Packet {
    /// OldPlayer 1ec2ec..1ec3d0 uses the first steering angle without a
    /// live type-10 camera; with one it calls virtual +0xbc for a weight.
    pub(crate) fn steering_angle(self, live_camera_weight: Option<f32>) -> f32 {
        let [a, b] = self.steering;
        match live_camera_weight {
            Some(w) => a.mul_add(1. - w, b * w),
            None => a,
        }
    }

    /// CameraControlZoom 514730..514850: the packet's first component
    /// is side, second reverse aim, third up. The latter two axes are
    /// chosen independently per operand (+0x70 / +0x71), not by swapping
    /// the stored packet vector. Only the no-cover sample path is
    /// represented, with the caller's already resolved reference points.
    #[allow(dead_code)]
    pub(crate) fn offset_sample(
        self,
        reference_points: [glam::Vec3; 2],
        forward: glam::Vec3,
        has_current_sample: bool,
        primary_weight: f32,
    ) -> Option<glam::Vec3> {
        if !reference_points.into_iter().all(|p| p.is_finite()) || !primary_weight.is_finite() {
            return None;
        }
        let forward = forward.try_normalize()?;
        let side = forward.cross(glam::Vec3::Y).try_normalize()?;
        let up = side.cross(forward).try_normalize()?;
        let planar = glam::Vec3::new(forward.x, 0., forward.z).try_normalize()?;
        let calc = |i: usize, base: glam::Vec3| {
            let [x, y, z] = self.axes[i];
            let measured_basis = !has_current_sample || self.live_basis_flags[i];
            let vertical = if measured_basis { up } else { glam::Vec3::Y };
            let reverse = if measured_basis { -forward } else { -planar };
            // 514798/5147ac/5147b0: side*x → up*z → reverse*y → translate.
            let offset = reverse.mul_add(glam::Vec3::splat(y),
                vertical.mul_add(glam::Vec3::splat(z), side * x));
            base + offset
        };
        let [a, b] = [calc(0, reference_points[0]), calc(1, reference_points[1])];
        // 514870 and 5148d4 use this exact primary field. The externally
        // reported max at 513448 is for steering/post-camera instead.
        let world = (b - a).mul_add(glam::Vec3::splat(primary_weight), a);
        world.is_finite().then_some(world)
    }

    /// CameraControlZoom 514ab0..514b44 reads +0x4c/0x50, multiplies
    /// both by the complement of the same weight, and copies +0x54/58.
    /// This is a post-camera packet, not a field-of-view override.
    pub(crate) fn post_camera(self, weight: f32) -> [f32; 4] {
        let [a, b, c, d] = self.post_camera;
        let remaining = 1. - weight;
        [a * remaining, b * remaining, c, d]
    }
}

/// Controller virtual +0xbc / 513448. The zero sign predicate uses PowerPC
/// fsel's >=0 condition: both +0 and -0 choose the primary field.
pub(crate) fn weight(primary: f32, secondary: f32) -> f32 {
    if primary - secondary >= 0. {
        primary
    } else {
        secondary
    }
}

#[derive(Debug)]
pub(crate) struct NoCover([Packet; 4], [[f32; 3]; 2]);

impl NoCover {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let mut dc = Dc::default();
        dc.load(sid("camera"), bytes)?;
        ensure!(dc.uc1, "not UC1 camera data");
        let module = dc
            .module(sid("camera"))
            .context("UC1 camera module missing")?;
        let decode = |(key, id): (&str, u32)| -> Result<Packet> {
            ensure!(sid(key) == id, "unexpected UC1 no-cover name/hash: {key}");
            let mut matches = module.entries.iter().filter(|e| e.0 == id);
            let &(_, address) = matches
                .next()
                .with_context(|| format!("missing UC1 camera {key}"))?;
            ensure!(matches.next().is_none(), "duplicate UC1 camera {key}");
            ensure!(
                address >= module.base.saturating_add(4)
                    && address
                        .checked_add(0x72)
                        .is_some_and(|end| end <= module.base.saturating_add(module.len)),
                "truncated UC1 camera {key}"
            );
            ensure!(
                dc.mem.u32(address - 4)? == CLASS && dc.mem.type_of(address)? == EXPORT_TYPE,
                "unexpected UC1 camera class: {key}"
            );
            let f = |o: u32| -> Result<f32> {
                let value = dc.mem.f32(address + o)?;
                ensure!(value.is_finite(), "non-finite UC1 camera {key} +{o:x}");
                Ok(value)
            };
            // *aim-ctrl* 1e7114..1e7144 calls Zoom virtual +0xc4
            // (513830 → 511ca0); +0x3c and +0x40 are the distinct
            // positive/negative denominators, not either Aiming3 FOV.
            let pitch_limits = [f(0x3c)?, f(0x40)?];
            ensure!(pitch_limits.into_iter().all(|v| v > 0.), "invalid UC1 pitch limits: {key}");
            let [pose_a, pose_b] = <[u8; 2]>::try_from(dc.mem.bytes(address + 0x70, 2)?)?;
            Ok(Packet {
                id,
                axes: [[f(0)?, f(4)?, f(8)?], [f(12)?, f(16)?, f(20)?]],
                steering: [f(0x34)?, f(0x38)?],
                pitch_limits,
                live_basis_flags: [pose_a != 0, pose_b != 0],
                post_camera: [f(0x4c)?, f(0x50)?, f(0x54)?, f(0x58)?],
                modifier_weight: f(0x6c)?,
            })
        };
        let [a, b, c, d] = KEYS;
        // 515d48..515d84 chooses an independent close-pistol
        // collision reference, not either normal shoulder offset.
        let right = decode(("*camera-zoom-close-pistol-offsets-right*", 0x6583_dbb3))?;
        let left = decode(("*camera-zoom-close-pistol-offsets-left*", 0xea9a_2cce))?;
        Ok(Self([decode(a)?, decode(b)?, decode(c)?, decode(d)?],
            [right.axes[0], left.axes[0]]))
    }

    /// CameraControlZoom 511d28..511d70 and 511e88: controller global
    /// values 1 and 2 retain the long-gun ID; all others take the pistol override.
    /// For the original boolean side inputs 0/1, 0 is right and 1 left.
    pub(crate) fn select(&self, native_lane: u32, left: bool) -> Packet {
        self.0[if matches!(native_lane, 1 | 2) { 2 } else { 0 } + usize::from(left)]
    }

    /// 515c88..515e2c: ordinary unanchored pistol selects its *close*
    /// profile independently of camera target and normal shoulder offset.
    #[allow(dead_code)]
    pub(crate) fn obstruction_reference(&self, ordinary_center: glam::Vec3,
        aim: glam::Vec3, left: bool) -> Option<glam::Vec3>
    {
        use glam::Vec3;
        let forward = aim.try_normalize()?;
        let side = forward.cross(Vec3::Y).try_normalize()?;
        let up = side.cross(forward).try_normalize()?;
        let [lateral, reverse, vertical] = self.1[usize::from(left)];
        let reference = up.mul_add(Vec3::splat(vertical),
            side.mul_add(Vec3::splat(lateral), ordinary_center - forward * reverse));
        reference.is_finite().then_some(reference)
    }
}

/// Ordinary mode-0 Zoom controller producer. These are the separate
/// original 515500 and 514358 outputs; neither is the final composed
/// global camera. 516e9c..516ebc adds the offset to the target before the
/// collision / camera interpolation stages.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct OrdinaryZoomEye {
    pub(crate) target: glam::Vec3,
    pub(crate) offset: glam::Vec3,
}

impl Packet {
    /// Uses the generation-checked actor's native position, live Zoom
    /// aim direction (+0x17a0) and optional carried offset (+0x17e0),
    /// not player yaw or the rendered follow eye as a replacement.
    /// Exactly mode 0 with +0x1774 clear: 511d28 does not write the two
    /// zero-initialized relative references, and 5148f0 adds the 1.3m
    /// camera-up scalar independently of the target's 1.3m world-up.
    #[allow(dead_code)]
    pub(crate) fn ordinary_eye(
        self,
        player: glam::Vec3,
        carried: glam::Vec3,
        forward: glam::Vec3,
        primary_weight: f32,
    ) -> Option<OrdinaryZoomEye> {
        use glam::Vec3;
        if !player.is_finite() || !carried.is_finite()
            || !primary_weight.is_finite() || !forward.is_finite() { return None; }
        let direction = forward.try_normalize()?;
        let side = direction.cross(Vec3::Y).try_normalize()?;
        let up = side.cross(direction).try_normalize()?;
        const RISE: f32 = f32::from_bits(0x3fa6_6666);
        let center = player + Vec3::Y * RISE + carried;
        // 515544..5155b4 clamps only the target's distance weight.
        // 514868 reads the unmodified +0x1714 field for the offset.
        let w = primary_weight.clamp(0., 1.);
        let distance = w.mul_add(0.5, 2. * (1. - w));
        let target = center - forward * distance;
        let offset = self.offset_sample([up * RISE; 2], forward,
            false, primary_weight)?;
        target.is_finite().then_some(OrdinaryZoomEye { target, offset })
    }
}

/// The ordinary Zoom constructor/start packet, without any claim that
/// the subsequent collision and compositing stages have run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ZoomBirth {
    pub(crate) prior_position: glam::Vec3,
    pub(crate) prior_rotation: glam::Quat,
    pub(crate) direction: glam::Vec3,
    pub(crate) start_eye: OrdinaryZoomEye,
    pub(crate) target_offset: glam::Vec3,
}

impl NoCover {
    pub(crate) fn birth_from_composed(&self, previous: crate::uc1_camera::FixedPacket,
        root: glam::Vec3,
    ) -> Option<ZoomBirth> {
        use glam::{Quat, Vec3};
        let prior_position = Vec3::from_array(previous.position);
        let rotation = Quat::from_array(previous.rotation);
        if !prior_position.is_finite() || !rotation.is_normalized() { return None; }
        // 518130..5181fc reads global 10714c74, rotates +Z and
        // normalizes the result before writing the distinct +17a0.
        let direction = (rotation * Vec3::Z).try_normalize()?;
        // 5180cc initializes the ordinary +1714 to zero, 51428c
        // clears carried +17e0, and 518104 chooses unflipped ordinary.
        let start_eye = self.select(0, false).ordinary_eye(root, Vec3::ZERO, direction, 0.)?;
        // 518294..5182fc initializes this path follower relative to the actor
        // pivot; don't feed it the already shoulder-offset eye.
        let center = root + Vec3::Y * f32::from_bits(0x3fa6_6666);
        Some(ZoomBirth { prior_position, prior_rotation: rotation, direction, start_eye, target_offset: start_eye.target - center })
    }
}

/// The inputs to 516128; the active camera compositor consumes the
/// output later. A generated geometry packet is not a published lens.
#[derive(Clone, Copy)]
pub(crate) struct ZoomOrdinaryProbe {
    pub(crate) eye: glam::Vec3,
    pub(crate) rotation: glam::Quat,
    pub(crate) look: glam::Vec3,
    pub(crate) obstruction_reference: glam::Vec3,
}

impl NoCover {
    /// The exact unanchored, right-shoulder, stationary pistol case.
    /// 50f278 builds the base orientation from the look pair, and
    /// 50ebc0 weights the ocean modifier before the obstruction stage.
    /// The caller must reject frames with non-ocean modification owners.
    pub(crate) fn stationary_probe(
        &self,
        root: glam::Vec3,
        aim: glam::Vec3,
        ocean_tick: Option<u64>,
    ) -> Option<ZoomOrdinaryProbe> {
        use glam::Vec3;
        let profile = self.select(0, false);
        let ordinary = profile.ordinary_eye(root, Vec3::ZERO, aim, 0.)?;
        let center = root + Vec3::Y * f32::from_bits(0x3fa6_6666);
        let candidate = ordinary.target + ordinary.offset;
        let look = center + ordinary.offset;
        let lens = crate::camera_rail::Lens::from_axes(candidate.to_array(),
            (look - candidate).to_array(), Vec3::Y.to_array(), 1., 1.)?;
        let raw = (candidate, lens.rot);
        let (eye, rotation) = ocean_tick.map_or(raw, |tick| {
            let (moved, rolled) = crate::uc1_camera::ocean_bob(tick, candidate, lens.rot);
            (candidate.lerp(moved, profile.modifier_weight),
                lens.rot.slerp(rolled, profile.modifier_weight).normalize())
        });
        Some(ZoomOrdinaryProbe { eye, rotation, look,
            obstruction_reference: self.obstruction_reference(center, aim, false)? })
    }
}

/// Native CameraControlZoom sphere-query descriptor. This does not share
/// Follow2's per-face mask or category word.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ZoomSphere {
    pub(crate) from: glam::Vec3,
    pub(crate) delta: glam::Vec3,
    pub(crate) radius: f32,
    pub(crate) flags: [u32; 4],
}

/// 513c40..5140a0, excluding the surrounding camera basis/spring stages.
/// The world receiver distinguishes unavailable, miss, and hit fraction.
/// A real miss must not be synthesized for unloaded or unported geometry.
#[allow(dead_code)]
pub(crate) fn zoom_obstruction(
    candidate: glam::Vec3,
    reference: glam::Vec3,
    side_reference: glam::Vec3,
    mut cast: impl FnMut(ZoomSphere) -> Option<Option<f32>>,
) -> Option<(glam::Vec3, f32)> {
    use glam::Vec3;
    if !candidate.is_finite() || !reference.is_finite() || !side_reference.is_finite() {
        return None;
    }
    let mut cast = |from: Vec3, delta: Vec3| -> Option<Option<f32>> {
        match cast(ZoomSphere { from, delta, radius: 0.2, flags: [0x712, 0, 0, 0] })? {
            Some(fraction) if !(0. ..=1.).contains(&fraction) => None,
            result => Some(result),
        }
    };
    let direction = candidate - reference;
    let length2 = direction.length_squared();
    if !length2.is_finite() { return None; }
    // 513c44..513d94: only the last half metre just before reference.
    // This probe is not a radius-shortened reference-to-candidate cast.
    let half = if length2 > f32::MIN_POSITIVE {
        direction * (0.5 / length2.sqrt())
    } else { Vec3::ZERO };
    if cast(reference - half, half)?.is_none() {
        return Some((reference, 1.));
    }

    // 513e20..5140a0: on short-probe hit, retarget two separate
    // endpoints using the first two branch fractions, then test their
    // joining segment. The last fraction is still evaluated from the
    // original reference, not from the start of the fourth cast.
    let mut a = candidate;
    let mut b = side_reference;
    let scale = |p: Vec3, f: f32| (p - reference).mul_add(Vec3::splat(f), reference);
    if let Some(f) = cast(reference, a - reference)? {
        a = scale(a, f);
        b = scale(b, f);
    }
    if let Some(f) = cast(reference, b - reference)? {
        b = scale(b, f);
        a = scale(a, f);
    }
    if let Some(f) = cast(b, a - b)? {
        a = scale(a, f);
    }
    let dist = a.distance(reference);
    dist.is_finite().then_some((a, (1. - dist / half.length()).clamp(0., 1.)))
        .filter(|(_, weight)| weight.is_finite())
}

#[cfg(test)]
#[test]
fn uc1_zoom_sphere_uses_distinct_short_probe_and_retries_in_stock_order() {
    use glam::Vec3;
    let reference = Vec3::new(4., 3., 2.);
    let candidate = reference + Vec3::X * 2.;
    let side_reference = reference + Vec3::Y * 2.;
    let mut calls = Vec::new();
    let clear = zoom_obstruction(candidate, reference, side_reference, |q| {
        calls.push(q);
        Some(None)
    });
    assert_eq!(clear, Some((reference, 1.)));
    assert_eq!(calls, [ZoomSphere { from: reference - Vec3::X * 0.5,
        delta: Vec3::X * 0.5, radius: 0.2, flags: [0x712, 0, 0, 0] }]);

    let mut calls = Vec::new();
    let mut replies = [Some(0.01), Some(0.5), Some(0.5), Some(0.5)].into_iter();
    let hit = zoom_obstruction(candidate, reference, side_reference, |q| {
        calls.push(q);
        replies.next()
    });
    assert_eq!(hit, Some((reference + Vec3::X * 0.25, 0.5)));
    assert_eq!(calls[1].from, reference);
    assert_eq!(calls[1].delta, Vec3::X * 2.);
    assert_eq!(calls[2].from, reference);
    assert_eq!(calls[2].delta, Vec3::Y);
    assert_eq!(calls[3].from, reference + Vec3::Y * 0.5);
    assert_eq!(calls[3].delta, (Vec3::X - Vec3::Y) * 0.5);
    assert_eq!(zoom_obstruction(candidate, reference, side_reference, |_| None), None);
}

/// CameraControlZoom +0x1800 (518c38/519178/518e20). The stored
/// velocity is along the queued path length, not a Cartesian spring.
/// 516128 transforms the sampled relative result back into world space.
#[derive(Clone)]
pub(crate) struct ZoomTravel {
    position: glam::Vec3,
    velocity: f32,
    pending: std::collections::VecDeque<glam::Vec3>,
}

#[allow(dead_code)]
impl ZoomTravel {
    /// 515ea0 returns the corrected world eye relative to the incoming
    /// look center, expressed in the post-modifier camera axes. 516128
    /// feeds that local point through the path receiver and rotates the
    /// sampled local point back into the same world frame.
    pub(crate) fn compose_obstruction(
        &mut self,
        modified_eye: glam::Vec3,
        modified_rotation: glam::Quat,
        look_center: glam::Vec3,
        obstruction_reference: glam::Vec3,
        seconds: f32,
        cast: impl FnMut(ZoomSphere) -> Option<Option<f32>>,
    ) -> Option<(glam::Vec3, f32)> {
        if !modified_rotation.is_normalized() { return None; }
        let (corrected, close) = zoom_obstruction(modified_eye, obstruction_reference, look_center, cast)?;
        let local = modified_rotation.conjugate() * (corrected - look_center);
        let eye = look_center + modified_rotation * self.advance(local, seconds)?;
        eye.is_finite().then_some((eye, close))
    }

    pub(crate) fn new(initial: glam::Vec3) -> Option<Self> {
        initial.is_finite().then_some(Self { position: initial, velocity: 0., pending: Default::default() })
    }

    pub(crate) fn advance(&mut self, sample: glam::Vec3, seconds: f32) -> Option<glam::Vec3> {
        if !sample.is_finite() || !seconds.is_finite() || seconds < 0. { return None; }
        let distinct = self.pending.back()
            .is_none_or(|last| sample.distance(*last) > f32::from_bits(0x3a03_126f));
        if distinct {
            if self.pending.len() == 256 { return None; }
            self.pending.push_back(sample);
        }
        let mut path = 0.;
        let mut prior = None::<glam::Vec3>;
        // Match 518c70: links between samples first, then the head
        // link from the current position. This is not displacement.
        for &point in &self.pending {
            if let Some(previous) = prior { path += point.distance(previous); }
            prior = Some(point);
        }
        path += self.pending.front()?.distance(self.position);
        let spring = crate::uc1_camera::FollowSpring {
            position: path,
            velocity: self.velocity,
        }.advance(0., 20., seconds)?;
        self.velocity = spring.velocity;
        // 518f48..518fb0: minimum travel is the current simulation
        // frame duration, from the *same* global 1018b044 that
        // 51629c gives to the follower's spring.
        let mut distance = (path - spring.position).max(seconds);
        if distance <= 0. { return Some(self.position); }
        while let Some(&head) = self.pending.front() {
            let direction = head - self.position;
            let len = direction.length();
            if distance < len {
                self.position = direction.mul_add(glam::Vec3::splat(distance / len), self.position);
                break;
            }
            self.position = head;
            self.pending.pop_front();
            distance -= len;
            if distance <= 0. { break; }
        }
        Some(self.position)
    }
}

#[cfg(test)]
#[test]
fn uc1_zoom_travel_keeps_corners_and_consumes_native_distance_instead_of_lerping() {
    use glam::Vec3;
    let mut travel = ZoomTravel::new(Vec3::ZERO).unwrap();
    assert_eq!(travel.advance(Vec3::X, 0.), Some(Vec3::ZERO));
    assert_eq!(travel.advance(Vec3::new(1.0003, 0., 0.), 0.), Some(Vec3::ZERO));
    let first = travel.advance(Vec3::new(1., 1., 0.), 0.05).unwrap();
    assert_eq!(first.y, 0., "the first step follows the original right angle");
    assert!((first.x - 0.5267034).abs() <= 2e-6);
    assert!(travel.velocity < 0.);
    let second = travel.advance(Vec3::new(1., 1., 0.), 0.10).unwrap();
    assert_eq!(second.x, 1.);
    assert!(second.y > 0. && second.y < 1.);
    let mut minimum = ZoomTravel::new(Vec3::ZERO).unwrap();
    assert_eq!(minimum.advance(Vec3::X * 0.001, 0.01), Some(Vec3::X * 0.001));
}

#[cfg(test)]
#[test]
fn uc1_zoom_obstruction_smooths_in_current_modified_axes() {
    use glam::{Quat, Vec3};
    let center = Vec3::new(5., 3., 2.);
    let q = Quat::from_rotation_y(1.2);
    let reference = center + q * Vec3::new(0.5, 0.25, -0.75);
    let mut previous = ZoomTravel::new(Vec3::Z * -2.).unwrap();
    let mut applied = Vec::new();
    let (eye, close) = previous.compose_obstruction(center - q * Vec3::Z * 2.,
        q, center, reference, 0.05, |sweep| { applied.push(sweep); Some(None) }).unwrap();
    assert_eq!(close, 1.);
    assert_eq!(applied.len(), 1);
    let want = center + q * Vec3::new(0.13167585, 0.06583793, -1.6708103);
    assert!(eye.abs_diff_eq(want, 3e-6), "{eye:?}");
}

/// CameraControlLookAround reads a different right-stick lane from the
/// script pad or Aiming3. The raw X keeps its scale; large lateral motion
/// steals up to 0.30 from the Y response before its remaining range is
/// renormalized (4fdc60, 4fdf38..4fe000). Inputs are the current original
/// pad sample; the two flags stand for the original option words +0x2e8/ec.
pub(crate) fn look_axes(right: [f32; 2], invert: [bool; 2]) -> [f32; 2] {
    let [x, y] = std::array::from_fn(|i| if invert[i] { -right[i] } else { right[i] });
    const THRESHOLD: f32 = f32::from_bits(0x3e99_999a);
    const SLOPE: f32 = f32::from_bits(0x4055_5555);
    let pressure = ((x.abs() - THRESHOLD) * SLOPE).clamp(0., 1.);
    let dead = pressure * THRESHOLD;
    let pitch = ((y.abs() - dead) / (1. - dead)).clamp(0., 1.);
    [x, if y < 0. { -pitch } else { pitch }]
}

#[cfg(test)]
#[test]
fn uc1_lookaround_lateral_pressure_only_remaps_y_and_keeps_original_inversions() {
    let eps = 4. * f32::EPSILON;
    let check = |raw, invert, expected:[f32;2]| {
        let result = look_axes(raw, invert);
        assert_eq!(result[0], expected[0]);
        assert!((result[1] - expected[1]).abs() <= eps, "raw={raw:?}, result={result:?}");
    };
    check([0.2, -0.4], [false, false], [0.2, -0.4]);
    check([0.3, 0.65], [true, true], [-0.3, -0.65]);
    check([0.45, 0.4], [false, false], [0.45, 0.25 / 0.85]);
    check([0.8, 0.2], [true, false], [-0.8, 0.]);
    check([0.8, 0.65], [false, false], [0.8, 0.5]);
    check([0.8, -1.], [true, false], [-0.8, -1.]);
    assert_eq!(look_axes([1., -0.], [false, false])[1].to_bits(), 0, "fsel treats -0 as nonnegative");
}

/// Retail type-11 CameraControlLookAround. These flags belong to the
/// admitted controller, not the player's guessed movement state.
#[derive(Debug)]
pub(crate) struct LookAround([LookPacket; 3]);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LookPacket {
    pub(crate) id: u32,
    pub(crate) pitch_limits: [f32; 2],
    pub(crate) rates: [f32; 2],
}

/// 75ab28 is fmodf. The original signed interval preserves both exact
/// signed 180s, unlike a half-open rem_euclid interval.
fn signed_camera_degrees(angle: f32) -> f32 {
    let a = angle % 360.;
    if a < -180. { a + 360. } else if a > 180. { a - 360. } else { a }
}

impl LookPacket {
    fn limit_pitch(self, pitch: f32) -> f32 {
        let [minimum, maximum] = self.pitch_limits.map(signed_camera_degrees);
        signed_camera_degrees(pitch.max(minimum)).min(maximum)
    }

    /// The free (non-target) branch at 4fffb0..5000e8. The two stick
    /// samples are already conditioned by 4fdc60 and 4fdf38, respectively;
    /// the frame-scale float is the original caller's 1018b044 value.
    /// This is the candidate camera orientation, not the rendered pose:
    /// no target tracking, collision or authored-camera arbitration here.
    pub(crate) fn free_angles(self, angles: [f32; 2], axes: [f32; 2], frame_scale: f32) -> Option<[f32; 2]> {
        let [yaw, pitch] = angles;
        let [x, y] = axes;
        let [yaw_rate, pitch_rate] = self.rates;
        let yaw = signed_camera_degrees((-x).mul_add(frame_scale * yaw_rate, yaw));
        let pitch = signed_camera_degrees(y.mul_add(frame_scale * pitch_rate, pitch));
        (yaw.is_finite() && pitch.is_finite()).then(|| [yaw, self.limit_pitch(pitch)])
    }

    /// Host right/up-normalized input, with the same ordinary camera
    /// pipeline as the stock type-11 controller (5037ec -> 4fdce0 ->
    /// cf828, 4ffc90/4ffca4 and 4fffb0). The PS3 report is right/down;
    /// the host's forward is [sin(yaw), 0, -cos(yaw)] while the native
    /// heading describes [sin(yaw), 0, cos(yaw)] and positive down pitch.
    /// The original defaults at b19e0/e4 are both zero. Other save option
    /// values can be passed unchanged once their producer is connected.
    pub(crate) fn host_free_angles(
        self, host: [f32; 2], stick: [f32; 2], invert: [bool; 2], seconds: f32,
    ) -> Option<[f32; 2]> {
        if !stick.into_iter().chain(host).all(f32::is_finite)
            || !seconds.is_finite() || seconds < 0. { return None; }
        let pad = [stick[0].clamp(-1., 1.), -stick[1].clamp(-1., 1.)];
        const INNER: f32 = f32::from_bits(0x3e4c_cccd);
        const OUTER: f32 = f32::from_bits(0x3f66_6666);
        let length = pad[0].mul_add(pad[0], pad[1] * pad[1]).sqrt();
        let right = if length <= INNER {
            [0.; 2]
        } else {
            let scale = ((length - INNER) / (OUTER - INNER)).min(1.);
            pad.map(|a| (a * length.recip()) * scale)
        };
        let axes = look_axes(right, invert);
        let input = [180. - host[0].to_degrees(), -host[1].to_degrees()];
        let [y, p] = self.free_angles(input, axes, seconds)?;
        Some([signed_camera_degrees(180. - y).to_radians(), -p.to_radians()])
    }

    /// Targeted candidate (4ffccc..4fffac) after 4ffa50 stored the
    /// contextual point. The origin is the bound process root, not the
    /// already composed follow camera. The submitted arbitration
    /// supplies its own weight at +0x10; this does not acquire authority.
    pub(crate) fn target_angles(self, from: glam::Vec3, target: glam::Vec3,
        previous: [f32; 2], weight: f32) -> Option<[f32; 2]>
    {
        if !weight.is_finite() || !previous.into_iter().all(f32::is_finite) { return None; }
        let delta = (target - from).try_normalize()?;
        let len = delta.x.mul_add(delta.x, delta.z * delta.z).sqrt();
        const RAD_TO_DEG: f32 = f32::from_bits(0x4265_2ee1);
        // 43188 explicitly normalizes the planar pair and returns zero
        // when the projected direction has no horizontal length.
        let yaw = if len > 0. {
            let reciprocal = 1. / len;
            (delta.x * reciprocal).atan2(delta.z * reciprocal) * RAD_TO_DEG
        } else { 0. };
        // 43000 negates atan2(y, horizontal length).
        let pitch = -delta.y.atan2(len) * RAD_TO_DEG;
        let blend = |current: f32, goal: f32| {
            let error = current - signed_camera_degrees(goal);
            let goal = if error < -180. {
                current - (error + 360.)
            } else if error > 180. {
                current + (360. - error)
            } else {
                current - error
            };
            signed_camera_degrees(current.mul_add(1. - weight, goal * weight))
        };
        Some([blend(previous[0], yaw), self.limit_pitch(blend(previous[1], pitch))])
    }
}

impl LookAround {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        const KEYS: [(&str, u32); 3] = [
            ("*camera-lookaround-settings*", 0x95ba_9c77),
            ("*camera-lookaround-swim-settings*", 0x4b42_bca7),
            ("*camera-lookaround-jetski-settings*", 0x9ad2_bc75),
        ];
        let mut dc = Dc::default();
        dc.load(sid("camera"), bytes)?;
        ensure!(dc.uc1, "not UC1 camera data");
        let module = dc.module(sid("camera")).context("UC1 camera module missing")?;
        let decode = |(key, id): (&str, u32)| -> Result<LookPacket> {
            ensure!(sid(key) == id, "unexpected UC1 lookaround name/hash {key}");
            let mut entries = module.entries.iter().filter(|e| e.0 == id);
            let &(_, at) = entries.next().with_context(|| format!("missing UC1 {key}"))?;
            ensure!(entries.next().is_none(), "duplicate UC1 {key}");
            ensure!(at >= module.base.saturating_add(4)
                && at.checked_add(0x38).is_some_and(|end| end <= module.base.saturating_add(module.len)),
                "truncated UC1 {key}");
            ensure!(dc.mem.u32(at - 4)? == 0x70dd_28c0 && dc.mem.type_of(at)? == 0xca77_5555,
                "unexpected UC1 lookaround class: {key}");
            let pitch_limits = [dc.mem.f32(at + 0x2c)?, dc.mem.f32(at + 0x28)?];
            let rates = [dc.mem.f32(at + 0x30)?, dc.mem.f32(at + 0x34)?];
            ensure!(pitch_limits[0] >= -180. && pitch_limits[0] <= pitch_limits[1] && pitch_limits[1] <= 180.
                && rates.into_iter().all(|f| f.is_finite() && f >= 0.), "invalid UC1 lookaround angles: {key}");
            Ok(LookPacket { id, pitch_limits, rates })
        };
        let [common, swim, jetski] = KEYS;
        Ok(Self([decode(common)?, decode(swim)?, decode(jetski)?]))
    }

    /// 4ffc40/501190 -> 4ffc44/501170. The +0x192 byte is read after
    /// +0x191, so swimming takes precedence when both flags are true.
    pub(crate) fn select(&self, jetski: bool, swim: bool) -> LookPacket {
        self.0[if swim { 1 } else if jetski { 2 } else { 0 }]
    }
}

#[cfg(test)]
#[test]
#[ignore = "uses installed UC1 CameraControlLookAround packets"]
fn uc1_retail_lookaround_selects_actual_profiles_and_native_free_angles() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let source = std::fs::read(root.join("dc1/camera.bin"))?;
    let table = LookAround::read(&source)?;
    let [common, swim, jetski] = [table.select(false, false), table.select(false, true), table.select(true, false)];
    assert_eq!([common.id, swim.id, jetski.id], [0x95ba_9c77, 0x4b42_bca7, 0x9ad2_bc75]);
    assert_eq!(table.select(true, true), swim);
    for (packet, minimum) in [(common, -40.), (swim, -15.), (jetski, -30.)] {
        assert_eq!(packet.pitch_limits, [minimum, 85.]);
        assert_eq!(packet.rates, [60., 90.]);
        assert_eq!(packet.free_angles([22., 42.], [0.75, -0.5], 0.5), Some([-0.5, 19.5]));
        assert_eq!(packet.free_angles([-170., -20.], [1., -1.], 1.), Some([130., minimum]));
        assert_eq!(packet.free_angles([170., 80.], [-1., 1.], 0.5), Some([-160., 85.]));
        assert_eq!(packet.free_angles([180., 0.], [0., 0.], 1.), Some([180., 0.]));
        assert_eq!(packet.free_angles([-180., 0.], [0., 0.], 1.), Some([-180., 0.]));
        assert_eq!(packet.free_angles([f32::NAN, 0.], [0., 0.], 1.), None);
    }
    use glam::Vec3;
    let origin = Vec3::new(100., 30., -70.);
    let close = |actual: [f32; 2], expected: [f32; 2]| {
        for (a, b) in actual.into_iter().zip(expected) { assert!((a - b).abs() < 0.0001, "{actual:?}"); }
    };
    let host = |p: LookPacket, start: [f32; 2], stick, invert, seconds| {
        p.host_free_angles(start.map(f32::to_radians), stick, invert, seconds)
            .unwrap().map(f32::to_degrees)
    };
    close(host(common, [0., 0.], [0.19, 0.], [false; 2], 0.5), [0., 0.]);
    close(host(common, [0., 0.], [0.55, 0.], [false; 2], 0.5), [15., 0.]);
    close(host(common, [0., 0.], [1., 0.], [false; 2], 0.5), [30., 0.]);
    close(host(common, [0., 0.], [1., 0.], [true, false], 0.5), [-30., 0.]);
    close(host(common, [0., 0.], [0., 1.], [false; 2], 0.5), [0., 40.]);
    close(host(common, [0., 0.], [0., 1.], [false, true], 0.5), [0., -45.]);
    let diagonal = std::f32::consts::FRAC_1_SQRT_2;
    close(host(common, [0., 0.], [1., 1.], [false; 2], 0.5),
        [30. * diagonal, 45. * (diagonal - 0.3) / 0.7]);
    close(host(common, [170., 0.], [1., 0.], [false; 2], 0.5), [-160., 0.]);
    assert!(common.host_free_angles([0.; 2], [0., f32::NAN], [false; 2], 1.).is_none());
    close(common.target_angles(origin, origin + Vec3::X, [10., 15.], 0.5).unwrap(), [50., 7.5]);
    close(common.target_angles(origin, origin + Vec3::Y, [0., 0.], 1.).unwrap(), [0., -40.]);
    close(swim.target_angles(origin, origin + Vec3::Y, [0., 0.], 1.).unwrap(), [0., -15.]);
    close(common.target_angles(origin, origin - Vec3::Y, [0., 0.], 1.).unwrap(), [0., 85.]);
    // Heading −170 must move across the seam from +175, not through zero.
    let a = -170f32.to_radians();
    let p = origin + Vec3::new(a.sin(), 0., a.cos()) * 20.;
    close(common.target_angles(origin, p, [175., 0.], 0.5).unwrap(), [-177.5, 0.]);
    let a = 170f32.to_radians();
    let p = origin + Vec3::new(a.sin(), 0., a.cos()) * 20.;
    close(common.target_angles(origin, p, [-175., 0.], 0.5).unwrap(), [177.5, 0.]);
    assert_eq!(common.target_angles(origin, origin, [12., 9.], 1.), None, "a missing direction cannot replace the view");
    assert!(LookAround::read(&std::fs::read(root.join("dc1/camera-settings.bin"))?).is_err());
    let mut bad = source;
    let at = bad.windows(4).position(|bytes| bytes == 0x95ba_9c77u32.to_be_bytes()).context("lookup row")?;
    bad[at..at + 4].fill(0);
    assert!(LookAround::read(&bad).is_err());
    Ok(())
}

/// Region fallback rows of *contextual-look-definitions*. Script-offered
/// process targets (e.g. the seaplane) use the earlier 2b5970 branch
/// instead, with slot -1 and no lookup in these rows.
#[derive(Debug)]
pub(crate) struct ContextualLook(Vec<ContextualRow>);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ContextualRow {
    pub(crate) index: usize,
    pub(crate) entry: u32,
    pub(crate) target: u32,
    pub(crate) side_effect: u32,
}

impl ContextualLook {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let mut dc = Dc::default();
        let module_name = sid("contextual-look");
        dc.load(module_name, bytes)?;
        ensure!(dc.uc1, "not UC1 contextual-look data");
        let module = dc.module(module_name).context("UC1 contextual-look module missing")?;
        let rows_id = sid("*contextual-look-definitions*");
        ensure!(rows_id == 0x988a_2573, "unexpected UC1 contextual-look hash");
        let mut rows = module.entries.iter().filter(|e| e.0 == rows_id);
        let &(_, at) = rows.next().context("missing UC1 contextual-look definitions")?;
        let bounds = |start: u32, len: u32| {
            start >= module.base && start.checked_add(len).is_some_and(|end| end <= module.base.saturating_add(module.len))
        };
        ensure!(rows.next().is_none() && at >= 4 && bounds(at - 4, 12)
            && dc.mem.type_of(at)? == 0x74ec_c647 && dc.mem.u32(at - 4)? == 0xdb7c_17a6,
            "invalid UC1 contextual-look header");
        let count = dc.mem.u32(at)?;
        let base = dc.mem.u32(at + 4)?;
        let bytes = count.checked_mul(36).context("UC1 contextual-look row overflow")?;
        ensure!(bounds(base, bytes) && count <= 65536, "truncated UC1 contextual-look definitions");
        let mut catalogue = Vec::with_capacity(count as usize);
        for index in 0..count {
            let row = base + index * 36;
            // 2b5ac4..2b5b28 scans +0x10, not the +0x04 entry SID.
            // 1ebc84..1ebcd8 only uses +0x1c/+0x20 for selected slots >0.
            catalogue.push(ContextualRow { index: index as usize, entry: dc.mem.u32(row + 4)?,
                target: dc.mem.u32(row + 16)?, side_effect: dc.mem.u32(row + 32)? });
        }
        Ok(Self(catalogue))
    }

    pub(crate) fn len(&self) -> usize { self.0.len() }

    pub(crate) fn resolve_region_target(&self, id: u32) -> Option<ContextualRow> {
        self.0.iter().copied().find(|row| row.target == id)
    }
}

#[cfg(test)]
#[test]
#[ignore = "uses installed UC1 contextual-look definitions"]
fn uc1_retail_contextual_region_looks_use_target_key_order_and_optional_effects() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let bytes = std::fs::read(root.join("dc1/contextual-look.bin"))?;
    let table = ContextualLook::read(&bytes)?;
    assert_eq!(table.len(), 37);
    assert_eq!(table.resolve_region_target(sid("contextual-look-barrel-1")).map(|r| r.index), Some(0));
    assert_eq!(table.0[33].target, sid("pirate-79"));
    assert_eq!(table.resolve_region_target(sid("pirate-79")).map(|r| r.index), Some(21));
    let vine = table.resolve_region_target(sid("contextual-look-target-4")).context("original Jungle vine target")?;
    assert_eq!(vine, ContextualRow { index:13, entry:0xac39_d532, target:0x277d_8241,
        side_effect:sid("jungle-vine-contextual-look") });
    assert!(table.resolve_region_target(vine.entry).is_none());
    assert!(table.resolve_region_target(sid("seaplane-1")).is_none(), "director-offered process is not a lookup row");
    let mut broken = bytes;
    broken[0x60..0x64].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(ContextualLook::read(&broken).is_err());
    Ok(())
}

/// Aim-mode request numbers handed to IPlayerCameraController virtual
/// +0x0c (1ecfa0..1ecfd4). They are not the level-spawner mode SIDs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
#[allow(dead_code)]
pub(crate) enum PlayerAimMode {
    Zoom = 10,
    LookAround = 11,
}

/// An accepted renderer/controller receipt from the player's own camera
/// slot. A request alone, a mounted packet, or the presence of a weapon
/// is not proof of a live type-10 camera (2b1fd0→2c4d20→2dbc48).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[allow(dead_code)]
pub(crate) struct AimCameraReceipt {
    pub(crate) player_birth: u64,
    pub(crate) controller_birth: u64,
    pub(crate) mode: PlayerAimMode,
}

#[allow(dead_code)]
impl AimCameraReceipt {
    pub(crate) fn is_live_zoom(self, player_birth: Option<u64>, controller_birth: Option<u64>) -> bool {
        self.mode == PlayerAimMode::Zoom &&
            player_birth == Some(self.player_birth) &&
            controller_birth == Some(self.controller_birth)
    }
}

/// The ordinary active OldPlayer Aiming skill's separate float return
/// for message 0xb5e780aa. This does not query camera ownership and must
/// not be returned from another skill's message slot.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct AimSkillClock {
    mode: PlayerAimMode,
    zoom_started: u64,
    aim_time: f32,
}

#[allow(dead_code)]
impl AimSkillClock {
    pub(crate) fn enter(look_around: bool, gameplay_tick: u64) -> Self {
        let mode = if look_around { PlayerAimMode::LookAround } else { PlayerAimMode::Zoom };
        // 1ebaa0 clears the script value. The normal zoom entry writes
        // its own timestamp (1ebba8..1ebbb4), even before the first tick.
        Self { mode, zoom_started: gameplay_tick, aim_time: 0. }
    }

    /// Advance only after the active skill has exercised the native
    /// selector. This is a 300 Hz gameplay-clock sample, not wall time.
    pub(crate) fn update(&mut self, mode: PlayerAimMode, gameplay_tick: u64) {
        match mode {
            PlayerAimMode::LookAround => self.aim_time = 0.,
            PlayerAimMode::Zoom => {
                if self.mode == PlayerAimMode::LookAround {
                    // 1eda78..1edab4 resets on LookAround -> Zoom before
                    // executing the normal zoom timestamp calculation.
                    self.zoom_started = gameplay_tick;
                }
                let elapsed = gameplay_tick.wrapping_sub(self.zoom_started) as i64;
                // fcfid; frsp; fmuls, not a double division by 300.
                self.aim_time = (elapsed as f64 as f32) * f32::from_bits(0x3b5a_740e);
            }
        }
        self.mode = mode;
    }

    /// Stored per skill instance: reading it does not advance the clock.
    pub(crate) fn script_value(self) -> f32 {
        self.aim_time
    }
}

#[test]
fn uc1_native_aim_predicates_distinguish_live_zoom_from_skill_time() {
    use PlayerAimMode::{LookAround, Zoom};

    let r = AimCameraReceipt { player_birth: 8, controller_birth: 31, mode: Zoom };
    assert!(r.is_live_zoom(Some(8), Some(31)));
    assert!(!r.is_live_zoom(Some(9), Some(31)));
    assert!(!r.is_live_zoom(Some(8), Some(32)));
    assert!(!r.is_live_zoom(Some(8), None));
    assert!(!AimCameraReceipt { mode: LookAround, ..r }.is_live_zoom(Some(8), Some(31)));

    let mut clock = AimSkillClock::enter(false, 600);
    assert_eq!(clock.script_value(), 0.);
    clock.update(Zoom, 615);
    assert_eq!(clock.script_value(), 0.05);
    clock.update(Zoom, 615);
    assert_eq!(clock.script_value(), 0.05, "gameplay pause does not accrue wall time");
    clock.update(LookAround, 900);
    assert_eq!(clock.script_value(), 0.);
    clock.update(Zoom, 1200);
    assert_eq!(clock.script_value(), 0.);
    clock.update(Zoom, 1500);
    assert_eq!(clock.script_value(), 1.);
    let mut wrapped = AimSkillClock::enter(false, u64::MAX - 2);
    wrapped.update(Zoom, 0);
    assert_eq!(wrapped.script_value(), 0.01);
    assert_eq!(AimSkillClock::enter(true, 615).script_value(), 0.);
}

#[test]
fn uc1_camera_weight_selects_original_maximum_without_unit_clamping() {
    assert_eq!(weight(0.875, 0.25), 0.875);
    assert_eq!(weight(0.875, -0.25), 0.875);
    assert_eq!(weight(0.875, -0.), 0.875);
    assert_eq!(weight(0.5, 0.75), 0.75);
    assert_eq!(weight(1.25, 0.5), 1.25, "native does not clamp");
}

#[test]
#[ignore = "uses the original UC1 DC camera data"]
fn uc1_retail_no_cover_camera_rejects_stale_wrong_class_and_nonfinite_packets() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let source = std::fs::read(root.join("dc1/camera.bin"))?;
    let original = NoCover::read(&source)?;
    assert_eq!(original.select(0, false).pitch_limits, [45., 60.]);
    assert_eq!(original.select(0, true).pitch_limits, [45., 55.]);
    assert_eq!(original.select(1, false).pitch_limits, [80., 60.]);
    assert_eq!(original.select(1, true).pitch_limits, [80., 60.]);
    assert!(original.0.iter().all(|packet| packet.live_basis_flags == [true, false]));
    for left in [false, true] {
        assert_eq!(original.select(1, left), original.select(2, left));
        for n in [0, 3, 4, u32::MAX] {
            assert_eq!(original.select(0, left), original.select(n, left));
        }
        assert_ne!(original.select(0, left).id, original.select(1, left).id);
    }
    assert!(NoCover::read(&std::fs::read(root.join("dc1/camera-settings.bin"))?).is_err());

    let mut raw = source;
    let mut dc = Dc::default();
    let m = dc.load(sid("camera"), &raw)?;
    let record = (m.entries.iter().find(|e| e.0 == KEYS[0].1).unwrap().1 - m.base) as usize;
    for (at, corrupt) in [(record - 4, 0), (record + 0x3c, 0),
        (record + 0x40, (-1_f32).to_bits()), (record + 0x4c, f32::NAN.to_bits())] {
        let before: [u8; 4] = raw[at..at + 4].try_into()?;
        raw[at..at + 4].copy_from_slice(&corrupt.to_be_bytes());
        assert!(NoCover::read(&raw).is_err());
        raw[at..at + 4].copy_from_slice(&before);
    }
    Ok(())
}


#[test]
#[ignore = "uses retail UC1 camera and GRAF inputs"]
fn uc1_retail_camera_pitch_reaches_the_authored_idle_additive_port() -> Result<()> {
    use crate::uc1_player_graph::{AimControllerBlend, AimIdle, AimProjection};

    let root =
        std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let pack = NoCover::read(&std::fs::read(root.join("dc1/camera.bin"))?)?;
    let game = root.ancestors().nth(4).context("installed PS3 game directory")?;
    let idle = AimIdle::read(&std::fs::read(game.join(crate::uc1_player_graph::PATH))?)?;
    // Fixed native-input vector, not simulated pad input. At -55 degrees
    // the left pistol packet saturates port 9; the right packet does not.
    let pitch = AimProjection { yaw_degrees: 0., pitch_degrees: -55. };
    let mut blend = AimControllerBlend::default();
    for left in [false, true] {
        let camera = pack.select(0, left);
        assert!(blend.sample(pitch, [60.; 2], camera.pitch_limits, 1. / 30., false));
        let stack = idle.layers(1, blend.graph_pitch()).context("stock pistol variant")?;
        assert_eq!(stack.base, "idle-base-noarms");
        assert_eq!(stack.additive, [("1p-gunout-aim-rotate", 1.), ("1p2h-aim-up", 0.),
            ("1p2h-aim-down", if left { 1. } else { 55. / 60. })]);
    }
    let pitch = AimProjection { yaw_degrees: 0., pitch_degrees: 40. };
    let camera = pack.select(2, false);
    assert!(blend.sample(pitch, [60.; 2], camera.pitch_limits, 1. / 30., false));
    let stack = idle.layers(2, blend.graph_pitch()).context("stock long-gun variant")?;
    assert_eq!(stack.additive, [("idle-gunout-aim-1lg2h-add", 1.),
        ("1lg2h-aim-up", 0.5), ("1lg2h-aim-down", 0.)]);
    Ok(())
}


#[test]
#[ignore = "uses UC1 original no-cover camera packets"]
fn uc1_retail_camera_offset_uses_each_original_aim_basis_and_primary_field() -> Result<()> {
    use glam::Vec3;
    let root =
        std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let pack = NoCover::read(&std::fs::read(root.join("dc1/camera.bin"))?)?;
    let refs = [Vec3::new(1., 2., 3.), Vec3::new(4., 5., 6.)];
    let direction = Vec3::new(0., 0.6, 0.8);
    let right = pack.select(0, false);
    let a = right.offset_sample(refs, direction, true, 0.).context("first reference")?;
    let b = right.offset_sample(refs, direction, true, 1.).context("second reference")?;
    let b_before_sample = right.offset_sample(refs, direction, false, 1.).context("unsampled basis")?;
    assert!(a.abs_diff_eq(Vec3::new(0.25, 0.9, 3.2), 1e-6), "{a:?}");
    assert!(b.abs_diff_eq(Vec3::new(3.65, 5.45, 5.5), 1e-6), "{b:?}");
    assert!(b_before_sample.abs_diff_eq(Vec3::new(3.65, 5.06, 5.33), 1e-6), "{b_before_sample:?}");
    let left = pack.select(0, true).offset_sample(refs, direction, true, 0.).context("left")?;
    assert!(left.abs_diff_eq(Vec3::new(1.75, 0.9, 3.2), 1e-6), "{left:?}");
    let extrap = right.offset_sample(refs, direction, true, 1.25).context("raw primary")?;
    assert!(extrap.abs_diff_eq(a + (b - a) * 1.25, 1e-6) && !extrap.abs_diff_eq(b, 0.1));
    assert!(right.offset_sample(refs, Vec3::Y, true, 0.).is_none());
    assert!(right.offset_sample(refs, direction, true, f32::NAN).is_none());
    Ok(())
}

#[test]
#[ignore = "uses UC1 original no-cover camera packets"]
fn uc1_retail_ordinary_zoom_builds_separate_target_and_shoulder_offset() -> Result<()> {
    use glam::Vec3;
    let root = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let pack = NoCover::read(&std::fs::read(root.join("dc1/camera.bin"))?)?;
    let player = Vec3::new(2., 3., 5.);
    let carry = Vec3::new(0.125, -0.25, 0.5);
    let forward = Vec3::new(0., 0.6, 0.8);
    let right = pack.select(0, false);
    let left = pack.select(0, true);
    let expected = |distance: f32| Vec3::new(2.125, 4.05, 5.5) - forward * distance;
    let far = right.ordinary_eye(player, carry, forward, 0.).context("far target")?;
    assert_eq!(right.modifier_weight.to_bits(), 0x3e4c_cccd);
    let center = Vec3::new(2.125, 4.05, 5.5);
    assert_eq!(pack.1, [[0.27, 0.55, 0.4], [-0.2, 0.55, 0.4]]);
    let right_reference = pack.obstruction_reference(center, Vec3::Z, false).context("right close profile")?;
    let left_reference = pack.obstruction_reference(center, Vec3::Z, true).context("left close profile")?;
    assert!(right_reference.abs_diff_eq(center + Vec3::new(-0.27, 0.4, -0.55), 1e-6));
    assert!(left_reference.abs_diff_eq(center + Vec3::new(0.2, 0.4, -0.55), 1e-6));
    let near = right.ordinary_eye(player, carry, forward, 1.).context("near target")?;
    let flipped = left.ordinary_eye(player, carry, forward, 0.).context("left shoulder")?;
    let extrap = right.ordinary_eye(player, carry, forward, 1.25).context("offset extrapolation")?;
    assert!(far.target.abs_diff_eq(expected(2.), 1e-6));
    assert!(near.target.abs_diff_eq(expected(0.5), 1e-6));
    assert!(far.offset.abs_diff_eq(Vec3::new(-0.75, -0.06, -0.58), 1e-6), "{far:?}");
    assert!(near.offset.abs_diff_eq(Vec3::new(-0.35, 1.10, -1.45), 1e-6), "{near:?}");
    assert!(flipped.offset.abs_diff_eq(Vec3::new(0.75, -0.06, -0.58), 1e-6), "{flipped:?}");
    assert_eq!(extrap.target, near.target);
    assert!(extrap.offset.abs_diff_eq(far.offset + (near.offset - far.offset) * 1.25, 1e-6));
    let relocated = right.ordinary_eye(player + Vec3::X, carry, forward, 0.).unwrap();
    assert_eq!(relocated.offset, far.offset);
    assert!(relocated.target.abs_diff_eq(far.target + Vec3::X, 1e-6));
    assert!(right.ordinary_eye(player, Vec3::splat(f32::NAN), forward, 0.).is_none());
    Ok(())
}
