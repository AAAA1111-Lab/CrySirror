// SPDX-License-Identifier: MPL-2.0
//! The original UC1 Aiming3 tuning profiles, independently of the older
//! PlayerAim and PopAiming2 layouts stored in the same DC module.
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};

pub(crate) const MODULE: &str = "player-aim-settings";
const EXPORT: u32 = sid("*aiming3-settings*");
const EXPORT_TYPE: u32 = 0xb967_f321;
const DEFAULT_EXPORT: u32 = sid("*default-aiming3-settings*");
const SELECTOR_TYPE: u32 = 0xc4ab_6121;
const CLASS: u32 = 0x78a5_d6bc;
const RECORD_SIZE: usize = 0xc8;

// Offsets read by UpdateAiming3Settings 2cf198..2cf3e0. Keep them
// separate from header pointers and padding, with no guessed field labels.
const FLOATS: [usize; 34] = [
    0x0c, 0x10, 0x14, 0x18, 0x20, 0x24, 0x28, 0x2c, 0x30, 0x34, 0x38, 0x3c, 0x44, 0x48, 0x4c, 0x50,
    0x58, 0x5c, 0x60, 0x64, 0x68, 0x6c, 0x70, 0x78, 0x90, 0x94, 0x98, 0xa0, 0xa4, 0xac, 0xb0, 0xb4,
    0xbc, 0xc0,
];
const FLAGS: [usize; 13] = [
    0x1c, 0x40, 0x54, 0x74, 0x8c, 0x8d, 0x9c, 0x9d, 0xa8, 0xb8, 0xc4, 0xc5, 0xc6,
];
const SCALED: [usize; 6] = [0x0c, 0x10, 0x60, 0x64, 0x94, 0x98];

/// The retail Controls provider passes 10 and endpoint values 0/.5/1
/// (646150–646198). 63a600 writes the resulting slider value to 10616850,
/// which feeds the original Aiming3 update at 2e41f4.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sensitivity(u8);

impl Default for Sensitivity {
    fn default() -> Self {
        Self(5)
    }
}

impl Sensitivity {
    pub(crate) fn step(self) -> u8 {
        self.0
    }
    pub(crate) fn value(self) -> f32 {
        let slider = f32::from(self.0) / 10.;
        // At settings 0/.5/1 the retail piecewise provider simplifies to
        // the normalized detent, with these original two rounding paths.
        if slider < 0.5 {
            (2. * slider) * 0.5
        } else {
            (1. - 2. * (slider - 0.5)).mul_add(0.5, 2. * (slider - 0.5))
        }
    }
    pub(crate) fn shift(&mut self, delta: i8) -> bool {
        let next = self.0.saturating_add_signed(delta).min(10);
        let changed = self.0 != next;
        self.0 = next;
        changed
    }
}

#[test]
fn uc1_retail_controls_sensitivity_retains_eleven_non_wrapping_detents() {
    let mut setting = Sensitivity::default();
    assert_eq!((setting.step(), setting.value()), (5, 0.5));
    for tick in (0..5).rev() {
        assert!(setting.shift(-1));
        assert_eq!(
            (setting.step(), setting.value()),
            (tick, f32::from(tick) / 10.)
        );
    }
    assert!(!setting.shift(-1));
    for tick in 1..=10 {
        assert!(setting.shift(1));
        assert_eq!(
            (setting.step(), setting.value()),
            (tick, f32::from(tick) / 10.)
        );
    }
    assert!(!setting.shift(1));
}

#[derive(Debug)]
pub(crate) struct Profile {
    pub(crate) id: u32,
    pub(crate) name: String,
    record: [u8; RECORD_SIZE],
}

impl Profile {
    fn f32(&self, at: usize) -> f32 {
        f32::from_be_bytes(
            self.record[at..at + 4]
                .try_into()
                .expect("native float field"),
        )
    }

    /// Exactly the scalar computations in 2cf198..2cf20c, 2cf280..2cf290
    /// and 2cf30c..2cf324. The low endpoint is one fused multiply-add,
    /// and the high product is rounded before becoming its third operand.
    /// This does not apply camera motion or infer the player's aiming state.
    pub(crate) fn sensitivity_values(&self, sensitivity: f32) -> Option<(f32, [f32; 6])> {
        if !(0. ..=1.).contains(&sensitivity) {
            return None;
        }
        let remainder = 1. - sensitivity;
        let blend = remainder.mul_add(self.f32(0x14), sensitivity * self.f32(0x18));
        Some((blend, SCALED.map(|at| remainder * self.f32(at))))
    }

