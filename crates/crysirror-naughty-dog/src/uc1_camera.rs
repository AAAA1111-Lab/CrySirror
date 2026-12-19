// SPDX-License-Identifier: MPL-2.0
//! UC1 OldPlayer camera request ownership, independent of lens solvers.
//! Retail 0x2c3670 -> 0x2dbe90 uses a 20-element intrusive pool
//! (0x2dc36c/0x2dc3cc). Selection is signed priority descending,
//! newest first on a tie (0x2dc108..0x2dc15c).
pub(crate) mod background;

/// Retail 50e290 -> 50ea48/50eacc takes the post-controller camera
/// transform. It translates on world Y and left-multiplies by a Z rotation.
/// The shared guest-clock scale is 300 Hz (51a218/51a224), so 3000
/// ticks are ten seconds; 4π drives a distinct five-second heave.
/// The SIMD axis-angle construction implements the same sin/cos pair.
pub(crate) fn ocean_bob(ticks: u64, world_eye: glam::Vec3, lens: glam::Quat) -> (glam::Vec3, glam::Quat) {
    let phase = ticks as f32 * f32::from_bits(0x39ae_c33f);
    let heave = (phase * (2. * std::f32::consts::TAU)).sin() * 0.125;
    let half_roll = (phase * std::f32::consts::TAU).sin() * f32::from_bits(0x3c32_b8c2);
    let (sin, cos) = half_roll.sin_cos();
    (world_eye + glam::Vec3::Y * heave, glam::Quat::from_xyzw(0., 0., sin, cos) * lens)
}

#[cfg(test)]
#[test]
fn uc1_ocean_bob_uses_guest_ticks_and_original_quaternion_order() {
    // Read back 50ea48/50eacc from the isolated retail PPU instruction
    // trace. An X rotation distinguishes both quaternion product orders.
    let p = glam::Vec3::new(2., 3., 4.);
    let q = glam::Quat::from_rotation_x(std::f32::consts::FRAC_PI_3);
    let (eye, r) = ocean_bob(375, p, q);
    assert!(eye.abs_diff_eq(glam::Vec3::new(2., 3.125, 4.), 2e-6));
    assert!(r.abs_diff_eq(glam::Quat::from_xyzw(0.49998513, 0.0038566315, 0.0066798814, 0.86599964), 2e-6));
    let (eye, r) = ocean_bob(1125, p, q);
    assert!(eye.abs_diff_eq(glam::Vec3::new(2., 2.875, 4.), 2e-6));
    assert!(r.z > 0., "heave changed sign but roll has not");
    let (eye, r) = ocean_bob(1875, p, q);
    assert!(eye.abs_diff_eq(glam::Vec3::new(2., 3.125, 4.), 2e-6));
    assert!(r.z < 0., "the second heave peak reverses roll");
    let (eye, r) = ocean_bob(3000, p, q);
    assert!(eye.abs_diff_eq(p, 2e-6));
    assert!(r.abs_diff_eq(q, 2e-6));
}

/// 6adca0 is the original floating random generator used three times
/// to initialize a 50cb08 effect record. A camera-only stream uses
/// the verified boot seed (4e8f8); its distribution and arithmetic
/// match without sharing CrySirror's unrelated gameplay RNG.
pub(crate) struct ShakeRandom(u32, u32, u64);

impl Default for ShakeRandom {
    fn default() -> Self { Self(0x159a_55e5, 0x1f12_3bb5, 1) }
}

impl ShakeRandom {
    fn phase(&mut self) -> f32 {
        self.0 = (self.0 & 0xffff) * 36969 + (self.0 >> 16);
        self.1 = (self.1 & 0xffff) * 18000 + (self.1 >> 16);
        let mixed = (self.0 << 16) | (self.1 & 0xffff);
        self.2 = self.2.wrapping_add(u64::from(mixed)).wrapping_mul(0x2e91_daf6_598a_c4a5)
            % (u64::MAX - 1022);
        (self.2 as u32 as f32 * f32::from_bits(0x2f80_0000)) * std::f32::consts::TAU
    }
}

/// The stock UC1 grenade branch is a procedural rotation, not the
/// later game's camera clip. 50cb08 writes a 450-tick record with
/// rate 1.5×amount and angle 30×amount. 50d958 samples the mode-nine
/// cubic [0,1,-2,1] in 1018df54 and right-composes Y, X, Z rotations.
#[derive(Clone, Copy)]
struct GrenadeShake {
    issued: i64,
    strength: f32,
    phases: [f32; 3],
}

impl GrenadeShake {
    const LENGTH: i64 = 450;

    fn rotation(self, now: i64, lens: glam::Quat) -> Option<glam::Quat> {
        let elapsed = now.checked_sub(self.issued)?;
        if !(0..Self::LENGTH).contains(&elapsed) { return None; }
        let step = f32::from_bits(0x3b5a_740e);
        let t = elapsed as f32 * step;
        let phase = t * (self.strength * 1.5);
        let ratio = t / (Self::LENGTH as f32 * step);
        let env = ratio.mul_add(-2., ratio * ratio) + 1.;
        let carrier = phase * f32::from_bits(0x413c_7edd);
        let x = (carrier + (self.phases[0] + f32::from_bits(0x4096_cbe4))).sin();
        let y = (carrier + (self.phases[1] + f32::from_bits(0x3ec9_0fdb))).sin();
        let z = phase.mul_add(std::f32::consts::TAU, self.phases[2] + std::f32::consts::PI).sin();
        let strength = env * (30. * self.strength) * f32::from_bits(0x3b8e_fa35);
        // The original vector path constructs half-angle sine/cosine.
        let delta = glam::Quat::from_rotation_y(2. * z * strength)
            * glam::Quat::from_rotation_x(2. * y * strength)
            * glam::Quat::from_rotation_z(x * strength);
        Some((lens * delta).normalize())
    }
}

#[derive(Default)]
pub(crate) struct ShakeStack {
    random: ShakeRandom,
    active: Vec<GrenadeShake>,
}

impl ShakeStack {
    fn retire(&mut self, now: i64) {
        // 50c204..50c240 overwrites a retired slot with the tail
        // record before re-testing the current index.
        let mut index = 0;
        while let Some(record) = self.active.get(index) {
            if now.saturating_sub(record.issued) >= GrenadeShake::LENGTH {
                self.active.swap_remove(index);
            } else {
                index += 1;
            }
        }
    }

    pub(crate) fn start(&mut self, now: i64, strength: f32) -> bool {
        if strength.to_bits()!=1.0f32.to_bits(){return false;}
        self.start_native(now,strength)
    }

    /// BCAS20024 StateObject 1B3548 → 1B62BC parses the Calendar
    /// literal 0.4 after its absent named-block lookup; 1B5004 sends
    /// the default retail event 409CFF29 to the live OldPlayer.
    /// 2C3884 → 2C5C54 feeds the amount to the same 50CB08 constructor.
    pub(crate) fn start_calendar_pillar(&mut self,now:i64)->bool {
        self.start_native(now,0.4)
    }

    fn start_native(&mut self,now:i64,strength:f32)->bool {
        if now<0{return false}
        self.retire(now);
        if self.active.len() >= 4 { return false; }
        self.active.push(GrenadeShake { issued: now, strength,
            phases: std::array::from_fn(|_| self.random.phase()) });
        true
    }

    pub(crate) fn apply(&mut self, now: i64, lens: glam::Quat) -> Option<glam::Quat> {
        self.retire(now);
        if self.active.is_empty() { return None; }
        Some(self.active.iter().fold(lens, |view, &shake| shake.rotation(now, view).unwrap_or(view)))
    }

    pub(crate) fn is_empty(&self) -> bool { self.active.is_empty() }

    pub(crate) fn clear(&mut self) { self.active.clear(); }
}

#[cfg(test)]
#[test]
fn uc1_calendar_pillar_camera_matches_original_point_four_receiver() {
    let lens=glam::Quat::from_rotation_x(std::f32::consts::FRAC_PI_4);
    let e=GrenadeShake{issued:720,strength:0.4,phases:[0.25,1.25,2.25]};
    // 0x50dc20 VMX oracle, original scaled amount passed at 2C5C54.
    for (t,want) in [
        (0,[0.43086722,-0.02747118,-0.03647135,0.90125948]),
        (75,[0.37376326,-0.00123157,0.00800337,0.92748880]),
        (225,[0.39000592,0.01323293,0.00010477,0.92071730]),
        (449,[0.38268334,-0.00000025,-0.00000008,0.92387956]),
    ]{
        assert!(e.rotation(t+720,lens).unwrap().abs_diff_eq(glam::Quat::from_array(want),2e-6),"{t}");
    }
    assert!(e.rotation(1170,lens).is_none());
    let mut live=ShakeStack::default();
    assert!(!live.start(720,0.4),"the other admitted IGC still requires its exact 1.0 input");
    assert!(live.start_calendar_pillar(720));
    assert_ne!(live.apply(720,lens),Some(lens));
    assert!(live.apply(1170,lens).is_none());
}

