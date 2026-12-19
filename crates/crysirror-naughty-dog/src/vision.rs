// SPDX-License-Identifier: MPL-2.0
//! Retail AI's two visibility volumes. Their outputs are broadphase candidates,
//! not line of sight, new knowledge, an automatic turn or an attack.
//! 2512E0 selects ai.bin settings+12; 251490 selects overridden/default rows.
//! 252B80 builds the 608-byte job; 1E1E08 is its retail CPU fallback.
use crate::dc::Dc;
use anyhow::{Result, ensure};
use glam::Vec3;
use std::collections::HashMap;

pub(crate) const DEFAULT: u32 = 0xf19e_22dc;
const CONTACT_RADIUS: f32 = 0.4; // AECB00 -> contact.w at 252B80

#[derive(Clone, Copy, Debug)]
pub(crate) struct Cone {
    h: (f32, f32),
    v: (f32, f32),
    range_squared: f32,
}
impl Cone {
    fn from_angles(v: f32, h: f32, range: f32) -> Self {
        Self {
            h: (0.5 * h.to_radians()).sin_cos(),
            v: (0.5 * v.to_radians()).sin_cos(),
            range_squared: range * range,
        }
    }
    fn contains(&self, p: Vec3) -> bool {
        // The original first transforms the contact into the sensor's frame.
        // Its range check uses the centre, not range+contact radius. The four
        // axis planes compare signed distance to the contact sphere radius.
        let d2 = p.length_squared();
        d2 <= self.range_squared && (d2 < CONTACT_RADIUS * CONTACT_RADIUS ||
            (p.x.abs() * self.h.1 - p.z * self.h.0 <= CONTACT_RADIUS &&
             p.y.abs() * self.v.1 - p.z * self.v.0 <= CONTACT_RADIUS))
    }