    /// The separate native call immediately after applying the settings
    /// takes these two values unscaled (2e4204..2e4210).
    pub(crate) fn post_update_pair(&self) -> [f32; 2] {
        [self.f32(0xbc), self.f32(0xc0)]
    }
}

pub(crate) struct Catalog {
    default: u32,
    profiles: Vec<Profile>,
}

impl Catalog {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let mut dc = Dc::default();
        let module = dc.load(sid(MODULE), bytes)?.clone();
        ensure!(dc.uc1, "not UC1 Aiming3 data");
        let lookup = |id| {
            module
                .entries
                .iter()
                .find_map(|&(key, value)| (key == id).then_some(value))
        };
        let default = lookup(DEFAULT_EXPORT).context("missing UC1 Aiming3 default selector")?;
        ensure!(
            dc.mem.type_of(default)? == SELECTOR_TYPE,
            "unexpected UC1 Aiming3 selector type"
        );
        let mut current = lookup(EXPORT).context("missing UC1 Aiming3 profile list")?;
        ensure!(
            dc.mem.type_of(current)? == EXPORT_TYPE,
            "unexpected UC1 Aiming3 list type"
        );
        let mut profiles: Vec<Profile> = Vec::new();
        while current != 0 {
            ensure!(
                profiles.len() < 64,
                "UC1 Aiming3 profile list cycle or unsupported length"
            );
            let tag = current
                .checked_sub(4)
                .context("UC1 Aiming3 class address")?;
            ensure!(
                dc.mem.u32(tag)? == CLASS,
                "unexpected UC1 Aiming3 profile class"
            );
            let source = dc.mem.bytes(current, RECORD_SIZE)?;
            let name_at = dc.mem.u32(current)?;
            let id = dc.mem.u32(current + 4)?;
            let name = dc.mem.cstr(name_at)?;
            ensure!(
                !name.is_empty() && name.len() < 128 && sid(&name) == id,
                "mismatched UC1 Aiming3 profile key"
            );
            ensure!(
                !profiles.iter().any(|p| p.id == id),
                "duplicate UC1 Aiming3 profile"
            );
            for at in FLAGS {
                ensure!(source[at] <= 1, "invalid UC1 Aiming3 flag at +{at:#x}");
            }
            let mut record: [u8; RECORD_SIZE] = source.try_into()?;
            // Only authored values belong in the owned record. The first
            // three words are the relocated name pointer, ID and next link.
            record[..12].fill(0);
            let profile = Profile { id, name, record };
            ensure!(
                FLOATS.iter().all(|&at| profile.f32(at).is_finite()),
                "nonfinite UC1 Aiming3 profile scalar"
            );
            profiles.push(profile);
            current = dc.mem.u32(current + 8)?;
        }
        ensure!(
            profiles.iter().any(|p| p.id == default),
            "unresolved UC1 Aiming3 default"
        );
        Ok(Self { default, profiles })
    }

    pub(crate) fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    /// 2e4038..2e40b0 searches the list by ID at +4, and
    /// 2e43b0..2e441c retries with the exported default if unresolved.
    pub(crate) fn select(&self, id: Option<u32>) -> &Profile {
        let exact = |key| self.profiles.iter().find(|p| p.id == key);
        id.and_then(exact)
            .unwrap_or_else(|| exact(self.default).expect("validated UC1 default"))
    }
}

