// SPDX-License-Identifier: MPL-2.0
//! Flat ground, unalerted rear branch, and the two-role script contract for
//! registered Museum entries. Front selection, ledge throws and other role
//! banks are not decoded by the script contract.
use crate::dc::sid;
use glam::{Quat,Vec3};
use crate::mesh::Loaded;
use crate::skeleton::Skeleton;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Rear { Sleeper, Backhand }
#[derive(Clone,Copy,Debug)]
pub(crate) struct Playing{
    pub choice:Choice,pub main:bool,pub impact:bool,pub start:f64,
    pub serial:[u64;2],pub durations:Option<[f32;2]>,
}
impl Rear {
    /// Period and event marker in the initialized native descriptors:
    /// 5F675C tests elapsed seconds against 5F5668 = row+400 * 1/30.
    pub(crate) fn impact_seconds(self)->f32{
        (match self { Self::Sleeper=>150.,Self::Backhand=>55. })*(1./30.)
    }
    const ALL:[Self;2]=[Self::Sleeper,Self::Backhand]; // native registration order
    pub(crate) fn names(self)->[&'static str;4] {
        match self {
            Self::Sleeper=>["hero-open-bk-rnk-ko-sleeper-enter","npc-open-bk-rnk-ko-sleeper-enter","hero-open-bk-rnk-ko-sleeper","npc-open-bk-rnk-ko-sleeper"],
            Self::Backhand=>["hero-open-bk-rnk-ko-backhand-enter","npc-open-bk-rnk-ko-backhand-enter","hero-open-bk-rnk-ko-backhand","npc-open-bk-rnk-ko-backhand"],
        }
    }
}
/// The other two straight-wall rows use 603A30 → 5FFE08: take frame
/// zero of each receiver clip's apReference, invert the rigid transform
/// (E1DD4), and measure target distance to it. Retain the *unmirrored*
/// local markers so the current cover side can mirror their X.
pub(crate) fn far_wall_markers(pack:&Loaded)->Option<[Vec3;2]> {
    let mut markers=[None;2];
    for (name,at) in crate::anim::items(pack) {
        let i=match name {"npc-lw-wall-stealth-neck-breaker-enter"=>0,
            "npc-lw-wall-stealth-noggin-chop-enter"=>1,_=>continue};
        let (t,q,_)=*crate::anim::raw_transforms(pack,at,sid("apReference"))?.first()?;
        let marker=q.conjugate()*(-t);
        if !marker.is_finite(){return None}markers[i]=Some(marker);
    }
    Some([markers[0]?,markers[1]?])
}
/// One-way exclusion, NOT an approval to play a cover finisher. Side 2/3
/// rules out the four corner-only rows at 60807C. Reject both 605208
/// boxes on Z alone (their ±.343 anchor is *lateral*), and both 5FFE08
/// spheres on planar distance alone. An unknown or marginal case may
/// not be silently handed off to a lower-priority controller.
pub(crate) fn straight_cover_rows_excluded(local:Vec3,right:bool,markers:[Vec3;2])->bool {
    if !local.is_finite() || (-0.2..=0.7).contains(&local.z) {return false}
    markers.into_iter().all(|m|{
        let x=if right{-m.x}else{m.x};
        (local.x-x).powi(2)+(local.z-m.z).powi(2)>0.75*0.75
    })
}
/// Original 5D7960 resource resolution, independently for each role.
/// Require follow resources too: this subset does not start an incomplete pair.
pub(crate) fn bindings(pack:&Loaded,hero:&Skeleton,npc:&Skeleton)->anyhow::Result<[bool;2]>{
    bound_rows(pack, hero, npc, Rear::ALL.map(Rear::names))
}