#[cfg(test)]
#[test]
fn uc1_grenade_camera_matches_original_vmx_quaternion_and_expires() {
    // Isolated BCUS98103 50dc20..50e1d8 VMX trace with phases
    // [0.25, 1.25, 2.25] and a non-commuting 45-degree input X lens.
    let lens = glam::Quat::from_rotation_x(std::f32::consts::FRAC_PI_4);
    let effect = GrenadeShake { issued: 0, strength: 1., phases: [0.25, 1.25, 2.25] };
    for (t, wanted) in [
        (0, [0.50234145, -0.06649911, -0.08090389, 0.85830384]),
        (1, [0.50105274, -0.06425259, -0.07914989, 0.85939109]),
        (75, [0.36274546, 0.08195253, 0.03808696, 0.92749602]),
        (149, [0.33566898, -0.04101527, 0.01029595, 0.94103038]),
        (225, [0.40451625, 0.00068330, -0.01010982, 0.91447467]),
        (300, [0.38862178, 0.01217694, 0.00024667, 0.92131686]),
        (449, [0.38268355, 0.00000036, 0.00000015, 0.92387945]),
    ] {
        assert!(effect.rotation(t,lens).unwrap().abs_diff_eq(glam::Quat::from_array(wanted), 2e-6), "{t}");
    }
    assert!(effect.rotation(450, lens).is_none());
    assert!(effect.rotation(-1, lens).is_none());
    let mut random = ShakeRandom::default();
    for phase in [4.6478353_f32, 1.679638, 4.5678544] { assert_eq!(random.phase(), phase); }
    let mut stack = ShakeStack::default();
    assert!(!stack.start(0, f32::NAN));
    for _ in 0..4 { assert!(stack.start(0, 1.)); }
    assert!(!stack.start(1, 1.));
    assert!(stack.apply(449, lens).is_some());
    assert!(stack.apply(450, lens).is_none());
    assert!(stack.start(450, 1.));
}

/// This spawn class provides an authored camera configuration, not a
/// mesh art group. Retail requests snapshot its marker and properties.
pub(crate) fn spawner(process_type: u32, art: Option<&str>) -> bool {
    process_type == 0x0f38_5556 && art == Some("camera-entity")
}

/// The fixed controller's immutable source packet. The stage must retain
/// the marker at enable, not resample it after a different request wins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FixedPacket {
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    /// Raw angle in degrees from +0x18, before native projection conversion.
    pub fov: f32,
}

pub(crate) fn fixed_default(dc: &crate::dc::Dc) -> Option<f32> {
    let module = dc.module(crate::dc::sid("camera"))?;
    let &(_, addr) = module.entries.iter().find(|(id, _)| *id == 0xf0b7_f216)?;
    if dc.mem.u32(addr.checked_sub(4)?).ok()? != 0x2785_71e0 {
        return None;
    }
    // 0x2dc0b8 copies the defaults and 0x4f0ff8 consumes this slot.
    let fov = dc.mem.f32(addr.checked_add(0x18)?).ok()?;
    (0. ..180.).contains(&fov).then_some(fov).filter(|f| *f > 0.)
}

/// Raw stock CameraControlFollow2 inputs, before its Setup/Update
/// history and obstruction stages. Entity settings and Follow defaults
/// are different DC objects, with separately typed ranges.
#[derive(Debug)]
#[allow(dead_code)]
pub(crate) struct FollowSetup {
    entity: [u32; 26],
    follow: [u32; 53],
}

#[allow(dead_code)]
impl FollowSetup {
    /// OldPlayer 2ddc58..2ddca0 passes the selected CameraEntitySettings
    /// to virtual +0x78 / 4f5d28. The native 4ece88..4ed1a0 property
    /// dispatcher writes the following raw fields; the similar sequel
    /// CameraEntitySettings field offsets cannot be reused here.
    pub(crate) fn resolve(dc: &crate::dc::Dc, request: Request,
        marker: &crate::scene::SpawnerRecord) -> Option<Self> {
        use crate::{dc::sid, ss::Property};
        if !dc.uc1 || request.mode != sid("follow") || request.spawner != sid(&marker.name)
            || marker.parent.is_some() || !marker.position.into_iter().all(f32::is_finite) {
            return None;
        }
        const FIELDS: [(u32, usize); 25] = [
            (0x23a0_dad1, 0x40), (0x2761_c766, 0x44), (0x65b3_a416, 0x48),
            (0x29da_c0aa, 0x4c), (0xb99a_6e56, 0x50), (0x82f4_5382, 0x54),
            (0x8635_4e35, 0x58), (0x361b_c929, 0x5c), (0x5631_dc42, 0x60),
            (0x8b52_0b7d, 0x64), (0xfc3f_85af, 0x68), (0xf8b9_477b, 0x6c),
            (0xfc78_5acc, 0x70), (0x3f55_6e22, 0x74), (0x733c_0a9e, 0x78),
            (0x253e_5576, 0x7c), (0xa7f8_4a4b, 0x80), (0x54bf_d545, 0x84),
            (0xcb37_4b84, 0x88), (0x2388_e719, 0x8c), (0x1af6_206d, 0x94),
            (0xf67b_f8ae, 0x98), (0xf45c_b049, 0x9c), (0xb536_e1ee, 0xa0),
            (0xc912_c842, 0xa4),
        ];
        let module = dc.module(sid("camera"))?;
        let entry = |key, class, export_type, size| {
            let mut matches = module.entries.iter().filter(|(id, _)| *id == key);
            let &(_, addr) = matches.next()?;
            (matches.next().is_none()
                && addr >= module.base.checked_add(4)?
                && addr.checked_add(size)? <= module.base.checked_add(module.len)?
                && dc.mem.u32(addr.checked_sub(4)?).ok()? == class
                && dc.mem.type_of(addr).ok()? == export_type).then_some(addr)
        };
        let entity = entry(sid("*default-camera-entity-settings*"), 0x2785_71e0, 0x6281_8e6a, 0xa8)?;
        let global = entry(sid("*camera-follow-settings*"), 0x438d_4444, 0xd515_9a21, 0xd4)?;
        let mut setup = Self { entity: [0; 26], follow: [0; 53] };
        for (i, word) in setup.entity.iter_mut().enumerate() {
            *word = dc.mem.u32(entity + 0x40 + 4 * i as u32).ok()?;
        }
        for (i, word) in setup.follow.iter_mut().enumerate() {
            *word = dc.mem.u32(global + 4 * i as u32).ok()?;
        }
        for (key, value) in &marker.properties {
            let Some((_, offset)) = FIELDS.iter().find(|(id, _)| id == key) else { continue; };
            // All currently admitted data here is the retail spawner's
            // native four-byte float encoding, not vector or string IDs.
            let Property::Float(value) = value else { return None; };
            if !value.is_finite() { return None; }
            setup.entity[(offset - 0x40) / 4] = value.to_bits();
        }
        Some(setup)
    }

    pub(crate) fn entity_word(&self, offset: usize) -> Option<u32> {
        if offset % 4 != 0 { return None; }
        self.entity.get(offset.checked_sub(0x40)? / 4).copied()
    }

    pub(crate) fn follow_word(&self, offset: usize) -> Option<u32> {
        if offset % 4 != 0 { return None; }
        self.follow.get(offset / 4).copied()
    }

    /// When the OldPlayer controller already had a mode, 2ddc88 passes a
    /// null setup locator. The Dive Boat CameraEntitySettings+94 is negative. 4f6be8..4f6d20 reads the
    /// previous composed packet at 10714c74, not the spawn marker or the
    /// player facing. A new controller must not substitute a host view.
    pub(crate) fn ordinary_initial_orbit(&self, previous: glam::Quat) -> Option<glam::Vec3> {
        use glam::Vec3;
        if self.entity_word(0x94).map(f32::from_bits)? >= 0. || !previous.is_normalized() {
            return None;
        }
        let backward = -(previous * Vec3::Z);
        Self::setup_horizontal_orbit(backward)
    }

    fn setup_horizontal_orbit(axis: glam::Vec3) -> Option<glam::Vec3> {
        use glam::Vec3;
        let horizontal = Vec3::new(axis.x, 0., axis.z);
        let length2 = horizontal.length_squared();
        // 4f6324 masks Y; 4f6450/4f646c only use +Z for a degenerate
        // horizontal basis within the native 10000940 threshold.
        if !length2.is_finite() { return None; }
        Some(if length2 > f32::from_bits(0x0da2_4260) {
            horizontal / length2.sqrt()
        } else { Vec3::Z })
    }