#[test]
#[ignore = "uses the installed original UC1 player aim settings"]
fn uc1_retail_aim3_profiles_and_sensitivity_match_the_original_consumer() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let data = std::fs::read(root.join("dc1/player-aim-settings.bin"))?;
    let catalog = Catalog::read(&data)?;
    assert_eq!(
        catalog
            .profiles()
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["default", "jetski", "sniper", "example"]
    );
    let base = catalog.select(None);
    assert_eq!(base.id, 0xf19e_22dc);
    assert_eq!(catalog.select(Some(sid("no-such-profile"))).id, base.id);
    assert_eq!(catalog.select(Some(sid("sniper"))).id, 0x8471_3f65);
    assert_eq!(base.post_update_pair(), [48., 60.]);
    assert_eq!(
        base.sensitivity_values(0.),
        Some((0.6, [45., 30., 22.5, 15., 75., 50.]))
    );
    assert_eq!(
        base.sensitivity_values(0.5),
        Some((1., [22.5, 15., 11.25, 7.5, 37.5, 25.]))
    );
    assert_eq!(base.sensitivity_values(1.), Some((1.4, [0.; 6])));
    assert_eq!(base.ordinary_angular_rates(0.5), Some([45., 30.]));
    assert_eq!(base.ordinary_angular_rates(1.), Some([63., 42.]));
    for invalid in [f32::NAN, f32::INFINITY, -0.01, 1.01] {
        assert!(base.sensitivity_values(invalid).is_none());
    }
    let mut invalid_default = data.clone();
    // The first Aiming3 profile starts at 0x300 in this exact stock module.
    // The profile key is guarded against diverging from its string.
    invalid_default[0x304..0x308].copy_from_slice(&0_u32.to_be_bytes());
    assert!(Catalog::read(&invalid_default).is_err());
    let mut invalid_link = data;
    invalid_link[0x308..0x30c].copy_from_slice(&0x300_u32.to_be_bytes());
    assert!(Catalog::read(&invalid_link).is_err());
    Ok(())
}

/// Mutable 2d0718 axis history of one Aiming3 controller owner. It is
/// separate from the later camera vector and player animation projection.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StockAxisHistory {
    /// +3192/+3200 and +3208/+3212 from the 2cfbc0 crossover pass.
    counters: [u64; 2],
    previous_deadzone: [f32; 2],
    /// +3184/+3188 and +3228/+3232 from the single implicit spring step.
    velocity: [f32; 2],
    damped: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StockAxisSample {
    pub(crate) shaped: [f32; 2],
    pub(crate) magnitude_before_cross_suppression: f32,
    pub(crate) damped: [f32; 2],
    pub(crate) damped_magnitude: f32,
}

impl StockAxisHistory {
    /// Ordinary original shaped-stick pass. This owns no camera angles;
    /// the caller still needs the original look/clamp and assist receiver
    /// paths. The crossover threshold is the original initialized common
    /// input value at 10182820+24, not a copy of the profile dead zones.
    pub(crate) fn advance(
        &mut self,
        profile: &Profile,
        raw: [f32; 2],
        invert: [bool; 2],
        dt: f32,
    ) -> Option<StockAxisSample> {
        if !raw.into_iter().all(|a|(-1. ..=1.).contains(&a))
            || !dt.is_finite() || dt<=0.
            // +1c enables a different two-breakpoint X response pass.
            // Do not reason from the retail default for another profile.
            || profile.record[0x1c]!=0
        {
            return None;
        }
        const CROSSOVER_THRESHOLD: f32 = f32::from_bits(0x3400_0000);
        let mut next = *self;
        let mut shaped = [
            if invert[0] { raw[0] } else { -raw[0] },
            if invert[1] { -raw[1] } else { raw[1] },
        ];
        if profile.record[0xc5] != 0 {
            let dead = [profile.f32(0x38), profile.f32(0x3c)];
            if !dead.into_iter().all(|d| (0. ..1.).contains(&d)) {
                return None;
            }
            for i in 0..2 {
                let current = shaped[i];
                let previous = next.previous_deadzone[i];
                let below =
                    previous.abs() < CROSSOVER_THRESHOLD || current.abs() < CROSSOVER_THRESHOLD;
                let sign = |value: f32| {
                    if value == 0. {
                        0
                    } else if value < 0. {
                        -1
                    } else {
                        1
                    }
                };
                next.counters[i] = if below || sign(previous) == sign(current) {
                    (next.counters[i] + 1).min(16)
                } else {
                    0
                };
                // 2cfc64/2cfd98 zero the first admitted-frame and
                // direction-reversal samples before applying cc978.
                let value = if next.counters[i] <= 1 { 0. } else { current };
                shaped[i] = value * (value.abs().clamp(dead[i], 1.) - dead[i]) / (1. - dead[i]);
                next.previous_deadzone[i] = shaped[i];
            }
        }
        let raw_magnitude = (shaped[0].mul_add(shaped[0], shaped[1] * shaped[1])).sqrt();
        if profile.record[0x40] != 0 {
            if shaped[0].abs() > profile.f32(0x44) && shaped[1].abs() < profile.f32(0x48) {
                shaped[1] = 0.;
            }
            if shaped[1].abs() > 0.75 && shaped[0].abs() < profile.f32(0x4c) {
                shaped[0] = 0.;
            }
        }
        const SPRING_RATE: f32 = 60.;
        let phase = dt * SPRING_RATE;
        let reciprocal = 1. / {
            let quadratic = phase * phase;
            (phase * quadratic).mul_add(
                f32::from_bits(0x3e70_a3d7),
                quadratic.mul_add(f32::from_bits(0x3ef5_c28f), phase) + 1.,
            )
        };
        for (axis, target) in shaped.into_iter().enumerate() {
            let displacement = next.damped[axis] - target;
            let offset = dt * displacement.mul_add(SPRING_RATE, next.velocity[axis]);
            next.velocity[axis] = (-offset).mul_add(SPRING_RATE, next.velocity[axis]) * reciprocal;
            next.damped[axis] = (displacement + offset).mul_add(reciprocal, target);
        }
        let damped_magnitude =
            (next.damped[0].mul_add(next.damped[0], next.damped[1] * next.damped[1])).sqrt();
        if !next
            .velocity
            .into_iter()
            .chain(next.damped)
            .chain([damped_magnitude])
            .all(f32::is_finite)
        {
            return None;
        }
        *self = next;
        Some(StockAxisSample {
            shaped,
            magnitude_before_cross_suppression: raw_magnitude,
            damped: next.damped,
            damped_magnitude,
        })
    }
}