/// Both roles for each known binding. MP descriptors 34..37 use these
/// names too, but their 4466F4 gate is closed in SP. The SP F40E30 row
/// references the first two intros via 5C7D04 and 875656B6 instead.
const FRONT: [[&str; 4]; 4] = [
    ["hero-open-fw-rnh-backhand-enter", "npc-open-fw-rnh-backhand-enter",
     "hero-open-fw-rnh-backhand", "npc-open-fw-rnh-backhand"],
    ["hero-open-fw-rnh-haymaker-enter", "npc-open-fw-rnh-haymaker-enter",
     "hero-open-fw-rnh-haymaker", "npc-open-fw-rnh-haymaker"],
    ["hero-open-fw-idc-1meter-headbutt-enter", "npc-open-fw-idc-1meter-headbutt-enter",
     "hero-open-fw-idc-1meter-headbutt", "npc-open-fw-idc-1meter-headbutt"],
    ["hero-open-fw-idc-1meter-kick-enter", "npc-open-fw-idc-1meter-kick-enter",
     "hero-open-fw-idc-1meter-kick", "npc-open-fw-idc-1meter-kick"],
];

pub(crate) fn front_entry(ready: [bool; 4], clips: [u32; 2]) -> bool {
    FRONT.iter().zip(ready).any(|(row, bound)| bound && clips == [sid(row[0]), sid(row[1])])
}

/// The bank checks cover both clips on both rigs. Require the sync
/// IDs from player-combos to agree with this same bound row.
pub(crate) fn front_sync(ready: [bool; 4], clips: [u32; 4]) -> bool {
    FRONT.iter().zip(ready).take(2).any(|(row, bound)| bound && clips == row.map(sid))
}

/// Shared 68DDA8 frame of an already-selected normal front entry, not
/// a target query. In stage one 5D4168 leaves this locator unchanged.
/// Keep unverified sectors and alternative tables on their prior path.
pub(crate) fn front_frame(hero: Vec3, target: Vec3, target_yaw: f32, ready: [bool; 4],
    clips: [u32; 2]) -> Option<([f32; 3], [f32; 4])> {
    if !front_entry([ready[0], ready[1], false, false], clips)
        || !hero.is_finite() || !target.is_finite() || !target_yaw.is_finite() {
        return None;
    }
    let line = (target - hero).with_y(0.).try_normalize()?;
    if (Quat::from_rotation_y(target_yaw) * Vec3::Z).dot(line) >= 0. { return None; }
    Some((target.to_array(), Quat::from_rotation_y(line.x.atan2(line.z)).to_array()))
}

pub(crate) fn front_bindings(pack: &Loaded, hero: &Skeleton, npc: &Skeleton) -> anyhow::Result<[bool; 4]> {
    bound_rows(pack, hero, npc, FRONT)
}

/// Verify both sides of every eligible row, not just the selected intro.
/// 5D445C reads EB87513F[0].z, before align or AP inversion.
#[derive(Clone, Debug, Default)]
pub(crate) struct FrontReferences(std::collections::HashMap<u32, f32>);

impl FrontReferences {
    pub fn bind(pack: &Loaded, hero: &Skeleton, npc: &Skeleton, link: &crate::combo::FrontLink)
        -> anyhow::Result<Option<Self>>
    {
        let mut refs = Self::default();
        // Each stage's links select overlapping subsets of the same
        // next-stage rows. Bind a shared pair once, but reject duplicates
        // within a pool and conflicting receiver IDs across pools.
        let mut seen = std::collections::HashMap::new();
        for (pool, group) in link.syncs.iter().chain(&link.finishes).enumerate() {
            for item in &group.pool {
                let row = item.strike;
                if let Some((previous, npc)) = seen.insert(row.hero, (pool, row.npc))
                    && (previous == pool || npc != row.npc
                        || (previous < link.syncs.len()) != (pool < link.syncs.len()))
                {
                    return Ok(None);
                }
            }
        }
        for (hero_id, (_, npc_id)) in seen {
            let row = crate::combo::Strike { hero: hero_id, npc: npc_id };
            let mut z = None;
            let mut receiver = false;
            for (name, at) in crate::anim::items(pack) {
                let key = sid(name);
                if key == row.hero && crate::anim::controller_clip_binds(pack, at, hero)? {
                    z = crate::anim::raw_transforms(pack, at, sid("apReference"))
                        .and_then(|keys| keys.first().map(|key| key.0.z));
                }
                if key == row.npc && crate::anim::controller_clip_binds(pack, at, npc)? {
                    receiver = true;
                }
            }
            let Some(z) = z.filter(|v| v.is_finite() && receiver) else { return Ok(None) };
            if refs.0.insert(row.hero, z).is_some() { return Ok(None); }
        }
        Ok(Some(refs))
    }