    /// Cold OldPlayer mode 0 uses the actual continue Transform's position:
    /// 2dc95c -> 2ddc00 -> +78, r6 = controller+0x28. Setup subtracts the
    /// independently produced Focusable point at 4f6284..4f62a8, then
    /// calculates the authored orbit eye and the separate root+1.4 sweep.
    pub(crate) fn cold_basis(&self, continue_eye: glam::Vec3, root: glam::Vec3,
        focus: glam::Vec3) -> Option<(glam::Vec3, f32, FollowSweep)> {
        use glam::Vec3;
        if ![continue_eye, root, focus].into_iter().all(glam::Vec3::is_finite) { return None; }
        let explicit = continue_eye - focus;
        let length2 = explicit.length_squared();
        if !length2.is_finite() { return None; }
        // 4f62d4 first normalizes the entire locator delta. Reapply the
        // native horizontal guard only after its Y has been masked.
        let axis = if length2 > 0. { explicit / length2.sqrt() } else { Vec3::ZERO };
        let direction = Self::setup_horizontal_orbit(axis)?;
        let curve = f32::from_bits(self.entity_word(0x80)?);
        if !(0. ..=1.).contains(&curve) { return None; }
        let raw_eye = self.focus_offset(focus, direction, curve, 1.)?;
        // 4f6520/4f6558. The raw root goes into the near endpoint, even
        // when the ordinary anchor has been displaced by the floor spring.
        let query = FollowSweep::from_pair(root + Vec3::Y * 1.4, raw_eye, false)?;
        Some((direction, curve, query))
    }

    /// Stock vertical branch 4f8d70..4f8d94 / 4f52c8. The authored curve
    /// moves a target distance; stick Y is not a direct pitch angle or t
    /// increment. Native stops on dt*0.5 error or after ten curve samples.
    pub(crate) fn ordinary_vertical_curve(&self, initial: f32, shaped_y: f32,
        multiplier: f32, dt: f32) -> Option<f32> {
        if ![initial, shaped_y, multiplier, dt].into_iter().all(f32::is_finite)
            || !(0. ..=1.).contains(&initial) || shaped_y.abs() > 1.
            || multiplier < 0. || dt < 0. { return None; }
        if shaped_y.abs() <= 0.3 { return Some(initial); }
        let distance = (f32::from_bits(self.follow_word(0x6c)?) * dt) * (shaped_y * multiplier);
        if !distance.is_finite() { return None; }
        let source = self.focus_curve(initial)?;
        let mut t = initial;
        let mut step = dt * 20.;
        let mut displacement = 0.;
        for _ in 0..10 {
            let advance = distance.abs() > displacement;
            let direction: f32 = if advance == (distance < 0.) { 1. } else { -1. };
            t = direction.mul_add(step, t).clamp(0., 1.);
            displacement = self.focus_curve(t)?.distance(source);
            step = (t - initial).abs() * 0.5;
            if (displacement - distance.abs()).abs() < dt * 0.5 { break; }
        }
        Some(t)
    }

    // 4f1228 is independent of the 2-D curve used for the eye.
    // It initializes and drives the extra spring on the second target.
    pub(crate) fn focus_height(&self, weight: f32) -> Option<f32> {
        let field = |offset: usize| f32::from_bits(self.entity[(offset - 0x40) / 4]);
        let middle = field(0x68);
        let result = if weight < 0.5 {
            let first = field(0x50);
            weight.mul_add(2. * (middle - first), first)
        } else {
            (weight - 0.5).mul_add(2. * (field(0x7c) - middle), middle)
        };
        result.is_finite().then_some(result)
    }

    /// 4f1d28 adds the independent height without rotating it into the
    /// supplied local follow direction; only its world X and Z contribute.
    pub(crate) fn focus_offset(&self, base: glam::Vec3, horizontal: glam::Vec3,
        weight: f32, scale: f32) -> Option<glam::Vec3> {
        let sample = self.focus_curve(weight)?;
        let relative = glam::Vec3::new(horizontal.x * sample.x, sample.y, horizontal.z * sample.x);
        let position = relative.mul_add(glam::Vec3::splat(scale), base);
        position.is_finite().then_some(position)
    }


    // 4f2798 builds two cubics with a joined endpoint. Each tangent's
    // first component is cosine (75ca60 selector 1), not sine. Original
    // 4f3558 samples one half selected by the full-range blend weight.
    pub(crate) fn focus_curve(&self, blend: f32) -> Option<glam::Vec2> {
        use glam::Vec2;
        if !blend.is_finite() { return None; }
        let setting = |offset| f32::from_bits(self.entity[(offset - 0x40) / 4]);
        let pair = |offset| Vec2::new(setting(offset), setting(offset + 4));
        let tangent = |offset: usize, scale| {
            let (sin, cos) = (setting(offset) * f32::from_bits(0x3c8e_fa35)).sin_cos();
            Vec2::new(cos, sin) * setting(scale)
        };
        let mid = pair(0x54);
        let (a, b, c, d, t) = if blend <= 0.5 {
            let low = pair(0x40);
            (low, low + tangent(0x48, 0x4c), mid - tangent(0x5c, 0x60), mid, blend * 2.)
        } else {
            let high = pair(0x6c);
            (mid, mid + tangent(0x5c, 0x64), high - tangent(0x74, 0x78), high,
                (blend - 0.5) * 2.)
        };
        let s = 1. - t;
        let ss = s * s;
        let tt = t * t;
        // Native SIMD stages multiply the inner controls by 3 before
        // the two scalar basis factors and fuse only the final sums.
        let edge = a.mul_add(Vec2::splat(s * ss), ((b * 3.) * t) * ss);
        let mid = ((c * 3.) * tt).mul_add(Vec2::splat(s), edge);
        let sample = d.mul_add(Vec2::splat(t * tt), mid);
        sample.is_finite().then_some(sample)
    }

}

/// One stock Follow2 sweep packet. In 4f49a0 -> 4f3fc0 the
/// start advances by a radius along the focus-to-eye axis. The returned
/// corrected center is projected back onto the whole unshortened axis.
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) struct FollowSweep {
    focus: glam::Vec3,
    full_delta: glam::Vec3,
    pub(crate) start: glam::Vec3,
    pub(crate) delta: glam::Vec3,
    pub(crate) radius: f32,
}

#[allow(dead_code)]
impl FollowSweep {
    pub(crate) const CATEGORIES: u32 = 0x2316;
    pub(crate) const POLICY: u32 = 0x2000;

    pub(crate) fn from_pair(focus: glam::Vec3, eye: glam::Vec3, near: bool) -> Option<Self> {
        let full_delta = eye - focus;
        let length2 = full_delta.length_squared();
        if !focus.is_finite() || !eye.is_finite() || !length2.is_finite() { return None; }
        let radius = if near { 0.2 } else { 0.35 };
        let along = if length2 > f32::from_bits(0x0da2_4260) {
            full_delta / length2.sqrt()
        } else { glam::Vec3::ZERO };
        let start = along.mul_add(glam::Vec3::splat(radius), focus);
        Some(Self { focus, full_delta, start, delta: eye - start, radius })
    }

    pub(crate) fn correct(self, hit_center: Option<glam::Vec3>) -> Option<glam::Vec3> {
        let length2 = self.full_delta.length_squared();
        let factor = if let Some(hit) = hit_center {
            if !hit.is_finite() { return None; }
            let fraction = (hit - self.focus).dot(self.full_delta) / length2;
            if (0. ..=f32::from_bits(0x3f7f_be77)).contains(&fraction) {
                fraction
            } else { 1. }
        } else { 1. };
        Some(self.full_delta.mul_add(glam::Vec3::splat(factor), self.focus))
    }
}

#[cfg(test)]
#[test]
fn uc1_follow2_sweep_keeps_short_probe_and_full_fraction_distinct() {
    use glam::Vec3;
    let focus = Vec3::new(1., 2., 3.);
    let eye = focus + Vec3::X * 4.;
    let probe = FollowSweep::from_pair(focus, eye, false).unwrap();
    assert_eq!(probe.radius, 0.35);
    assert!(probe.start.abs_diff_eq(focus + Vec3::X * 0.35, 1e-6));
    assert!(probe.delta.abs_diff_eq(Vec3::X * 3.65, 1e-6));
    // The original reducer projects onto the full segment, discarding Y.
    let center = focus + Vec3::new(1.2, 0.3, 0.);
    assert_eq!(probe.correct(Some(center)), Some(focus + Vec3::X * 1.2));
    assert_eq!(probe.correct(None), Some(eye));
    assert_eq!(probe.correct(Some(focus - Vec3::X)), Some(eye));
    assert_eq!(probe.correct(Some(eye - Vec3::X * 0.001)), Some(eye));
}