#[test]
#[ignore = "uses the installed original UC1 Aiming3 configuration"]
fn uc1_retail_aim3_stock_axis_filter_passes_owner_history_across_turn_reversals() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let bank = Catalog::read(&std::fs::read(root.join("dc1/player-aim-settings.bin"))?)?;
    let profile = bank.select(None);
    assert_eq!(
        [
            profile.record[0x1c],
            profile.record[0x40],
            profile.record[0xc5]
        ],
        [0, 1, 1]
    );
    assert_eq!(
        [0x38, 0x3c, 0x44, 0x48, 0x4c].map(|f| profile.f32(f)),
        [0.2, 0.3, 0.5, 0.25, 0.25]
    );
    let mut axes = StockAxisHistory::default();
    assert_eq!(
        axes.advance(profile, [1., 0.], [false; 2], 0.016)
            .unwrap()
            .shaped,
        [0.; 2]
    );
    let left = axes.advance(profile, [1., 0.], [false; 2], 0.016).unwrap();
    assert_eq!(left.shaped, [-1., 0.]);
    assert!((-0.5..-0.2).contains(&left.damped[0]));
    assert_eq!(
        axes.advance(profile, [-1., 0.], [false; 2], 0.016)
            .unwrap()
            .shaped,
        [0.; 2]
    );
    assert_eq!(
        axes.advance(profile, [-1., 0.], [false; 2], 0.016)
            .unwrap()
            .shaped,
        [0.; 2]
    );
    assert_eq!(
        axes.advance(profile, [-1., 0.], [false; 2], 0.016)
            .unwrap()
            .shaped,
        [1., 0.]
    );
    assert_eq!(
        axes.advance(profile, [-1., 0.4], [false; 2], 0.016)
            .unwrap()
            .shaped,
        [1., 0.]
    );
    let sample = axes
        .advance(profile, [-1., 0.4], [false; 2], 0.016)
        .unwrap();
    assert_eq!(sample.shaped, [1., 0.]);
    assert!(sample.magnitude_before_cross_suppression > 1.);
    assert!(
        axes.advance(profile, [0., 0.], [false; 2], 0.016)
            .unwrap()
            .damped_magnitude
            > 0.
    );
    let before = axes;
    assert!(
        axes.advance(profile, [1.1, 0.], [false; 2], 0.016)
            .is_none()
    );
    assert_eq!(axes.previous_deadzone, before.previous_deadzone);
    let mut inverted = StockAxisHistory::default();
    inverted
        .advance(profile, [1., 1.], [true; 2], 0.016)
        .unwrap();
    let inverted = inverted
        .advance(profile, [1., 1.], [true; 2], 0.016)
        .unwrap();
    assert_eq!(inverted.shaped, [1., -1.]);
    Ok(())
}

