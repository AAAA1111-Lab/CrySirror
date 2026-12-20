// SPDX-License-Identifier: MPL-2.0
//! BCAS20024 A-1 resting-only GameObject birth. The original Active
//! entrance does not physicalize the item or modify player inventory.
use super::{LevelSpawnPlayer, SpawnerRecord, sid};
use anyhow::{Result, ensure};

const WEAPON_PICKUP: u32 = 0x262e_333b;
const PACKAGE: &str = "jungle-a-1-ingame";
pub(super) const SOURCES: [(&str,u32,&str,u32);3] = [
    ("pickup-pistol-semi-a-10",0x6632_ccf3,"9mm-shooter",0xfa98_d21c),
    ("ammo-pickup-grenade-single-2",0xaffe_5d80,"baseball-grenade",0x7f3f_d992),
    ("ammo-pickup-grenade-single-3",0xaffe_5d80,"baseball-grenade",0x7f3f_d992),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct RestingPickup {
    pub(super) weapon: u32,
    /// Native +0x118, not host random/default ammo. The later grant uses
    /// the loaded definition/settings with this independent sentinel.
    pub(super) source_count: i64,
    pub(super) transient_body: bool,
}
impl RestingPickup {
    /// The exact 6124C0 Init choice, not a cross-title placed-item grant.
    /// Search the authored definition list in its real ordering, accepting
    /// its first exact definition ID or case-insensitive art string (6125C4).
    /// Unknown raw properties or collision ownership must not land here.
    pub(super) fn from_unmodified_source<'a>(
        alias_weapon: u32, art: &'a str, source_properties_are_empty: bool,
        source_flags: u32, mods_or_parent: bool,
        definitions: impl IntoIterator<Item=(u32,&'a str)>,
    ) -> Option<Self> {
        if !source_properties_are_empty || source_flags!=0 || mods_or_parent || art.is_empty() {
            return None;
        }
        let (weapon,_) = definitions.into_iter().find(|(id, group)| *id == alias_weapon
            || group.eq_ignore_ascii_case(art))?;
        (weapon!=0).then_some(Self { weapon, source_count:-1, transient_body:false })
    }
}

#[allow(dead_code)] // The selection consumer is staged independently.
#[derive(Clone, Copy)]
pub(super) struct Registered {
    pub(super) entity: u32,
    pub(super) generation: u64,
    pub(super) origin: [f32;3],
    pub(super) init: RestingPickup,
    pub(super) stock: crate::uc1_weapons::NativePickupProfile,
}

pub(super) fn scope(origin: &str, s: &SpawnerRecord) -> bool {
    origin==PACKAGE && s.process_type==WEAPON_PICKUP && s.flags==0
        && s.parent.is_none() && s.properties.is_empty() && SOURCES.iter()
            .any(|(name,_,art,_)| s.name==*name && s.art_group.as_deref()==Some(*art))
}

pub(super) fn authored(
    package: &crate::mesh::Loaded, group: usize, origin: &str, s: &SpawnerRecord,
    weapons: &crate::uc1_weapons::Catalog,
) -> Result<Option<RestingPickup>> {
    if !scope(origin,s) { return Ok(None); }
    let &(_,alias,art,expected)=SOURCES.iter().find(|(name,_,_,_)|s.name==*name).unwrap();
    let count = package.u32(group+0x10)? as usize;
    ensure!(count<=65536,"A-1 pickup source group limit");
    let raw_name=|slot:usize| package.ptr(slot).ok().and_then(|at|package.data.get(at..));
    let exact=|bytes: &[u8], name: &str|bytes.starts_with(name.as_bytes()) && bytes.get(name.len())==Some(&0);
    let mut source=None;
    for i in 0..count {
        let at=group+0x18+0x70*i;
        if !raw_name(at+0x54).is_some_and(|b|exact(b,&s.name)) {continue;}
        if source.replace(at).is_some() {return Ok(None);}
    }
    let Some(at)=source else{return Ok(None);};
    if package.u32(at+0x58)?!=alias || package.u32(package.ptr(at+0x50)?)?!=0
        || [0x60,0x64,0x68,0x6c].into_iter().any(|off|package.u32(at+off).ok()!=Some(0))
        || [0x60,0x64,0x68,0x6c].into_iter().any(|off|package.ptr(at+off).is_ok())
    {return Ok(None);}
    let defs=package.ptr(group+0x14)?;
    let count=package.u32(defs+4)? as usize;
    ensure!(count<=4096,"A-1 pickup source alias table limit");
    for i in 0..count {
        let at=defs+8+16*i;
        if package.u32(at)?!=alias {continue;}
        if package.u32(at+4)?!=WEAPON_PICKUP
            || !raw_name(at+8).is_some_and(|b|exact(b,art)) {return Ok(None);}
        return Ok(RestingPickup::from_unmodified_source(alias,art,true,0,false,
            weapons.pickup_definitions()).filter(|init|init.weapon==expected));
    }
    Ok(None)
}


/// Same-player slot-4 stock mirror derived from the exact fresh Continue
/// branch, not an independent ProcessWeapon object or a pickup award.
/// Keep the initial 0 ready/0 reserve row separate from a missing slot.
#[allow(dead_code)] // gets queried by the native pickup receiver once it is admitted.
#[derive(Clone, Copy)]
pub(super) struct SlotFourStock {
    pub(super) owner: LevelSpawnPlayer,
    pub(super) weapon: u32,
    pub(super) rounds: crate::uc1_weapons::Rounds,
}

impl SlotFourStock {
    /// 617588: when this exact native weapon is already possessed,
    /// compare the observed loaded + reserve against ammo-pool word0.
    /// Distinct from checkpoint restore +4 and merge magazine room.
    /// Callers must hold the actual Stage's current weak owners.
    #[allow(dead_code)]
    pub(super) fn same_weapon_search_available(self,current:LevelSpawnPlayer,
        pickup:Registered)->Option<bool> {
        if self.owner!=current || self.weapon!=pickup.init.weapon
            || pickup.stock.slot!=4 || pickup.stock.action_family!=4
            || pickup.init.transient_body || pickup.init.source_count!=-1
        {return None;}
        Some(self.rounds.loaded.checked_add(self.rounds.reserve)?<pickup.stock.pool.total_cap)
    }

    pub(super) fn at_exact_fresh_birth(owner:LevelSpawnPlayer,
        catalog:&crate::uc1_weapons::Catalog, live_saved_count:Option<i32>,
    )->Option<Self> {
        let (weapon,saved)=catalog.slot_four_template()?;
        let src=catalog.native_pickup_profile(weapon)?;
        if owner.spawner!=sid("continue-player-ja1-post-traversal-1") || weapon!=sid("hand-grenade-b")
            || (src.slot,src.action_family)!=(4,4) || saved!=0 || live_saved_count!=Some(saved)
        {
            return None;
        }
        let total=u32::try_from(saved).ok()?.min(src.pool.restore_cap);
        let loaded=total.min(src.magazine);
        Some(Self{owner,weapon,rounds:crate::uc1_weapons::Rounds{loaded,reserve:total-loaded}})
    }
}

/// Both original A1 background package wrappers must be present.
/// A source error or duplicate is incomplete, never a clear native
/// physics result; the latter additionally needs every body producer.
#[derive(Default)]
pub(super) struct Backgrounds {
    parts:[Option<crate::uc1_camera::background::Background>;2],
    failed:bool,
}

impl Backgrounds {
    const NAMES:[&'static str;2]=["jungle-a-1","jungle-a-1-ingame"];

    pub(super) fn covers(source:&str)->bool {
        Self::NAMES.contains(&source)
    }

    pub(super) fn clear(&mut self) {
        *self=Self::default();
    }

    pub(super) fn load(&mut self,source:&str,package:&crate::mesh::Loaded,
        origin:glam::Vec3)->Result<()> {
        let index=Self::NAMES.iter().position(|name|*name==source)
            .ok_or_else(||anyhow::anyhow!("unrecognized A1 pickup background source"))?;
        if self.parts[index].is_some() {
            self.failed=true;
            anyhow::bail!("duplicate A1 pickup wrapper");
        }
        match crate::uc1_camera::background::Background::read(package,origin) {
            Ok(result)=> {self.parts[index]=Some(result);Ok(())}
            Err(error)=>{self.failed=true;Err(error)}
        }
    }

    /// Positive interior shelf from the actual mounted A1 pair only.
    /// Like packet_clear, this is not a complete world sweep result.
    #[allow(dead_code)]
    pub(super) fn flat_shelf_source(&self,query:crate::uc1_player_graph::GroundCollisionSupportQuery)
        ->Result<Option<crate::uc1_camera::background::FlatSupportReceipt>>
    {
        if self.failed {return Ok(None);}
        let [Some(a),Some(b)]=&self.parts else{return Ok(None);};
        let Some(Some(sample))=a.flat_type_e_support(query)? else{return Ok(None);};
        if !matches!(b.flat_type_e_support(query)?,Some(None)){return Ok(None);}
        Ok(Some(sample))
    }

    /// Known-world background clearance only; no foreground, native
    /// dynamic shapes or original 301120 reduction are implied here.
    #[allow(dead_code)] // live selector requires a separate dynamic certificate
    pub(super) fn packet_clear(&self,origin:glam::Vec3,delta:glam::Vec3)->Result<Option<bool>> {
        if self.failed {return Ok(None);}
        let [Some(a),Some(b)]=&self.parts else{return Ok(None);};
        Ok(Some(a.jungle_pickup_visibility_cut(Self::NAMES[0],origin,delta,0.1,[0x312,0],[0,0],0.)?
            && b.jungle_pickup_visibility_cut(Self::NAMES[1],origin,delta,0.1,[0x312,0],[0,0],0.)?))
    }
}

impl Backgrounds {
    pub(super) fn a1_cold_stationary_support(
        &self,q:crate::uc1_player_graph::GroundCollisionSupportQuery
    )->Option<crate::uc1_camera::background::A1UpperSupportVote> {
        if self.failed {return None;}
        let [Some(main),Some(ingame)]=&self.parts else{return None;};
        if !ingame.a1_crest_empty_companion_background() {return None;}
        main.a1_cold_primary_support_vote(q).ok().flatten()
            .or_else(||main.a1_held_786_isolated_interior(q).ok().flatten())
    }
    pub(super) fn cold_turn_background_cut(
        &self, sweep:crate::uc1_player_graph::GroundCollisionWorldSweep
    )->Option<bool> {
        if self.failed {return None;}
        let [Some(main),Some(ingame)]=&self.parts else{return None;};
        Some(main.known_background_clear_of_turn_probe(sweep).ok()?
            && ingame.known_background_clear_of_turn_probe(sweep).ok()?)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct A1PositiveLower {
    pub(crate) retry_center:[f32;4],
    pub(crate) residual:[f32;4],
}

impl A1PositiveLower {
    /// The contact is the admitted lower 3019A0 world output; no actor
    /// ownership, upper slot or duplicate contact ordering inferred.
    pub(crate) fn from_confirmed(
        normal_q15:[i16;3], original_contact:[f32;3], pat:u16,
        adjusted_fraction:f32, requested:[f32;4],
    )->Option<Self>{
        if pat!=3 || !(0.<adjusted_fraction && adjusted_fraction<1.)
            || !original_contact.into_iter().chain(requested).all(f32::is_finite)
        {return None;}
        let [x,y,z]=normal_q15.map(|w|f32::from(w)/32768.);
        let normal=[x,y,z,z];
        let dot=|[x,y,z,_]:[f32;4],[u,v,w,_]:[f32;4]|(x*u+y*v)+z*w;
        if y<0.9 || dot(requested,normal)>=0. || (dot(normal,normal)-1.).abs()>0.0001 {
            return None;
        }
        let contact=[original_contact[0],original_contact[1],original_contact[2],original_contact[2]];
        let retry_center=std::array::from_fn(|i|
            normal[i].mul_add(f32::from_bits(0x3f00_4189),contact[i]));
        let rest=requested.map(|d|d*(1.-adjusted_fraction));
        let along=dot(rest,normal);
        let residual_unscaled=std::array::from_fn(|i|rest[i]-normal[i]*along);
        let reciprocal=|sq:f32| {
            if !sq.is_finite() || sq<=f32::MIN_POSITIVE{return None;}
            let seed=1./sq.sqrt();
            Some((-(seed*seed)).mul_add(sq,1.).mul_add(seed*0.5,seed))
        };
        let sq=dot(rest,rest);
        let len=sq*reciprocal(sq)?;
        let inv=reciprocal(dot(residual_unscaled,residual_unscaled))?;
        let residual=residual_unscaled.map(|d|(d*inv)*len);
        if dot(residual,requested)<=0. || !retry_center.into_iter().chain(residual).all(f32::is_finite) {
            return None;
        }
        Some(Self{retry_center,residual})
    }
}


pub(super) struct FirstClipped {
    pub(super) delta:[f32;3],
    pub(super) retry:[crate::uc1_player_graph::GroundCollisionWorldSweep;2],
    pub(super) retained_q15:[i16;3],
}

impl Backgrounds {
    /// Only the proven finite cold ridge: same stable PAT3 lower edge,
    /// no upper competitor, then both second shapes clear. The world
    /// contact is reconstructed from the actual mounted pair, not from
    /// a fixed seam normal or recorded replay position.
    pub(super) fn a1_cold_reduce_first_dual(
        &self,lower:crate::uc1_player_graph::GroundCollisionWorldSweep,
        upper:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Option<FirstClipped>{
        use crate::uc1_player_graph::{GroundCollisionWorldSweep,GroundOrdinaryPrepared914};
        if self.failed {return None;}
        let [Some(main),Some(ingame)]=&self.parts else{return None;};
        if !ingame.a1_crest_empty_companion_background() {return None;}
        if lower.delta!=upper.delta || upper.sphere_center!=[
            lower.sphere_center[0],lower.sphere_center[1]+0.75,lower.sphere_center[2]]
        {return None;}
        let row=main.a1_cold_shared_lower_edge(lower).ok().flatten()?;
        if main.a1_cold_world_score_definitely_misses(upper).ok().flatten()!=Some(true) {return None;}
        let f=GroundOrdinaryPrepared914::world(lower.sphere_center,lower.delta)?
            .reduced_fraction(row.clip_distance)?;
        let [x,y,z]=lower.delta;
        let retry=A1PositiveLower::from_confirmed(row.normal_q15,row.world_contact,3,f,[x,y,z,0.])?;
        let [x,y,z,_]=retry.retry_center;
        let [dx,dy,dz,_]=retry.residual;
        let next=GroundCollisionWorldSweep{sphere_center:[x,y,z],delta:[dx,dy,dz],..lower};
        let high=GroundCollisionWorldSweep{sphere_center:[x,y+0.75,z],..next};
        if [next,high].into_iter().any(|q|
            main.a1_cold_world_score_definitely_misses(q).ok().flatten()!=Some(true))
        {return None;}
        let out=[x+dx,y+dy,z+dz];
        let delta=std::array::from_fn(|i|out[i]-lower.sphere_center[i]);
        delta.into_iter().all(f32::is_finite).then_some(FirstClipped{delta,retry:[next,high],retained_q15:row.normal_q15})
    }
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct TerminalLower {
    pub displacement:[f32;3],
    pub retained_q15:[i16;3],
}
impl TerminalLower {
    /// Original 2DEBF4 writes center + request*fraction before the
    /// residual test, not the returned world point plus .501. 2DEDD4
    /// tests length<1e−4 and at 2DF0A8 strips the original .5 lift.
    /// This is after selection; a finite near-boundary fraction is not
    /// proof a row exists or that the required single branch was chosen.
    pub(crate) fn reduced(
        origin:[f32;3], lifted_center:[f32;3], requested:[f32;3], row_q15:[i16;3],
        pat:u16, fraction:f32,
    )->Option<Self>{
        if pat!=3 || !(0.998..=1.002).contains(&fraction)
            || !origin.into_iter().chain(lifted_center).chain(requested).all(f32::is_finite)
            || lifted_center!=[origin[0],origin[1]+0.5,origin[2]]
        {return None;}
        let [x,y,z]=row_q15.map(|x|f32::from(x)/32768.);
        if y<=0.9 || ((x*x+y*y)+z*z-1.).abs()>0.0001
            || ((x*requested[0]+y*requested[1])+z*requested[2])>=0.
        {return None;}
        // Bound all possible tangent lengths with a stricter upper
        // bound on |request|*|1-f|. Do not treat threshold equality as
        // terminal and keep the native near-zero comparison separate.
        let left=(1.-f64::from(fraction)).abs();
        let distance=requested.into_iter().map(|v|f64::from(v).abs()).sum::<f64>();
        if !distance.is_finite() || distance*left>=0.00009999 {return None;}
        let lift=[0.,0.5,0.];
        let displacement=std::array::from_fn(|i| {
            let clipped=requested[i].mul_add(fraction,lifted_center[i]);
            (clipped-origin[i])-lift[i]
        });
        displacement.into_iter().all(f32::is_finite)
            .then_some(Self{displacement,retained_q15:row_q15})
    }
}
impl Backgrounds {
    pub(super) fn a1_cold_terminal_pair(
        &self,origin:[f32;3],
        lower:crate::uc1_player_graph::GroundCollisionWorldSweep,
        upper:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Option<TerminalLower>{
        if self.failed {return None;}
        let [Some(main),Some(ingame)]=&self.parts else{return None;};
        if !ingame.a1_crest_empty_companion_background() || lower.delta!=upper.delta
            || upper.sphere_center!=[lower.sphere_center[0],lower.sphere_center[1]+0.75,lower.sphere_center[2]]
        {return None;}
        let row=main.a1_cold_terminal_edge(lower).ok().flatten()?;
        if main.a1_cold_world_score_definitely_misses(upper).ok().flatten()!=Some(true) {return None;}
        TerminalLower::reduced(origin,lower.sphere_center,lower.delta,row.normal_q15,3,row.f)
    }
}

impl Backgrounds {
    pub(super) fn a1_cold_dual_clear(
        &self,lower:crate::uc1_player_graph::GroundCollisionWorldSweep,
        upper:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Option<bool>{
        if self.failed {return None;}
        let [Some(main),Some(ingame)]=&self.parts else{return None;};
        if !ingame.a1_crest_empty_companion_background() || lower.delta!=upper.delta
            || upper.sphere_center!=[lower.sphere_center[0],lower.sphere_center[1]+0.75,lower.sphere_center[2]]
        {return None;}
        let proof=|q|
            main.a1_cold_world_score_definitely_misses(q).ok().flatten()==Some(true)
            || main.a1_held_upper_914_away(q).ok().flatten()==Some(true);
        Some(proof(lower)&&proof(upper))
    }
}

impl Backgrounds {
    pub(super) fn a1_held_turn_clear(
        &self,sweep:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Option<bool>{
        if self.cold_turn_background_cut(sweep)==Some(true) {return Some(true);}
        if self.failed {return None;}
        let [Some(main),Some(ingame)]=&self.parts else{return None;};
        if !ingame.a1_crest_empty_companion_background() {return None;}
        main.a1_held_turn_background_clear(sweep).ok().flatten()
    }
}

impl Backgrounds {
    /// Finish the native secondary on the original A1 dry ridge.
    /// Return only the vote input, accepted last world Q15 and exact
    /// per-shape provenance; the registered movement stays with 914.
    pub(super) fn a1_held_support_relief(
        &self,query:crate::uc1_player_graph::GroundCollisionSupportQuery,
        [lower,upper]:[crate::uc1_player_graph::GroundCollisionWorldSweep;2],
    )->Option<FirstClipped>{
        use crate::uc1_player_graph::{GroundCollisionWorldSweep,GroundOrdinaryPrepared914};
        if self.failed {return None;}
        let [Some(main),Some(ingame)]=&self.parts else{return None;};
        if !ingame.a1_crest_empty_companion_background()
            || main.a1_held_warm_786_separated(query).ok().flatten()!=Some(true)
            || lower.delta!=[0.,-0.5,0.] || upper.delta!=lower.delta
            || upper.sphere_center!=[lower.sphere_center[0],lower.sphere_center[1]+0.75,lower.sphere_center[2]]
            || (glam::Vec3::from_array(query.origin)-glam::Vec3::from_array(lower.sphere_center)
                +glam::Vec3::Y*0.15).length()>0.09
        {return None;}
        let row=main.a1_secondary_initial_plane(lower).ok().flatten()?;
        if main.a1_secondary_upper_initial_clear(upper).ok().flatten()!=Some(true) {return None;}
        let f=GroundOrdinaryPrepared914::world(lower.sphere_center,lower.delta)?
            .reduced_fraction(row.clip_distance)?;
        let retry=A1PositiveLower::from_confirmed(row.normal_q15,row.world_contact,3,f,[0.,-0.5,0.,0.])?;
        let [x,y,z,_]=retry.retry_center;
        let [dx,dy,dz,_]=retry.residual;
        let next=GroundCollisionWorldSweep{sphere_center:[x,y,z],delta:[dx,dy,dz],..lower};
        let high=GroundCollisionWorldSweep{sphere_center:[x,y+0.75,z],..next};
        if [next,high].into_iter().any(|q|main.a1_secondary_retry_miss(q).ok().flatten()!=Some(true)) {
            return None;
        }
        let out=[x+dx,y+dy,z+dz];
        let delta=std::array::from_fn(|i|out[i]-lower.sphere_center[i]);
        delta.into_iter().all(f32::is_finite).then_some(FirstClipped{
            delta,retry:[next,high],retained_q15:row.normal_q15,
        })
    }
}