/// Stock Follow2 right-stick preparation. Ordinary camera option axis
/// flips are resolved by 4fdc60 and 4fdf38 (not Zoom's separate options).
/// 4f8b84..4f8c84 applies its second asymmetric cross-axis dead zone.
#[allow(dead_code)]
pub(crate) fn follow_stick(raw: glam::Vec2, invert_x: bool, invert_y: bool) -> Option<glam::Vec2> {
    use glam::Vec2;
    if !raw.is_finite() || raw.abs().max_element() > 1. { return None; }
    let x = if invert_x { -raw.x } else { raw.x };
    let y = if invert_y { -raw.y } else { raw.y };
    let adjusted = ((x.abs() - 0.3) * f32::from_bits(0x4055_5555)).clamp(0., 1.) * 0.3;
    let y = ((y.abs() - adjusted) / (1. - adjusted)).clamp(0., 1.).copysign(y);
    let cross = |axis: f32, other: f32| {
        let w = (2. * other).clamp(0., 1.);
        let cutoff = (1. - w).mul_add(0.2, 0.5 * w);
        ((axis.abs() - cutoff) / (1. - cutoff)).clamp(0., 1.).copysign(axis)
    };
    let x = cross(x, y);
    Some(Vec2::new(x, cross(y, x)))
}

#[cfg(test)]
#[test]
fn uc1_follow2_stick_uses_both_native_deadzone_stages() {
    use glam::Vec2;
    assert_eq!(follow_stick(Vec2::new(0.19, -0.199), false, false), Some(Vec2::ZERO));
    let a = follow_stick(Vec2::new(0.5, 0.5), false, false).unwrap();
    let b = follow_stick(Vec2::new(0.5, 0.5), true, true).unwrap();
    assert!(a.abs_diff_eq(Vec2::new(0.13043478, 0.13403615), 2e-6));
    assert!(b.abs_diff_eq(Vec2::new(-0.375, -0.21875), 2e-6));
    assert_eq!(follow_stick(Vec2::ONE, false, false), Some(Vec2::ONE));
    assert!(follow_stick(Vec2::new(1.1, 0.), false, false).is_none());
}

/// 4f925c..4f94f8 after the orientation owner has admitted its horizontal
/// right-stick branch. The native clamp is at +/-0.7 *after* stick shaping,
/// and the stored +1250 angular rate is distinct from the +1370 multiplier.
/// This kernel deliberately does not select or synthesize those owner fields.
#[allow(dead_code)]
pub(crate) fn follow_horizontal_orbit(direction: glam::Vec3, shaped_x: f32,
    angular_rate: f32, multiplier: f32, dt: f32) -> Option<glam::Vec3> {
    use glam::Quat;
    if !direction.is_finite() || direction.y != 0. ||
        ![shaped_x, angular_rate, multiplier, dt].into_iter().all(f32::is_finite) ||
        !(shaped_x.abs() > 0.3 && shaped_x.abs() <= 1.) || angular_rate < 0. || multiplier < 0. || dt < 0. {
        return None;
    }
    let t = ((shaped_x + 0.7) * f32::from_bits(0x3f36_db6e)).clamp(0., 1.);
    let signed = t + (t - 1.);
    let half_angle = ((angular_rate * dt) * multiplier) *
        (signed * f32::from_bits(0xbc0e_fa35));
    if !half_angle.is_finite() { return None; }
    // Original uses 4-lane sin/cos reduction and a normalized Y quaternion.
    // Rust's trig backend differs in low bits; do not use a degree/yaw proxy.
    Some(Quat::from_rotation_y(half_angle + half_angle) * direction)
}

#[cfg(test)]
#[test]
fn uc1_follow2_horizontal_orbit_uses_postshape_clamp_and_native_sign() {
    use glam::Vec3;
    let from = Vec3::Z;
    let right = follow_horizontal_orbit(from, 0.7, 80., 1., 0.05).unwrap();
    assert!(right.abs_diff_eq(Vec3::new(-0.06975647, 0., 0.9975641), 2e-6));
    assert_eq!(follow_horizontal_orbit(from, 1., 80., 1., 0.05), Some(right));
    let left = follow_horizontal_orbit(from, -0.7, 80., 1., 0.05).unwrap();
    assert!(left.abs_diff_eq(right * Vec3::new(-1., 1., 1.), 2e-6));
    assert!(follow_horizontal_orbit(from, 0.1, 80., 1., 0.05).is_none());
}

/// The controller's ordinary manual route before +bc. An absent stick
/// admission is not an instruction to freeze the native auto-follow state.
#[derive(Clone, Copy)]
#[allow(dead_code)]
pub(crate) struct FollowManualOrbit {
    pub(crate) direction: glam::Vec3,
    pub(crate) curve: f32,
    pub(crate) angular_rate: f32,
}

#[allow(dead_code)]
impl FollowManualOrbit {
    pub(crate) fn cold(setup: &FollowSetup, direction: glam::Vec3, curve: f32) -> Option<Self> {
        let rate = f32::from_bits(setup.follow_word(0x58)?);
        (rate.is_finite() && rate >= 0. && (0. ..=1.).contains(&curve))
            .then_some(Self { direction, curve, angular_rate: rate })
    }

    /// With zero projected root motion and no held right stick,
    /// 4f8f48 resets angular rate and 4f9120 damps the idle yaw-offset
    /// spring. The ordinary stationary camera's orbit is not reset.
    pub(crate) fn stationary(self, setup: &FollowSetup, shaped: glam::Vec2,
        multipliers: [f32; 2], dt: f32) -> Option<Self> {
        if shaped == glam::Vec2::ZERO {
            return Self::cold(setup, self.direction, self.curve);
        }
        self.manual(setup, shaped, multipliers, dt)
    }

    /// Under physical right input 4f9188..4f9254 returns one. The
    /// +bc caller writes this byte at stack +0x77; 4fc42c then takes
    /// the central correction, not the idle clearance-history branch.
    /// The default Setup path sets both +1370/+1374 to 1 separately.
    pub(crate) fn manual(self, setup: &FollowSetup, shaped: glam::Vec2,
        multipliers: [f32; 2], dt: f32) -> Option<Self> {
        if !shaped.is_finite() || shaped.abs().max_element() > 1.
            || shaped == glam::Vec2::ZERO || !dt.is_finite() || dt < 0. { return None; }
        let mut next = self;
        let x = shaped.x.abs();
        if x > 0.9 {
            let fast = f32::from_bits(setup.follow_word(0x5c)?);
            let base = f32::from_bits(setup.follow_word(0x58)?);
            let time = f32::from_bits(setup.follow_word(0x60)?);
            if ![fast, base, time].into_iter().all(f32::is_finite) || fast < base || time <= 0. {
                return None;
            }
            // 4f8fd4..4f9034 only accelerates after the 0.9 lane;
            // the requested yaw at this same frame uses the new rate.
            let per_tick = ((fast - base) / time) * dt;
            next.angular_rate += (fast - self.angular_rate).clamp(-per_tick, per_tick);
        }
        if x > 0.3 {
            next.direction = follow_horizontal_orbit(self.direction, shaped.x,
                next.angular_rate, multipliers[0], dt)?;
        }
        if shaped.y.abs() > 0.3 {
            next.curve = setup.ordinary_vertical_curve(self.curve, shaped.y, multipliers[1], dt)?;
        }
        Some(next)
    }
}

/// Two independently produced inputs to ordinary Follow2. GameObject
/// +4 stays the live root. Focusable +2c is explicitly written by Drake's
/// 2b95d0..2b9c54 producer: he sets manual focus and disables automatic
/// palette joint slot 2 (2c0a34 and 2c12fc/aae28), unlike ordinary NPCs.
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) struct FollowFocusable {
    x: FollowSpring,
    z: FollowSpring,
    floor: FollowSpring,
}

#[allow(dead_code)]
impl FollowFocusable {
    pub(crate) const FLOOR_RADIUS: f32 = 0.2;
    pub(crate) const FLOOR_DELTA: glam::Vec3 = glam::Vec3::new(0., -1.5, 0.);

    pub(crate) fn floor_start(root: glam::Vec3) -> glam::Vec3 {
        let y = (root.y + 0.5) + Self::FLOOR_RADIUS;
        glam::Vec3::new(root.x, y, root.z)
    }

    /// Native 301500 returns the current probe, unlike the sequel's
    /// prior-frame player focus. A missing native hit is a negative
    /// fraction and fsel maps it to zero before the floor reduction.
    pub(crate) fn sample(previous: Option<Self>, root: glam::Vec3, hit: Option<f32>, dt: f32)
        -> Option<(Self, glam::Vec3)> {
        if !root.is_finite() || !dt.is_finite() || dt < 0. { return None; }
        let fraction = hit.unwrap_or(0.);
        if !(0. ..=1.).contains(&fraction) { return None; }
        // 2b97b4/2b97b8 selects the absolute floor Y (or root Y above
        // the hit), before the independent omega-5 damping. Do not
        // damp a root-relative difference and then add the new root Y.
        let floor = fraction.mul_add(-1.5, root.y + 0.5).min(root.y);
        let zero = |position| FollowSpring { position, velocity: 0. };
        let previous = previous.unwrap_or_else(|| Self {
            x: zero(root.x), z: zero(root.z), floor: zero(floor),
        });
        let state = Self {
            x: previous.x.advance(root.x, 20., dt)?,
            z: previous.z.advance(root.z, 20., dt)?,
            floor: previous.floor.advance(floor, 5., dt)?,
        };
        let camera_focus = glam::Vec3::new(state.x.position,
            state.floor.position + 1.3, state.z.position);
        camera_focus.is_finite().then_some((state, camera_focus))
    }
}

