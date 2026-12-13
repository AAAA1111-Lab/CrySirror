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
#[cfg(test)]
mod tests {
    use super::*;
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