    /// The later "VisionSphereCheck" has cylindrical vertical support,
    /// not the old UC2 four independent planes. Central/range screening
    /// still uses the sphere centre. Exact BCAS25009 body at SPU 0x128.
    fn uc3_contains(&self, p: Vec3) -> bool {
        let d2=p.length_squared();
        d2 <= self.range_squared && (d2 < CONTACT_RADIUS * CONTACT_RADIUS ||
            (p.z > 0. && p.x.abs() * self.h.1 - p.z * self.h.0 <= CONTACT_RADIUS
                && p.y.abs() * self.v.1
                    - (p.x*p.x + p.z*p.z).sqrt() * self.v.0 <= CONTACT_RADIUS))
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Profile([Cone; 2]);
impl Profile {
    fn from_row(row: [f32; 8]) -> Self {
        Self([Cone::from_angles(row[0], row[1], row[2]), Cone::from_angles(row[4], row[5], row[6])])
    }
    pub(crate) fn candidates(&self, local: Vec3) -> (bool, bool) {
        let inner = self.0[0].contains(local);
        (inner, inner || self.0[1].contains(local))
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Catalog(HashMap<u32, [Option<Profile>; 3]>);
impl Catalog {
    pub(crate) fn load(dc: &Dc, settings: u32) -> Result<Self> {
        let map = dc.mem.u32(settings + 12)?;
        ensure!(dc.mem.type_of(map)? == 0x1609_4dd2, "invalid vision settings map");
        let (n, entries) = (dc.mem.u32(map)?, dc.mem.u32(map + 4)?);
        ensure!(n <= 4096, "invalid vision group count");
        let mut catalog = Self::default();
        for i in 0..n {
            let (key, group) = (dc.mem.u32(entries+8*i)?, dc.mem.u32(entries+8*i+4)?);
            ensure!(dc.mem.type_of(group)? == 0xf04a_9a86, "invalid vision group");
            let mut profiles = [None; 3];
            for (j, profile) in profiles.iter_mut().enumerate() {
                let p = dc.mem.u32(group + 4*j as u32)?;
                if p == 0 {continue}
                ensure!(dc.mem.type_of(p)? == 0xc081_3049, "invalid vision profile");
                let mut row = [0.; 8];
                for (k, value) in row.iter_mut().enumerate() { *value = dc.mem.f32(p+4*k as u32)?; }
                *profile = Some(Profile::from_row(row));
            }
            catalog.0.insert(key, profiles);
        }
        Ok(catalog)
    }
    pub(crate) fn select(&self, class: u32, over: Option<u32>, knowledge: u32) -> Option<&Profile> {
        let slot = match knowledge {1=>1, 3|4=>2, _=>0};
        over.and_then(|key|self.0.get(&key)).and_then(|g|g[slot].as_ref()).or_else(||
            self.0.get(&class).or_else(||self.0.get(&DEFAULT)).and_then(|g|g[slot].as_ref()))
    }
}
/// Cleared against the same animated, collision-tested target. A
/// broadphase sphere candidate cannot itself advance the contact meter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Reached { None, Outer, Inner }

/// One exact BCAS25009 default row and the authored angular broadphase.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Uc3DefaultVision { pub(crate) row: [f32;8], pub(crate) profile: Profile }

impl Uc3DefaultVision {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        use anyhow::Context;
        use crate::dc::sid;
        let mut dc = Dc::default();
        let ai = dc.load(sid("ai"),bytes)?.clone();
        ensure!(dc.uc3 && !dc.uc1, "BCAS25009 default vision layout");
        let (_, root) = ai.entries.iter().find(|r|r.0==sid("*ai-global-info*")).copied()
            .context("UC3 vision global info")?;
        let m=&dc.mem;
        // 16D530 reads the split UC3 map at +16 (UC2 map is +12).
        // Retail EuroThug vslot +358 -> D4F38 returns DEFAULT.
        let map=m.u32(root+16)?;
        ensure!(m.type_of(root)?==0x002b_74d6 && m.type_of(map)?==0x1609_4dd2
            && m.u32(map)?==18, "UC3 vision matrix shape");
        let (keys,groups)=(m.u32(map+4)?,m.u32(map+8)?);
        let group=(0..18).find_map(|i|(m.u32(keys+4*i).ok()==Some(DEFAULT))
            .then(||m.u32(groups+4*i))).transpose()?.context("UC3 default vision group")?;
        ensure!(m.type_of(group)?==0xf04a_9a86,"UC3 default vision group type");
        let base=m.u32(group)?;
        ensure!(m.type_of(base)?==0xc081_3049,"UC3 ambient vision source");
        let mut row=[0.;8];
        for (i,value) in row.iter_mut().enumerate() { *value=m.f32(base+4*i as u32)?; }
        ensure!(row==[15.,30.,50.,2.,45.,170.,50.,3.5], "unproven ambient vision row");
        Ok(Self { row, profile:Profile::from_row(row) })
    }

    pub(crate) fn candidates(&self, local: Vec3) -> (bool,bool) {
        let inner=self.profile.0[0].uc3_contains(local);
        (inner,inner || self.profile.0[1].uc3_contains(local))
    }
}

/// Player +B4/589BFC uses the cached ordinary primary focus.
/// Its default 58A10C candidate casts down 1.5 m from root +0.7,
/// caps the result at root Y, then adds the actor's 1.3 m up vector.
/// 36 cases checked against the original PPU with external sweep
/// results injected (not against a replica of the same Rust helper).
pub(crate) fn uc3_ground_focus(root: Vec3, floor_fraction: f32) -> Vec3 {
    root + Vec3::Y * (1.3 + (0.5 - 1.5 * floor_fraction).min(0.))
}

/// The generation-bound current visibility entry read by 156FFC, not
/// the accumulated contact threshold in the separate 144-byte row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Uc3CurrentVisibility {
    pub observer: u64,
    pub target: u64,
    pub clear: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Uc3Evidence { None, AlertOnly, Confirm }

/// BCAS25009 unconfirmed, ordinary contact update, 158864..158A58.
/// Special role/near-contact flags are not implemented here. The two
/// evidence bands are distinct; peripheral sight cannot fill band 2.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Uc3FirstContact { evidence:f32, retain:f32 }

impl Uc3FirstContact {
    pub(crate) fn tick(&mut self, row:[f32;8], reach:Reached, distance:f32, dt:f32) {
        if !distance.is_finite() || distance < 0. || !dt.is_finite() || dt <= 0. { return; }
        let delta = |range:f32, duration:f32| {
            let denom = (distance / range).clamp(0.,1.) * duration;
            // The native division reaches infinity at zero distance;
            // the subsequent band clamp, not a denominator guard, caps it.
            dt / denom
        };
        let first = self.evidence.min(1.);
        let second = (self.evidence - 1.).max(0.);
        self.evidence = match reach {
            Reached::None => {
                let decrement = dt * 0.2;
                let upper = (second - decrement).max(0.);
                if upper > 0. { 1. + upper } else { (first - decrement).max(0.) }
            }
            Reached::Outer if second > 0. => self.evidence,
            Reached::Outer => (first + delta(row[6],row[7])).min(1.),
            Reached::Inner => {
                let upper = (second + delta(row[2],row[3])).min(1.);
                if upper > 0. { 1. + upper } else { first }
            }
        };
        self.retain = (self.retain - dt).max(0.);
    }

    pub(crate) fn value(&self) -> f32 { self.evidence }

    /// 157D44 reaches its raw alert-3 threshold at one and its confirmation threshold at two.
    pub(crate) fn threshold(&self) -> Uc3Evidence {
        if self.evidence >= 2. { Uc3Evidence::Confirm }
        else if self.evidence >= 1. { Uc3Evidence::AlertOnly }
        else { Uc3Evidence::None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Observed against the unmodified BCAS25009 PPU float update, not
    /// a Rust fixture used as both the expected and actual implementation.
    #[test]
    fn uc3_first_contact_meter_saturates_at_retail_zero_distance() {
        let row = [15.,30.,50.,2.,45.,170.,50.,3.5];
        for (reach, old, expected) in [
            (Reached::None, 0.002, 0.),
            (Reached::Outer, 0., 1.),
            (Reached::Outer, 1.004, 1.004),
            (Reached::Inner, 0., 2.),
            (Reached::Inner, 1.004, 2.),
        ] {
            let mut contact = Uc3FirstContact { evidence: old, retain: 0.25 };
            contact.tick(row, reach, 0., 1. / 30.);
            assert_eq!(contact.value(), expected, "{reach:?} at initial {old}");
        }
    }

    #[test]
    fn uc3_first_contact_meter_matches_original_default_profile() {
        let row = [15.,30.,50.,2.,45.,170.,50.,3.5];
        for (sample,distance,old,step,expected,hold) in [
            (1, 0x3f800000, 0x00000000, 0x3d088889, 0x00000000, 0x3e5dddde),
            (1, 0x3f800000, 0x3f7d70a4, 0x3d088889, 0x3f7bbbbc, 0x3e5dddde),
            (1, 0x3f800000, 0x3f800000, 0x3d088889, 0x3f7e4b18, 0x3e5dddde),
            (1, 0x3f800000, 0x3f8ccccd, 0x3d088889, 0x3f8bf259, 0x3e5dddde),
            (1, 0x3f800000, 0x3ff33333, 0x3d088889, 0x3ff258bf, 0x3e5dddde),
            (1, 0x3f800000, 0x40000000, 0x3d088889, 0x3fff258c, 0x3e5dddde),
            (1, 0x40a00000, 0x00000000, 0x3d088889, 0x00000000, 0x3e5dddde),
            (1, 0x40a00000, 0x3f7d70a4, 0x3d088889, 0x3f7bbbbc, 0x3e5dddde),
            (1, 0x40a00000, 0x3f800000, 0x3d088889, 0x3f7e4b18, 0x3e5dddde),
            (1, 0x40a00000, 0x3f8ccccd, 0x3d088889, 0x3f8bf259, 0x3e5dddde),
            (1, 0x40a00000, 0x3ff33333, 0x3d088889, 0x3ff258bf, 0x3e5dddde),
            (1, 0x40a00000, 0x40000000, 0x3d088889, 0x3fff258c, 0x3e5dddde),
            (1, 0x41480000, 0x00000000, 0x3d088889, 0x00000000, 0x3e5dddde),
            (1, 0x41480000, 0x3f7d70a4, 0x3d088889, 0x3f7bbbbc, 0x3e5dddde),
            (1, 0x41480000, 0x3f800000, 0x3d088889, 0x3f7e4b18, 0x3e5dddde),
            (1, 0x41480000, 0x3f8ccccd, 0x3d088889, 0x3f8bf259, 0x3e5dddde),
            (1, 0x41480000, 0x3ff33333, 0x3d088889, 0x3ff258bf, 0x3e5dddde),
            (1, 0x41480000, 0x40000000, 0x3d088889, 0x3fff258c, 0x3e5dddde),
            (1, 0x41f00000, 0x00000000, 0x3d088889, 0x00000000, 0x3e5dddde),
            (1, 0x41f00000, 0x3f7d70a4, 0x3d088889, 0x3f7bbbbc, 0x3e5dddde),
            (1, 0x41f00000, 0x3f800000, 0x3d088889, 0x3f7e4b18, 0x3e5dddde),
            (1, 0x41f00000, 0x3f8ccccd, 0x3d088889, 0x3f8bf259, 0x3e5dddde),
            (1, 0x41f00000, 0x3ff33333, 0x3d088889, 0x3ff258bf, 0x3e5dddde),
            (1, 0x41f00000, 0x40000000, 0x3d088889, 0x3fff258c, 0x3e5dddde),
            (2, 0x3f800000, 0x00000000, 0x3d088889, 0x3ef3cf3e, 0x3e5dddde),
            (2, 0x3f800000, 0x3f7d70a4, 0x3d088889, 0x3f800000, 0x3e5dddde),
            (2, 0x3f800000, 0x3f800000, 0x3d088889, 0x3f800000, 0x3e5dddde),
            (2, 0x3f800000, 0x3f8ccccd, 0x3d088889, 0x3f8ccccd, 0x3e5dddde),
            (2, 0x3f800000, 0x3ff33333, 0x3d088889, 0x3ff33333, 0x3e5dddde),
            (2, 0x3f800000, 0x40000000, 0x3d088889, 0x40000000, 0x3e5dddde),
            (2, 0x40a00000, 0x00000000, 0x3d088889, 0x3dc30c32, 0x3e5dddde),
            (2, 0x40a00000, 0x3f7d70a4, 0x3d088889, 0x3f800000, 0x3e5dddde),
            (2, 0x40a00000, 0x3f800000, 0x3d088889, 0x3f800000, 0x3e5dddde),
            (2, 0x40a00000, 0x3f8ccccd, 0x3d088889, 0x3f8ccccd, 0x3e5dddde),
            (2, 0x40a00000, 0x3ff33333, 0x3d088889, 0x3ff33333, 0x3e5dddde),
            (2, 0x40a00000, 0x40000000, 0x3d088889, 0x40000000, 0x3e5dddde),
            (2, 0x41480000, 0x00000000, 0x3d088889, 0x3d1c09c1, 0x3e5dddde),
            (2, 0x41480000, 0x3f7d70a4, 0x3d088889, 0x3f800000, 0x3e5dddde),
            (2, 0x41480000, 0x3f800000, 0x3d088889, 0x3f800000, 0x3e5dddde),
            (2, 0x41480000, 0x3f8ccccd, 0x3d088889, 0x3f8ccccd, 0x3e5dddde),
            (2, 0x41480000, 0x3ff33333, 0x3d088889, 0x3ff33333, 0x3e5dddde),
            (2, 0x41480000, 0x40000000, 0x3d088889, 0x40000000, 0x3e5dddde),
            (2, 0x41f00000, 0x00000000, 0x3d088889, 0x3c820820, 0x3e5dddde),
            (2, 0x41f00000, 0x3f7d70a4, 0x3d088889, 0x3f800000, 0x3e5dddde),
            (2, 0x41f00000, 0x3f800000, 0x3d088889, 0x3f800000, 0x3e5dddde),
            (2, 0x41f00000, 0x3f8ccccd, 0x3d088889, 0x3f8ccccd, 0x3e5dddde),
            (2, 0x41f00000, 0x3ff33333, 0x3d088889, 0x3ff33333, 0x3e5dddde),
            (2, 0x41f00000, 0x40000000, 0x3d088889, 0x40000000, 0x3e5dddde),
            (3, 0x3f800000, 0x00000000, 0x3d088889, 0x3feaaaab, 0x3e5dddde),
            (3, 0x3f800000, 0x3f7d70a4, 0x3d088889, 0x3feaaaab, 0x3e5dddde),
            (3, 0x3f800000, 0x3f800000, 0x3d088889, 0x3feaaaab, 0x3e5dddde),
            (3, 0x3f800000, 0x3f8ccccd, 0x3d088889, 0x3ff77778, 0x3e5dddde),
            (3, 0x3f800000, 0x3ff33333, 0x3d088889, 0x40000000, 0x3e5dddde),
            (3, 0x3f800000, 0x40000000, 0x3d088889, 0x40000000, 0x3e5dddde),
            (3, 0x40a00000, 0x00000000, 0x3d088889, 0x3f955555, 0x3e5dddde),
            (3, 0x40a00000, 0x3f7d70a4, 0x3d088889, 0x3f955555, 0x3e5dddde),
            (3, 0x40a00000, 0x3f800000, 0x3d088889, 0x3f955555, 0x3e5dddde),
            (3, 0x40a00000, 0x3f8ccccd, 0x3d088889, 0x3fa22222, 0x3e5dddde),
            (3, 0x40a00000, 0x3ff33333, 0x3d088889, 0x40000000, 0x3e5dddde),
            (3, 0x40a00000, 0x40000000, 0x3d088889, 0x40000000, 0x3e5dddde),
            (3, 0x41480000, 0x00000000, 0x3d088889, 0x3f888889, 0x3e5dddde),
            (3, 0x41480000, 0x3f7d70a4, 0x3d088889, 0x3f888889, 0x3e5dddde),
            (3, 0x41480000, 0x3f800000, 0x3d088889, 0x3f888889, 0x3e5dddde),
            (3, 0x41480000, 0x3f8ccccd, 0x3d088889, 0x3f955556, 0x3e5dddde),
            (3, 0x41480000, 0x3ff33333, 0x3d088889, 0x3ffbbbbc, 0x3e5dddde),
            (3, 0x41480000, 0x40000000, 0x3d088889, 0x40000000, 0x3e5dddde),
            (3, 0x41f00000, 0x00000000, 0x3d088889, 0x3f838e39, 0x3e5dddde),
            (3, 0x41f00000, 0x3f7d70a4, 0x3d088889, 0x3f838e39, 0x3e5dddde),
            (3, 0x41f00000, 0x3f800000, 0x3d088889, 0x3f838e39, 0x3e5dddde),
            (3, 0x41f00000, 0x3f8ccccd, 0x3d088889, 0x3f905b06, 0x3e5dddde),
            (3, 0x41f00000, 0x3ff33333, 0x3d088889, 0x3ff6c16c, 0x3e5dddde),
            (3, 0x41f00000, 0x40000000, 0x3d088889, 0x40000000, 0x3e5dddde),
        ] {
            let mut m = Uc3FirstContact { evidence:f32::from_bits(old), retain:0.25 };
            let sample = match sample { 1=>Reached::None, 2=>Reached::Outer, 3=>Reached::Inner, _=>unreachable!() };
            m.tick(row,sample,f32::from_bits(distance),f32::from_bits(step));
            assert!((m.evidence-f32::from_bits(expected)).abs()<3.0e-7, "{sample:?} {distance:08x} {old:08x}");
            assert_eq!(m.retain.to_bits(),hold);
        }
        let mut m=Uc3FirstContact::default();
        for _ in 0..240 {m.tick(row,Reached::Outer,8.,1./60.);}
        assert_eq!(m.threshold(), Uc3Evidence::AlertOnly);
        let mut reached = None;
        for frame in 0..120 {
            m.tick(row,Reached::Inner,8.,1./60.);
            if m.threshold()==Uc3Evidence::Confirm {
                reached=Some(frame);
                break;
            }
        }
        assert_eq!(reached,Some(19));
    }

    /// Captured from BCAS25009's VisionSphereCheck SPU body with the
    /// power-on default radius/row, rather than using UC2's planes again.
    #[test]
    fn uc3_sphere_masks_match_retail_cylindrical_projection() {
        let mut pts=Vec::new();
        for axis in [Vec3::X,Vec3::Y,Vec3::Z] {
            for sign in [-1.,1.] {
                for d in [0.,0.39f32,0.401,1.,2.,4.,10.,34.99,35.01,49.99,50.01,74.99,75.01] {
                    pts.push(axis*(sign*d));
                }
            }
        }
        let mut seed=0x128u32;
        let mut sample=|| {
            seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
            ((seed>>16) as i32-32768) as f32/32768.
        };
        for scale in [1.,3.,12.,48.,85.] {
            for _ in 0..48 { pts.push(Vec3::new(sample()*scale,sample()*scale,sample()*scale)); }
        }
        for (cone,expected) in [(Cone::from_angles(15.,30.,50.),0x96ae58d2),
                               (Cone::from_angles(45.,170.,50.),0x651b0c56)] {
            let hash=pts.iter().fold(2166136261u32,|h,&p|
                (h^u32::from(cone.uc3_contains(p))).wrapping_mul(16777619));
            assert_eq!(hash,expected);
        }
    }

    #[test]
    fn ambient_sensor_matches_retail_virtual_getter() {
        use glam::{Mat4,Quat};
        // The getter takes a cached targEye pose (not headb); factor its
        // documented local offset back out to exercise the built-in joint binding.
        let eye=Vec3::new(0.13,1.75,0.15);let gaze=100.*Vec3::Z;
        let local=Mat4::from_rotation_translation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),Vec3::Z*0.07);
        for (q,expected) in [
            ([-0.547089106,-0.204191299,0.139694783,0.799677929],[0.013414737,-0.472834498,0.007199555,0.881019711]),
            ([-0.564642473,0.000000000,-0.000000000,0.825335615],[0.024158774,0.000000000,0.000000000,0.999708176]),
            ([-0.520070158,0.321400827,-0.219882136,0.760184442],[0.009400460,0.577902138,-0.006657330,0.816024780]),
            ([0.000000000,-0.247403959,-0.000000000,0.968912422],[0.008488432,-0.247394487,0.002167453,0.968875229]),
            ([0.000000000,0.000000000,0.000000000,1.000000000],[0.008760783,0.000000000,0.000000000,0.999961615]),
            ([0.000000000,0.389418342,0.000000000,0.921060994],[0.008069215,0.389403433,-0.003411609,0.921025634]),
            ([0.332237945,-0.232404528,-0.084834275,0.910169890],[0.010113882,-0.305154711,0.003241081,0.952243567]),
            ([0.342897807,0.000000000,0.000000000,0.939372713],[0.011453431,0.000000000,0.000000000,0.999934375]),
            ([0.315829795,0.365808965,0.133530696,0.865219565],[0.008758350,0.449251235,-0.004404424,0.893351674]),
        ] {
            let cache=Mat4::from_rotation_translation(Quat::from_array(q),eye);
            let (pos,got)=ambient_sensor(cache*local.inverse(),gaze);
            assert!(pos.distance(eye)<2e-6);
            assert!(got.dot(Quat::from_array(expected)).abs()>0.99999);
        }
    }
    // Hash of the two returned bits, never of a Rust-produced fixture.
    // tools/replay_nd_vision.py: 278 inputs x five knowledge states.
    #[test]
    fn sphere_masks_match_unmodified_retail_ppu() {
        let rows = [[15.,30.,35.,1.5,45.,120.,50.,4.], [15.,15.,10.,5.,35.,90.,35.,10.], [100.,60.,75.,2.5,100.,170.,75.,4.]];
        let mut catalog=Catalog::default();catalog.0.insert(DEFAULT,rows.map(|r|Some(Profile::from_row(r))));
        let mut pts=Vec::new();
        for axis in [Vec3::X,Vec3::Y,Vec3::Z] {for sign in [-1.,1.] {for d in [0.,0.399,0.401,1.,2.,4.,10.,34.99,35.01,49.99,50.01,74.99,75.01] {pts.push(axis*sign*d);}}}
        let mut seed=0x1e1e08u32;let mut sample=||{seed=seed.wrapping_mul(1664525).wrapping_add(1013904223); ((seed>>16) as i32-32768) as f32/32768.};
        for scale in [1.,3.,12.,48.,85.] {for _ in 0..40 {pts.push(Vec3::new(sample(),sample(),sample())*scale);}}
        for (s,expected) in [0x35cedcf4,0xd3fa9004,0x35cedcf4,0xe880d070,0xe880d070].into_iter().enumerate(){
            let profile=catalog.select(DEFAULT,None,s as u32).unwrap();
            let hash=pts.iter().fold(2166136261u32,|h,&p|{let (a,b)=profile.candidates(p);(h^(a as u32 | (b as u32)<<1)).wrapping_mul(16777619)});
            assert_eq!(hash,expected);
        }
    }
}

/// 1FA86C attaches targEye to headb, 7 cm along local +Z and +π/2
/// about local X. 1B0748 refreshes the target from the live skinned pose.
/// 1A6B84 keeps its horizontal direction and obtains the vertical component
/// from the current look target. This overload covers an ambient, unbound NPC
/// without a scripted gun/aim action overriding the resulting orientation.
/// BCAS25009 EuroThug +3D8→DCE84 constructs the same local transform,
/// DD6B4→DD6DC binds headb→targEye, and the original 8591EC returns
/// the same independently checked ambient projections for nine poses.
pub(crate) fn ambient_sensor(head:glam::Mat4, gaze:Vec3)->(Vec3,glam::Quat) {
    use glam::{Mat3,Quat};
    let (_, r, _) = head.to_scale_rotation_translation();
    let eye=head.transform_point3(Vec3::Z*0.07);
    let authored=(r*Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)).normalize();
    let aim=authored*Vec3::Z;
    let mut forward=Vec3::new(aim.x,(gaze-eye).normalize_or(Vec3::X).y,aim.z).normalize_or(Vec3::Z);
    let up=Vec3::Y;
    if forward.dot(up)>=0.999 {return (eye,authored)}
    let right=up.cross(forward).normalize_or_zero();
    if right==Vec3::ZERO {return (eye,authored)}
    forward=forward.normalize();
    (eye,Quat::from_mat3(&Mat3::from_cols(right,forward.cross(right),forward)).normalize())
}