#[cfg(test)]
#[test]
fn uc1_follow2_manual_focus_reads_current_floor_and_keeps_separate_root() {
    use glam::Vec3;
    let root = Vec3::new(1., 2., 3.);
    let (_, missed) = FollowFocusable::sample(None, root, None, 1. / 60.).unwrap();
    let (owner, hit) = FollowFocusable::sample(None, root, Some(0.5), 1. / 60.).unwrap();
    assert!(FollowFocusable::floor_start(root).abs_diff_eq(Vec3::new(1., 2.7, 3.), 2e-6));
    assert!(missed.abs_diff_eq(Vec3::new(1., 3.3, 3.), 2e-6));
    assert!(hit.abs_diff_eq(Vec3::new(1., 3.05, 3.), 2e-6));
    let moved = root + Vec3::new(1., 0.5, 0.);
    let (_, focus) = FollowFocusable::sample(Some(owner), moved, None, 0.05).unwrap();
    assert!((focus.x - 1.2633517).abs() < 2e-6);
    assert!((focus.y - 3.0696732).abs() < 2e-6);
    assert!(FollowFocusable::sample(None, root, Some(1.5), 0.05).is_none());
}

/// 4f5068 chooses a native eye spring rate from target spacing.
#[allow(dead_code)]
fn follow_eye_omega(spacing: f32, long_range: f32) -> f32 {
    if spacing > 2.5 {
        let w = ((spacing - 2.5) * f32::from_bits(0x3f2a_aaab)).clamp(0., 1.);
        (1. - w).mul_add(35., w * long_range)
    } else {
        let w = (spacing * 0.4).clamp(0., 1.);
        (1. - w).mul_add(50., w * 35.)
    }
}

/// Last common framing step, before the look transform and modifiers
/// (4f85a8..4f86f8). The same world Y adjustment moves both points.
#[allow(dead_code)]
fn follow_frame_height(eye: glam::Vec3, target: glam::Vec3, reference_y: f32)
    -> Option<(glam::Vec3, glam::Vec3)> {
    use glam::Vec3;
    let offset = target - eye;
    let distance = offset.length();
    if !eye.is_finite() || !target.is_finite() || !distance.is_finite() || !reference_y.is_finite() {
        return None;
    }
    let direction_y = if distance > 0. { offset.y / distance } else { 0. };
    let vertical_direction = (2. * direction_y).clamp(0., 1.);
    let proximity = ((distance - 4.) * -0.25).clamp(0., 1.);
    let y_shift = (reference_y + f32::from_bits(0x3ff3_3333) - target.y).mul_add(proximity, vertical_direction * 0.3);
    let delta = Vec3::Y * y_shift;
    Some((eye + delta, target + delta))
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) struct FollowPlacement {
    pub(crate) eye: [FollowSpring; 3],
    pub(crate) height: FollowSpring,
    pub(crate) alternate_weight: FollowSpring,
}

#[allow(dead_code)]
impl FollowPlacement {
    /// 4f6620..4f6678 keeps the corrected eye as both initial candidate
    /// and spring value, the Setup height independent and alternate mix = 1.
    pub(crate) fn cold_start(setup: &FollowSetup, initial_curve: f32, eye: glam::Vec3)
        -> Option<Self> {
        let axis = |position| FollowSpring { position, velocity: 0. };
        eye.is_finite().then_some(Self {
            eye: eye.to_array().map(axis),
            height: axis(setup.focus_height(initial_curve)?),
            alternate_weight: axis(1.),
        })
    }

    /// The three geometrically independent 4f7830 samples:
    /// +a8 raw root, +b8 independent Focusable, +bc corrected world eye.
    /// 4f7ea0 creates the preliminary eye; 4fc4c0 updates +11c0;
    /// 4f81c4 and 4f82b0 then apply the measured collision distance
    /// separately. Taking the preliminary sample would skip both.
    pub(crate) fn ordinary_from_obstruction(self, root: glam::Vec3,
        focus: glam::Vec3, height: FollowSpring, corrected_eye: glam::Vec3,
        long_rate: f32, dt: f32, previous: glam::Quat) -> Option<(Self, FixedPacket)> {
        use glam::Vec3;
        if ![root, focus, corrected_eye].into_iter().all(Vec3::is_finite) { return None; }
        let alternate_weight = self.alternate_weight.advance(0., 10., dt)?;
        // 4f5068 reads the current +1280 actor root minus the corrected
        // +11c0 goal. +11e0 (the damped eye) is separately retained.
        let omega = follow_eye_omega(root.distance(corrected_eye), long_rate);
        let [x,y,z] = self.eye;
        let eye = [x.advance(corrected_eye.x, omega, dt)?,
            y.advance(corrected_eye.y, omega, dt)?, z.advance(corrected_eye.z, omega, dt)?];
        let eye_position = Vec3::from_array(eye.map(|axis| axis.position));
        let target = (eye_position - corrected_eye).mul_add(
            Vec3::splat(alternate_weight.position), focus + Vec3::Y * height.position);
        let (position, look_at) = follow_frame_height(eye_position, target, root.y)?;
        Some((Self { eye, height, alternate_weight }, follow_pose(position, look_at, previous)?))
    }

    /// Supply the read/pass inputs to 4fc110. At 4fc268 the target's
    /// smoothed height is removed before calculating the authored eye;
    /// it remains part of the query's separate look position.
    pub(crate) fn ordinary_query(self, setup: &FollowSetup, focus: glam::Vec3,
        direction: glam::Vec3, curve: f32, scale: f32, dt: f32)
        -> Option<FollowPlacementQuery> {
        let omega = setup.follow_word(0x74).map(f32::from_bits)?;
        let height = self.height.advance(setup.focus_height(curve)?, omega, dt)?;
        let focus_delta = glam::Vec3::Y * height.position;
        Some(FollowPlacementQuery {
            height,
            target: focus + focus_delta,
            preliminary_eye: setup.focus_offset(focus, direction, curve, scale)?,
            full_eye: setup.focus_offset(focus, direction, curve, 1.)?,
        })
    }
}

/// Vec3 lanes preserved across +bc and the 4f80b4..4f82b0 writeback.
#[allow(dead_code)]
pub(crate) struct FollowPlacementQuery {
    pub(crate) height: FollowSpring,
    pub(crate) target: glam::Vec3,
    pub(crate) preliminary_eye: glam::Vec3,
    pub(crate) full_eye: glam::Vec3,
}

#[allow(dead_code)]
impl FollowPlacementQuery {
    pub(crate) fn spring_goal(&self, collision_eye: glam::Vec3) -> Option<glam::Vec3> {
        use glam::Vec3;
        if !collision_eye.is_finite() { return None; }
        // 4f8134: read length of the resolved +11c0 and the target.
        // 4f81c4: remove height from +11c0 for the tiny-distance
        // predicate only; it is not the ordinary final eye.
        let distance = collision_eye.distance(self.target);
        let tiny = (collision_eye - Vec3::Y * self.height.position).distance(self.target) < 0.1;
        // 4f8220 normalizes the full scale direction, separate from
        // the possibly clipped or alternate result made by 4fc110.
        let offset = self.target - self.full_eye;
        let along = if offset.length_squared() > f32::from_bits(0x0da2_4260) {
            offset.normalize()
        } else {
            Vec3::Y
        };
        let distance = if tiny { 0.1 } else { distance };
        let corrected = along.mul_add(Vec3::splat(-distance), self.target);
        corrected.is_finite().then_some(corrected)
    }
}

#[cfg(test)]
#[test]
fn uc1_follow2_uses_collision_length_and_full_scale_direction_independently() {
    use glam::Vec3;
    let query = FollowPlacementQuery { height: FollowSpring { position: 0., velocity: 0. },
        target: Vec3::Y * 2., preliminary_eye: Vec3::new(0., 2., 4.),
        full_eye: Vec3::new(0., 2., 5.) };
    assert_eq!(query.spring_goal(Vec3::new(1., 2., 0.)), Some(Vec3::new(0., 2., 1.)));
    assert_eq!(query.spring_goal(query.target), Some(Vec3::new(0., 2., 0.1)));
}