    /// 5D4168: choose the horizontal receiver axis facing away from
    /// the hero. Correct the signed longitudinal separation to raw AP.z;
    /// do not move the receiver sideways or copy the hero's height.
    pub fn frame(&self, key: u32, hero: Vec3, receiver: Vec3, rotation: Quat)
        -> Option<([f32; 3], [f32; 4])>
    {
        let z = *self.0.get(&key)?;
        let delta = receiver - hero;
        let dir = delta.with_y(0.).try_normalize()?;
        let mut axis = -(rotation * Vec3::Z).with_y(0.).try_normalize()?;
        if axis.dot(dir) < 0. { axis = -axis; }
        let point = receiver + axis * (z - axis.dot(delta));
        let yaw = Quat::from_rotation_y(axis.x.atan2(axis.z));
        point.is_finite().then(|| (point.to_array(), yaw.to_array()))
    }
}

fn bound_rows<const N: usize>(pack: &Loaded, hero: &Skeleton, npc: &Skeleton,
    rows: [[&str; 4]; N]) -> anyhow::Result<[bool; N]> {
    let mut result = [false; N];
    for (k, names) in rows.into_iter().enumerate() {
        let mut have=[false;4];
        for (name,at) in crate::anim::items(pack) {
            let Some(i)=names.iter().position(|s|*s==name) else{continue};
            have[i]|=crate::anim::controller_clip_binds(pack,at,if i%2==0{hero}else{npc})?;
        }
        result[k]=have.into_iter().all(|x|x);
    }
    Ok(result)
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct Choice{pub actor:u32,pub row:Rear,pub frame:([f32;3],[f32;4])}
/// Both rows have the same native score, 2*23+1. Prefer least recently used;
/// equal timestamps go to the later registration in 5D4EE0.
pub(crate) fn rear_row(ready:[bool;2],last:[u64;2])->Option<Rear>{
    let mut best=None;
    for (i,row) in Rear::ALL.into_iter().enumerate(){
        if ready[i] && best.is_none_or(|(_,stamp)|last[i]<=stamp){best=Some((row,last[i]));}
    }
    best.map(|(r,_)|r)
}
/// 5FE140's original two swept spheres, not a heuristic foot ray. Unknown
/// supporting geometry is not accepted as the flat-floor action.
pub(crate) fn ledge_sweeps(target:Vec3,toward:Vec3)->[(Vec3,Vec3,f32);2]{
    let horizontal=Vec3::new(toward.x,0.,toward.z).normalize_or_zero();
    let first=target+Vec3::Y;
    let across=horizontal*2.75;
    [(first,across,0.25),(first+across,horizontal*(1.5*0.707)-Vec3::Y*(1.+1.5*0.707),0.25)]
}
/// The supported straightforward rear branch, not the front-sector target-joint
/// exception or arbitrary non-human NPCs.
pub(crate) fn flat_frame(hero:Vec3,heading:Vec3,target:Vec3,target_yaw:f32,knowledge:u32)->Option<([f32;3],[f32;4])>{
    let delta=target-hero;
    let line=Vec3::new(delta.x,0.,delta.z).try_normalize()?;
    if !delta.is_finite() || !heading.is_finite() || !target_yaw.is_finite() || delta.y.abs()>0.5
        || !matches!(knowledge,0..=2) || heading.dot(line)<=0.
        || (Quat::from_rotation_y(target_yaw)*Vec3::Z).dot(heading)<=0.
        || (Quat::from_rotation_y(target_yaw)*Vec3::Z).dot(line)<=0.{return None}
    let yaw=line.x.atan2(line.z);
    Some((target.to_array(),Quat::from_rotation_y(yaw).to_array()))
}
/// D750A8+8 = 5D3768, after +456 is consumed for an ordinary
/// stage-two receiver (+412 != 1, +11c returns zero). This is a
/// single *deduction* at transfer, not a target HP or a press cost.
/// The original branches are discontinuous at 20 → 21 points.
pub(crate) fn front_sync_deduction(hp: f32) -> f32 {
    if hp > 20. { 20. } else { (hp - 5.).max(0.) }
}

/// Health component A297C after the NPC's 234 → 1BD550 → 1B8 dispatch.
/// The 10001 action damage is applied at the original marker, never at selection.
pub(crate) fn contact_health(hp:f32,can_die:bool)->f32{(hp-10001.).max(if can_die{0.}else{1.})}
pub(crate) fn ids(row:Rear)->[u32;4]{row.names().map(sid)}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn museum_front_sync_receiver_points() {
        // replay_nd_museum_receiver_points.py: both selected rows.
        for (before, after) in [(100.,80.),(21.,1.),(20.,5.),(6.,5.),(5.,5.),(1.,1.)] {
            assert_eq!(before - front_sync_deduction(before), after);
        }
    }

    #[test]
    fn museum_front_entry_world_frames() {
        // 5DC638 stopped at 5DB0D8 using the measured idle state and each
        // possible primary actor. These are conditional, not a target oracle.
        let hero = Vec3::new(-106.73767, 12.5, 39.88782);
        for (target, yaw, qy, qw) in [
            (Vec3::new(-107.9158, 12.50001, 40.03701), 1.6967578, -0.6612001, 0.75020957),
            (Vec3::new(-106.8479, 12.50764, 41.97726), 3.088886, -0.02635029, 0.99965274),
        ] {
            for clips in [[0x0760_fdd6, 0x16c9_7685], [0x6d53_55d4, 0x7cfa_de87]] {
                let frame = |p, yaw, ready| front_frame(hero, p, yaw, ready, clips);
                let (point, q) = frame(target, yaw, [true; 4]).unwrap();
                assert_eq!(point, target.to_array());
                assert!(Quat::from_array(q).dot(Quat::from_xyzw(0., qy, 0., qw)).abs() > 0.999999);
                assert!(frame(hero, yaw, [true; 4]).is_none());
                assert!(frame(target, yaw + std::f32::consts::PI, [true; 4]).is_none());
                assert!(frame(target, yaw, [false; 4]).is_none());
            }
        }
    }
    #[test]fn native_courtyard_fixture_and_ledge_queries(){
        let hero=Vec3::new(-98.664,9.5,65.244);let target=Vec3::new(-98.94626,9.563905,63.57471);
        let dir=Vec3::new(0.2,0.,-0.98).normalize();
        let (anchor,q)=flat_frame(hero,dir,target,-2.8797932,0).unwrap();
        assert_eq!(anchor,target.to_array());
        let native=Quat::from_xyzw(0.,0.9964949,0.,-0.08365387);
        assert!(Quat::from_array(q).dot(native).abs()>0.99999);
        assert!(flat_frame(hero,dir,target,-2.8797932,4).is_none());
        let [a,b]=ledge_sweeps(target,target-hero);
        assert!(a.1.distance(Vec3::new(-0.45848367,0.,-2.7115114))<1e-4);
        assert!(b.1.distance(Vec3::new(-0.17680797,-2.0605001,-1.0456574))<1e-4);
        assert_eq!(a.2,0.25);assert_eq!(b.2,0.25);
        assert_eq!(rear_row([true,true],[0,0]),Some(Rear::Backhand));
        assert_eq!(rear_row([true,true],[0,1]),Some(Rear::Sleeper));
        assert_eq!(rear_row([false,false],[0,0]),None);
        assert_eq!(contact_health(100.,true),0.);assert_eq!(contact_health(100.,false),1.);
        assert_eq!(Rear::Backhand.impact_seconds(),55.*(1./30.));
    }
}