impl Profile {
    /// Live unassisted rate words at 100a8e88 and 100a8e90. These aren't
    /// the earlier diagnostic remainder products.
    pub(crate) fn ordinary_angular_rates(&self, sensitivity: f32) -> Option<[f32; 2]> {
        let (blend, _) = self.sensitivity_values(sensitivity)?;
        let rates = [blend * self.f32(0x0c), blend * self.f32(0x10)];
        rates
            .into_iter()
            .all(|rate| rate.is_finite() && rate >= 0.)
            .then_some(rates)
    }
}

/// The directional portion of 2d12b0..2d17a4 before its two limit passes.
/// Camera right is column +400 of the live view context 105120f0 (the
/// separate-camera path constructs it with 15e678 instead). The second
/// rotation is world-up yaw. Neither the damped axis pair at +3228 nor
/// the unowned Follow2 controller drives this calculation.
pub(crate) fn ordinary_turn_candidate(
    current: glam::Vec3,
    camera_right: glam::Vec3,
    degrees_per_second: [f32; 2],
    relative_pitch_degrees: f32,
    seconds: f32,
) -> Option<glam::Vec3> {
    use glam::Quat;
    if !degrees_per_second
        .into_iter()
        .chain([relative_pitch_degrees, seconds])
        .all(f32::is_finite)
        || seconds <= 0.
    {
        return None;
    }
    let current = current.try_normalize()?;
    let right = camera_right.try_normalize()?;
    const DEG_TO_RAD: f32 = f32::from_bits(0x3c8e_fa35);
    let yaw = seconds * (degrees_per_second[0] * DEG_TO_RAD);
    let pitch = seconds.mul_add(degrees_per_second[1], -relative_pitch_degrees) * DEG_TO_RAD;
    if !yaw.is_finite() || !pitch.is_finite() {
        return None;
    }
    (Quat::from_rotation_y(yaw) * (Quat::from_axis_angle(right, pitch) * current)).try_normalize()
}

/// Initial (world vertical) inclusive band at 2cf588. This function
/// classifies the next pass, it doesn't replace clamped input with a new
/// direction or ignore the subsequent reference-cone limit.
pub(crate) fn primary_pitch_limit(
    old_direction: glam::Vec3,
    proposed: glam::Vec3,
    below_degrees: f32,
    above_degrees: f32,
) -> Option<bool> {
    if !old_direction.is_finite()
        || !proposed.is_finite()
        || !(0. ..=90.).contains(&below_degrees)
        || !(0. ..=90.).contains(&above_degrees)
    {
        return None;
    }
    let polar = |y: f32| y.clamp(-1., 1.).acos() * f32::from_bits(0x4265_2ee1);
    let before = polar(old_direction.y);
    let after = polar(proposed.y);
    let low = 90. - above_degrees;
    let high = 90. + below_degrees;
    // Both the carried and proposed direction must be in-range for
    // the branch that passes through without pitch recomposition.
    Some((low..=high).contains(&before) && (low..=high).contains(&after))
}

#[cfg(test)]
#[test]
fn uc1_ordinary_angular_math_matches_retail_directed_ppc_vectors() {
    use glam::Vec3;
    let check = |dir, right, yaw, pitch, expected: Vec3| {
        let v = ordinary_turn_candidate(dir, right, [yaw, pitch], 0., 0.016).unwrap();
        assert!(
            v.abs_diff_eq(expected, 1e-6),
            "got {v:?}, expected {expected:?}"
        );
    };
    check(
        Vec3::Z,
        Vec3::X,
        45.,
        30.,
        Vec3::new(0.012565601, -0.008377484, 0.99988598),
    );
    check(
        Vec3::X,
        -Vec3::Z,
        45.,
        30.,
        Vec3::new(0.99988598, -0.008377484, -0.012565601),
    );
    let diagonal = (Vec3::X + Vec3::Z).normalize();
    check(
        diagonal,
        Vec3::new(1., 0., -1.),
        45.,
        30.,
        Vec3::new(0.71591133, -0.008377484, 0.69814092),
    );
    assert!(ordinary_turn_candidate(Vec3::Z, Vec3::ZERO, [45., 30.], 0., 0.016).is_none());
    assert_eq!(primary_pitch_limit(Vec3::Z, Vec3::Y, 40., 40.), Some(false));
    assert_eq!(primary_pitch_limit(Vec3::Z, Vec3::Z, 40., 40.), Some(true));
}