#[cfg(test)]
#[test]
fn uc1_follow2_maintained_eye_uses_current_corrected_goal() {
    use glam::{Quat, Vec3};
    let spring = |position| FollowSpring { position, velocity: 0. };
    let root = Vec3::new(0.2, 0.65, 10.08);
    let focus = root + Vec3::Y * 1.3;
    let start = FollowPlacement { eye: [spring(-3.), spring(2.7), spring(12.)],
        height: spring(0.), alternate_weight: spring(1.) };
    let goal = Vec3::new(-2.75, 2.6, 11.75);
    let clipped = Vec3::new(-1.25, 2.6, 10.95);
    let native = |state: FollowPlacement, goal| state.ordinary_from_obstruction(
        root, focus, spring(0.), goal, 20., 1. / 60., Quat::IDENTITY).unwrap();
    let (mut clear, first_clear) = native(start, goal);
    let (mut blocked, first_blocked) = native(start, clipped);
    assert_ne!(first_clear.position, first_blocked.position);
    assert!(blocked.eye[0].position > clear.eye[0].position);
    for _ in 0..89 {
        clear = native(clear, goal).0;
        blocked = native(blocked, clipped).0;
    }
    assert!((clear.eye[0].position - goal.x).abs() < 2e-5);
    assert!((blocked.eye[0].position - clipped.x).abs() < 2e-5);
    assert!(blocked.alternate_weight.position < 2e-5);
}

#[cfg(test)]
#[test]
fn uc1_follow2_common_framing_preserves_look_delta() {
    use glam::Vec3;
    assert_eq!(follow_eye_omega(0., 10.), 50.);
    assert_eq!(follow_eye_omega(2.5, 10.), 35.);
    assert_eq!(follow_eye_omega(5., 10.), 10.);
    let eye = Vec3::ZERO;
    let target = Vec3::Z * 2.;
    let (shifted_eye, shifted_target) = follow_frame_height(eye, target, 0.).unwrap();
    assert_eq!((shifted_eye, shifted_target), (eye + Vec3::Y * 0.95, target + Vec3::Y * 0.95));
    let (shifted_eye, shifted_target) = follow_frame_height(eye, Vec3::Y * 4., 0.).unwrap();
    assert_eq!((shifted_eye, shifted_target), (Vec3::Y * 0.3, Vec3::Y * 4.3));
}

/// The pose-only return from 4f6d28, before the 50ebc0 camera-modifier
/// list. This does not calculate or publish a selected camera request.
#[allow(dead_code)]
pub(crate) fn follow_pose(eye: glam::Vec3, target: glam::Vec3, previous: glam::Quat)
    -> Option<FixedPacket>
{
    use glam::{Mat3, Quat, Vec3};
    if !eye.is_finite() || !target.is_finite() { return None; }
    let delta = target - eye;
    let length2 = delta.length_squared();
    if !length2.is_finite() { return None; }
    let forward = if length2 > f32::from_bits(0x0da2_4260) {
        delta / length2.sqrt()
    } else {
        if !previous.is_normalized() { return None; }
        previous * Vec3::Z
    };
    let orientation = if forward.y.abs() >= f32::from_bits(0x3f7f_be77) {
        // 6b3940 explicitly emits identity for near-parallel axes.
        Quat::IDENTITY
    } else {
        let right = Vec3::Y.cross(forward).normalize();
        let up = forward.cross(right);
        Quat::from_mat3(&Mat3::from_cols(right, up, forward)).normalize()
    };
    // CameraParams initialization 4fe4c0 loads the native 75 at 100b03f8.
    Some(FixedPacket { position: eye.to_array(), rotation: orientation.to_array(), fov: 75. })
}

#[cfg(test)]
#[test]
fn uc1_follow2_pose_uses_previous_lens_only_on_degenerate_delta() {
    use glam::{Quat, Vec3};
    let p = Vec3::new(3., 2., 1.);
    let prev = Quat::from_rotation_y(-0.6);
    let toward = Vec3::new(-1., 0.3, 1.);
    let pose = follow_pose(p, p + toward, prev).unwrap();
    assert_eq!((pose.position, pose.fov), (p.to_array(), 75.));
    assert!((Quat::from_array(pose.rotation) * Vec3::Z)
        .abs_diff_eq(toward.normalize(), 2e-6));
    let pose = follow_pose(p, p, prev).unwrap();
    assert!((Quat::from_array(pose.rotation) * Vec3::Z)
        .abs_diff_eq(prev * Vec3::Z, 2e-6));
    let pose = follow_pose(p, p + Vec3::Y, prev).unwrap();
    assert_eq!(pose.rotation, Quat::IDENTITY.to_array());
    assert!(follow_pose(p, p, Quat::from_xyzw(0., 0., 0., 0.)).is_none());
}

/// Position and derivative stay paired in both stock scalar damping sites
/// (4f7efc..4f7f40 focus height and 4f83b4..4f8404 offset weight).
/// The call sites supply the native omega directly, not a duration.
#[derive(Clone, Copy)]
pub(crate) struct FollowSpring {
    pub(crate) position: f32,
    pub(crate) velocity: f32,
}

impl FollowSpring {
    #[allow(dead_code)]
    pub(crate) fn advance(self, target: f32, omega: f32, dt: f32) -> Option<Self> {
        let position = self.position;
        let velocity = self.velocity;
        if ![position, velocity, target, omega, dt].into_iter().all(f32::is_finite)
            || omega < 0. || dt < 0. { return None; }
        let x = omega * dt;
        let xx = x * x;
        let scale = 1. / (x * xx).mul_add(f32::from_bits(0x3e70_a3d7),
            xx.mul_add(f32::from_bits(0x3ef5_c28f), x) + 1.);
        let error = position - target;
        let delta = dt * omega.mul_add(error, velocity);
        let velocity = scale * (-omega).mul_add(delta, velocity);
        let position = scale.mul_add(error + delta, target);
        (position.is_finite() && velocity.is_finite()).then_some(Self { position, velocity })
    }
}

#[cfg(test)]
#[test]
fn uc1_follow2_spring_preserves_velocity_and_uses_native_omega() {
    let initial = FollowSpring { position: 2., velocity: 0. };
    let first = initial.advance(3., 10., 0.1).unwrap();
    assert!((first.position - 2.2633517).abs() < 2e-6);
    assert!((first.velocity - 3.6832414).abs() < 2e-6);
    let second = first.advance(3., 10., 0.1).unwrap();
    assert!((second.position - 2.593012).abs() < 2e-6);
    assert!((second.velocity - 2.713253).abs() < 2e-6);
    assert!(initial.advance(3., 10., -0.1).is_none());
}


impl FixedPacket {
    /// Retail 0x4ecfd0 recognizes the spawner float "fov" and
    /// 0x4ed170 writes that override to the fixed packet's +0x18. The
    /// rescue markers author a 35-degree lens, not the default 75.
    pub(crate) fn from_stock_rescue(request: Request, marker: &crate::scene::SpawnerRecord) -> Option<Self> {
        if !matches!(marker.name.as_str(), "cam_igc_plane-1" | "cam_igc_plane-3") { return None; }
        Self::from_stock_fov_marker(request,marker)
    }

    /// The Amazon entrance director requests this unparented camera from
    /// temple-0a-ingame.pak +0x2c38. Unlike the empty waterfall marker,
    /// its original property table explicitly supplies a 75° angle.
    pub(crate) fn from_stock_amazon_intro(request: Request, marker: &crate::scene::SpawnerRecord) -> Option<Self> {
        (marker.name=="camera-amazon-intro-igc-1" && request.priority==7
            && request.seconds==0. && !request.fallback).then_some(())?;
        Self::from_stock_fov_marker(request,marker).filter(|packet|packet.fov==75.)
    }

    fn from_stock_fov_marker(request: Request, marker: &crate::scene::SpawnerRecord) -> Option<Self> {
        use crate::{dc::sid, ss::Property};
        if request.mode != sid("fixed") || request.spawner != sid(&marker.name)
            || marker.parent.is_some() || !spawner(marker.process_type, marker.art_group.as_deref())
        {
            return None;
        }
        let [(key, Property::Float(fov))] = marker.properties.as_slice() else { return None; };
        if *key != sid("fov") || !fov.is_finite() || *fov <= 0. || *fov >= 180.
            || !glam::Vec3::from_array(marker.position).is_finite()
            || !glam::Quat::from_array(marker.rotation).is_normalized()
        {
            return None;
        }
        Some(Self { position: marker.position, rotation: marker.rotation, fov: *fov })
    }

    /// The two original upper-brazier cut cameras use the ordinary
    /// fixed class and explicit 75-degree lenses. The compiled native
    /// lambdas also carry immediate priority 0 and 2.5 seconds at
    /// priority 2; these encoded operands are not in the literal pool.
    pub(crate) fn from_stock_temple_braziers(request:Request,marker:&crate::scene::SpawnerRecord)->Option<Self>{
        let args=match marker.name.as_str() {
            "cam-brazier-2"=>(0.,0),
            "cam-brazier-3"=>(2.5,2),
            _=>return None,
        };
        if (request.seconds,request.priority)!=args || request.fallback{return None}
        Self::from_stock_fov_marker(request,marker).filter(|packet|packet.fov==75.)
    }

    pub(crate) fn from_stock_amazon_crumble(request:Request,marker:&crate::scene::SpawnerRecord)->Option<Self>{
        (marker.name==crate::uc1_amazon_intro::CRUMBLE_CAMERA_NAME && request.priority==15
            && request.seconds==2. && !request.fallback).then_some(())?;
        Self::from_stock_fov_marker(request,marker).filter(|packet|packet.fov==75.)
    }

    pub(crate) fn from_stock_amazon_jump_edge(request:Request,marker:&crate::scene::SpawnerRecord,fov:f32)->Option<Self>{
        use crate::dc::sid;
        if marker.name!="cam_temple0b_jumpedge-1" || request.spawner!=sid(&marker.name)
            || request.mode!=sid("fixed") || request.priority!=10 || request.seconds!=3. || request.fallback
            || marker.parent.is_some() || !spawner(marker.process_type,marker.art_group.as_deref())
            || !marker.properties.is_empty() || !(0. ..180.).contains(&fov) || fov<=0.
        {return None;}
        let position=glam::Vec3::from_array(marker.position);
        let rotation=glam::Quat::from_array(marker.rotation);
        (position.is_finite() && rotation.is_normalized()).then_some(Self{position:marker.position,rotation:marker.rotation,fov})
    }

    pub(crate) fn from_stock_waterfall(request: Request, marker: &crate::scene::SpawnerRecord, fov: f32) -> Option<Self> {
        use crate::dc::sid;
        if request.mode != sid("fixed") || request.spawner != sid(&marker.name)
            || marker.name != "cam_junglea1_waterfall-4" || marker.parent.is_some()
            || !spawner(marker.process_type, marker.art_group.as_deref())
            || !marker.properties.is_empty() || !(0. ..180.).contains(&fov) || fov <= 0.
        {
            return None;
        }
        let position = glam::Vec3::from_array(marker.position);
        let rotation = glam::Quat::from_array(marker.rotation);
        if !position.is_finite() || !rotation.is_normalized() {
            return None;
        }
        // 0x4ecdc0 locates this unparented spawner and snapshots its frame.
        Some(Self { position: marker.position, rotation: marker.rotation, fov })
    }
}

/// Native stack supplies a 300 Hz elapsed count (0x509540..0x50959c),
/// remaps it by a sine interval and evaluates the mode-zero cubic
/// (0x509684; table 0x1018df04 initialized by 0x5d53c..0x5d5c0).
/// This is the scalar weight, not the camera stack's lifetime manager.
pub(crate) fn fixed_weight(elapsed_ticks: i64, duration_ticks: i64) -> f32 {
    if duration_ticks <= 0 || elapsed_ticks >= duration_ticks { return 1.; }
    if elapsed_ticks <= 0 { return 0.; }
    let p = elapsed_ticks as f32 / duration_ticks as f32;
    let a = f32::from_bits(0x3e49_0fdc);
    let b = f32::from_bits(0x3faf_ede0);
    let s = ((a * (1. - p) + b * p).sin() - a.sin()) / (b.sin() - a.sin());
    s * s * (3. - 2. * s)
}

impl FixedPacket {
    /// 0x4fe2d0 -> 0x6b2c18 encodes yaw/pitch/roll, physical translation
    /// and the raw FOV in CameraParams. For the fixed entry branch
    /// 0x4fefc0 blends each stored angle on its short arc (not a slerp).
    pub(crate) fn blend(self, target: Self, t: f32) -> Self {
        use glam::{EulerRot, Quat, Vec3};
        if t <= 0. { return self; }
        if t >= 1. { return target; }
        let (yaw_a, pitch_a, roll_a) = Quat::from_array(self.rotation).to_euler(EulerRot::YXZ);
        let (yaw_b, pitch_b, roll_b) = Quat::from_array(target.rotation).to_euler(EulerRot::YXZ);
        let tau = std::f32::consts::TAU;
        let pi = std::f32::consts::PI;
        let angle = |a: f32, b: f32| {
            let delta = b - a;
            let delta = if delta > pi { delta - tau } else if delta < -pi { delta + tau } else { delta };
            a + delta * t
        };
        Self {
            position: Vec3::from(self.position).lerp(target.position.into(), t).to_array(),
            rotation: Quat::from_euler(EulerRot::YXZ,
                angle(yaw_a, yaw_b), angle(pitch_a, pitch_b), angle(roll_a, roll_b)).to_array(),
            fov: self.fov + (target.fov - self.fov) * t,
        }
    }
}

/// Implement the stock fixed request as one layer above the live lower
/// view; the lower controller continues to run (stack recursion 0x50350c).
/// This does not implement the unsupported non-fixed UC1 controller classes.
#[derive(Default)]
pub(crate) struct FixedWindow {
    layer: Option<FixedLayer>,
    detached_release: Vec<(u64, i64)>,
}

#[derive(Clone, Copy)]
struct FixedLayer {
    fixed: FixedPacket,
    receipt: u64,
    start: i64,
    length: i64,
    from: f32,
    toward: f32,
}

impl FixedLayer {
    fn weight(self, tick: i64) -> f32 {
        let w = fixed_weight(tick.saturating_sub(self.start), self.length);
        self.from + (self.toward - self.from) * w
    }
}

impl FixedWindow {
    fn ticks(time: f64) -> i64 { (time * 300.).round() as i64 }

    pub(crate) fn update(&mut self, now: f64, old: Option<Ownership>, new: Option<Ownership>, command: Command) -> Option<u64> {
        if old == new && command != Command::DisableAll { return None; }
        if command == Command::DisableAll {
            return self.layer.take().map(|layer| layer.receipt);
        }
        let start = Self::ticks(now);
        let duration = |seconds: f32| (seconds * 300.) as i64;
        match (old.and_then(|o| o.fixed), new.and_then(|o| o.fixed), command) {
            (_, Some(fixed), _) => {
                let from = self.layer.filter(|layer| layer.fixed == fixed).map_or(0., |layer| layer.weight(start));
                let selected = new.expect("fixed packet requires its owned request");
                let length = duration(selected.request.seconds);
                let prior = self.layer.replace(FixedLayer { fixed, receipt: selected.receipt, start, length, from, toward: 1. });
                if let Some(old) = prior.filter(|layer| layer.toward == 0.) {
                    self.detached_release.push((old.receipt, old.start.saturating_add(old.length)));
                }
            }
            (Some(fixed), None, Command::Disable { seconds, .. }) => {
                let from = self.layer.filter(|layer| layer.fixed == fixed).map_or(0., |layer| layer.weight(start));
                let receipt = old.expect("fixed packet requires its owned request").receipt;
                self.layer = Some(FixedLayer { fixed, receipt, start, length: duration(seconds), from, toward: 0. });
            }
            (Some(fixed), None, Command::FadeOut { spawner, seconds })
                if spawner == crate::uc1_amazon_intro::CAMERA =>
            {
                // Retail 18df58 -> 2c652c -> camera manager vtbl+0x30
                // (2dba98). It retires the selected request then activates
                // the lower controller with seconds*300 ticks (2dbbb4).
                // Keep the outgoing fixed packet while that blend runs.
                let from=self.layer.filter(|layer|layer.fixed==fixed).map_or(0.,|layer|layer.weight(start));
                let receipt=old.expect("fixed packet requires its owned request").receipt;
                self.layer=Some(FixedLayer { fixed, receipt, start, length:duration(seconds), from, toward:0. });
            }
            _ => self.layer = None,
        }
        None
    }

    /// A finished outgoing rendered controller invalidates its weak
    /// pointer (0x509330 -> StopCamera); stale request nodes are then
    /// reclaimed by the next enable's weak check (0x2dbf28..0x2dbf70).
    pub(crate) fn finish_releases(&mut self, now: f64, mut finish: impl FnMut(u64)) {
        let now = Self::ticks(now);
        if let Some(layer) = self.layer
            && layer.toward == 0. && now.saturating_sub(layer.start) >= layer.length
        {
            self.layer = None;
            finish(layer.receipt);
        }
        self.detached_release.retain(|&(receipt, end)| {
            if now >= end { finish(receipt); false } else { true }
        });
    }

    pub(crate) fn active(&self) -> bool { self.layer.is_some() }

    pub(crate) fn sample(&self, now: f64, lower: FixedPacket) -> FixedPacket {
        self.layer.map_or(lower, |layer| lower.blend(layer.fixed, layer.weight(Self::ticks(now))))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    pub spawner: u32,
    pub mode: u32,
    pub seconds: f32,
    pub priority: i32,
    pub fallback: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Enable(Request),
    Disable { spawner: u32, seconds: f32 },
    FadeOut { spawner: u32, seconds: f32 },
    DisableAll,
    Abandon { spawner: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ownership {
    pub request: Request,
    pub revision: u64,
    pub fixed: Option<FixedPacket>,
    receipt: u64,
    retired: bool,
}

#[derive(Default)]
pub(crate) struct Requests(Vec<Ownership>, u64);

impl Requests {
    pub(crate) fn selected(&self) -> Option<Ownership> {
        self.0.iter().copied().find(|e| !e.retired)
    }

    /// The rescue transaction acquires two named requests and must
    /// not release a previously published request belonging to another caller.
    pub(crate) fn can_allocate_pair(&self, names: [u32; 2]) -> bool {
        self.0.len() <= 18 && !self.0.iter().any(|entry|
            !entry.retired && names.contains(&entry.request.spawner))
    }

    pub(crate) fn live_fixed(&self, name: u32) -> Option<Ownership> {
        self.0.iter().find(|entry| !entry.retired && entry.request.spawner == name
            && entry.fixed.is_some()).copied()
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    /// Invalidate registrations from replaced/unloaded level spawners.
    /// Separately, the native 0x2dbeec admission checks each instantiated
    /// controller's weak reference. Only the implemented fixed controller
    /// can report its own retirement receipt. A disable flag itself is not
    /// proof that its former controller no longer exists.
    pub(crate) fn prune(&mut self, mut is_current: impl FnMut(u32, u64) -> bool) {
        self.0.retain(|e| is_current(e.request.spawner, e.revision));
    }

    pub(crate) fn complete_fixed(&mut self, receipt: u64) {
        self.0.retain(|e| !(e.receipt == receipt && e.retired && e.fixed.is_some()));
    }

    pub(crate) fn enable(&mut self, request: Request, revision: u64, fixed: Option<FixedPacket>) -> bool {
        if self.0.len() >= 20 {
            return false;
        }
        self.1 += 1;
        let receipt = self.1;
        let at = self
            .0
            .partition_point(|e| e.request.priority > request.priority);
        self.0.insert(
            at,
            Ownership {
                request,
                revision,
                fixed,
                receipt,
                retired: false,
            },
        );
        true
    }

    /// 0x2db7f8..0x2db810 marks all live nodes without freeing them.
    pub(crate) fn retire_all(&mut self) {
        for owner in &mut self.0 {
            owner.retired = true;
        }
    }

    /// A disable/fade request scans tail-to-head through live nodes.
    /// Abandon scans head-to-tail including already marked nodes
    /// (0x2db8d0..0x2db940); another live entry for the same spawner
    /// must not be accidentally retired on a repeated abandon.
    pub(crate) fn abandon(&mut self, spawner: u32, revision: u64) -> bool {
        let Some(e) = self
            .0
            .iter_mut()
            .find(|e| e.request.spawner == spawner && e.revision == revision)
        else {
            return false;
        };
        e.retired = true;
        true
    }

    pub(crate) fn retire(&mut self, spawner: u32, revision: u64) -> bool {
        let Some(e) = self
            .0
            .iter_mut()
            .rev()
            .find(|e| !e.retired && e.request.spawner == spawner && e.revision == revision)
        else {
            return false;
        };
        e.retired = true;
        true
    }
}

#[cfg(test)]
#[test]
fn uc1_camera_list_orders_signed_priorities_and_revokes_only_current_spawner() {
    let mut requests = Requests::default();
    let make = |spawner, priority| Request {
        spawner,
        mode: 7,
        seconds: 0.5,
        priority,
        fallback: false,
    };
    assert!(requests.enable(make(1, -1), 1, None));
    assert!(requests.enable(make(2, 10), 2, None));
    assert!(requests.enable(make(3, 10), 3, None));
    assert_eq!(requests.selected().unwrap().request.spawner, 3);
    assert!(!requests.retire(3, 4));
    assert!(requests.retire(1, 1));
    assert_eq!(requests.selected().unwrap().request.spawner, 3);
    assert!(requests.retire(3, 3));
    assert_eq!(requests.selected().unwrap().request.spawner, 2);
    assert!(requests.enable(make(2, -2), 5, None));
    requests.prune(|id, rev| id == 2 && rev == 5);
    assert_eq!(requests.selected().unwrap().revision, 5);
    for id in 10..29 {
        assert!(requests.enable(make(id, 0), id as u64, None));
    }
    assert!(!requests.enable(make(29, 0), 29, None));
    requests.clear();
    assert!(requests.selected().is_none());
}

#[cfg(test)]
#[test]
fn uc1_camera_abandon_and_disable_use_different_duplicate_order() {
    let mut requests = Requests::default();
    let request = |priority| Request {
        spawner: 1,
        mode: 7,
        seconds: 0.5,
        priority,
        fallback: false,
    };
    for priority in [2, 7, 4] {
        assert!(requests.enable(request(priority), 9, None));
    }
    assert!(requests.abandon(1, 9));
    assert_eq!(requests.selected().unwrap().request.priority, 4);
    assert!(requests.abandon(1, 9));
    assert_eq!(requests.selected().unwrap().request.priority, 4);
    assert!(requests.retire(1, 9)); // removes priority 2, not 4
    assert_eq!(requests.selected().unwrap().request.priority, 4);
    assert!(requests.retire(1, 9));
    assert!(requests.selected().is_none());
    assert!(requests.abandon(1, 9));
    assert!(!requests.retire(1, 9));
    assert!(!requests.abandon(1, 10));
}

#[cfg(test)]
#[test]
fn uc1_amazon_fade_keeps_the_real_outgoing_fixed_packet_until_native_expiry() {
    let request=Request {spawner:crate::uc1_amazon_intro::CAMERA,mode:crate::dc::sid("fixed"),
        seconds:0., priority:7, fallback:false};
    let original=FixedPacket {position:[60.49228,2.441934,125.4899],
        rotation:[0.,0.,0.,1.], fov:75.};
    let lower=FixedPacket {position:[58.,2.,126.],rotation:[0.,0.,0.,1.],fov:70.};
    let mut requests=Requests::default();
    let mut window=FixedWindow::default();
    assert!(requests.enable(request,1,Some(original)));
    let owned=requests.selected().unwrap();
    window.update(0.,None,Some(owned),Command::Enable(request));
    assert_eq!(window.sample(0.,lower),original);
    assert!(requests.retire(request.spawner,1));
    window.update(2.,Some(owned),requests.selected(),Command::FadeOut{spawner:request.spawner,seconds:3.});
    assert_eq!(requests.selected(),None);
    assert_eq!(window.sample(2.,lower),original);
    assert_eq!(window.sample(3.5,lower),lower.blend(original,1.-fixed_weight(450,900)));
    window.finish_releases(4.99,|_| panic!("retired before the 900-tick deadline"));
    assert!(window.active());
    let mut expired=false;
    window.finish_releases(5.,|receipt| {requests.complete_fixed(receipt); expired=true;});
    assert!(expired && !window.active());
    assert_eq!(window.sample(5.,lower),lower);
}

#[cfg(test)]
#[test]
fn uc1_fixed_camera_weight_and_short_arc_follow_native_cpu_math() {
    use glam::{EulerRot, Quat, Vec3};
    let packet = |pos, yaw: f32, pitch: f32, roll: f32, fov| FixedPacket { position: pos,
        rotation: Quat::from_euler(EulerRot::YXZ, yaw.to_radians(), pitch.to_radians(), roll.to_radians()).to_array(),
        fov };
    let a = packet([0.; 3], 170., 10., -30., 90.);
    let b = packet([10., -4., 2.], -170., 50., 40., 75.);
    assert_eq!(fixed_weight(-1, 900), 0.);
    assert_eq!(fixed_weight(0, 900), 0.);
    assert_eq!(fixed_weight(900, 900), 1.);
    assert_eq!(fixed_weight(901, 900), 1.);
    assert_eq!(fixed_weight(0, 0), 1.);
    let t = fixed_weight(450, 900);
    assert!((t - 0.7205316).abs() < 1e-5, "{t}");
    assert_eq!(a.blend(b, 0.), a);
    assert_eq!(a.blend(b, 1.), b);
    let half = a.blend(b, 0.5);
    assert_eq!(half.position, [5., -2., 1.]);
    assert_eq!(half.fov, 82.5);
    let reference = Quat::from_euler(EulerRot::YXZ, 180f32.to_radians(), 30f32.to_radians(), 5f32.to_radians());
    assert!((Quat::from_array(half.rotation) * Vec3::Z).distance(reference * Vec3::Z) < 1e-5);
    assert!((Quat::from_array(half.rotation) * Vec3::Y).distance(reference * Vec3::Y) < 1e-5);
}
