// SPDX-License-Identifier: MPL-2.0
//! Source coverage for the original A1 post-traversal pickup query.
//! A complete authored manifest isn't a live 786 miss; each body role
//! still needs a live exclusion, including the old-player and wildlife.
use super::{LevelSpawnPlayer,Stage,SpawnerRecord,sid,uc1_jungle_crate,uc1_jungle_rubble};
use crate::mesh::Loaded;
use anyhow::{Result,ensure};
use std::collections::{HashSet,HashMap};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Role { Locator, Camera, IgcAnchor, PartSpawner, WorldItem, StaticProp, Fish, Bird, Treasure, ManualNpc }

#[derive(Default)]
pub(super) struct Scope {
    world_without_spawners:bool,
    required:Option<HashMap<u32,(Role,SpawnerRecord)>>,
    invalid:bool,
    native_bird_scale:HashMap<u32,[f32;3]>,
}

fn classify(s:&SpawnerRecord,manual:bool)->Option<Role> {
    let art=s.art_group.as_deref()?;
    let role=match (s.process_type,art,manual) {
        (0x1b7c_cea4,"position",true)=>Role::Locator,
        (0x0f38_5556,"camera-entity",true)=>Role::Camera,
        (0x072c_e89e,"cutscene-base",false)=>Role::IgcAnchor,
        (0xa51c_3c09,"part-spawner",false)=>Role::PartSpawner,
        (0x262e_333b,"9mm-shooter"|"baseball-grenade",false)=>Role::WorldItem,
        (0x516a_073b,"crate-wood-1x1x1-a",false)
            if s.name==uc1_jungle_crate::NAME=>Role::StaticProp,
        (0xa1cb_3684,"rubble-break-wall-3x1-jungle",false)
            if s.name==uc1_jungle_rubble::NAME=>Role::StaticProp,
        (0x30c4_7e62,"fish",false)=>Role::Fish,
        (0xc164_c134,"raven",false)|(0xdd75_df68,"toucan",false)=>Role::Bird,
        (0x67a8_2b28,"treasure",_)=>Role::Treasure,
        (0xb02f_b173|0xe2b0_46b4,"pirate-base",true)=>Role::ManualNpc,
        _=>return None,
    };
    (s.parent.is_none() && !s.name.is_empty()).then_some(role)
}

impl Scope {
    pub(super) fn load(&mut self,package:&str,loaded:&Loaded)->Result<()> {
        let result=self.read(package,loaded);
        if result.is_err(){ self.invalid=true; }
        result
    }
    fn read(&mut self,package:&str,loaded:&Loaded)->Result<()> {
        let mut groups=loaded.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP");
        if package=="jungle-a-1" {
            ensure!(!self.world_without_spawners && groups.next().is_none(),
                "A1 stock terrain must not introduce an unclassified spawner owner");
            self.world_without_spawners=true;
            return Ok(());
        }
        ensure!(package=="jungle-a-1-ingame" && self.required.is_none(),"non-stock or duplicate A1 source wrapper");
        let group=groups.next().ok_or_else(||anyhow::anyhow!("missing native A1 actor wrapper"))?
            .payload_offset as usize;
        ensure!(groups.next().is_none(),"ambiguous native A1 owner groups");
        let rows=crate::scene::spawner_records(loaded,group)?;
        ensure!(loaded.u32(group+0x10)?==100 && rows.len()==100,"incomplete original A1 spawner census");
        let mut known=HashMap::new();
        for (i,s) in rows.into_iter().enumerate() {
            let raw=group+0x18+0x70*i;
            // The parser excludes invalid placements, so mismatch above
            // forbids indexing a shifted later identity.
            let n=(loaded.u32(raw+0x68)?&0xffff) as usize;
            ensure!(n<=128,"stock native birth directive count");
            let mut manual=false;
            if n!=0 {
                let args=loaded.ptr(raw+0x6c)?;
                for k in 0..n {
                    let a=args+12*k;
                    let kind=loaded.u32(a)?;
                    let value=loaded.u32(a+8)?;
                    manual|=kind==0xbe92_d858 && value==0xa1a9_d6e9;
                }
            }
            let role=classify(&s,manual).ok_or_else(||anyhow::anyhow!("unknown A1 source body kind for {}",s.name))?;
            if role==Role::Bird {
                let scale=[loaded.f32(raw+0x20)?,loaded.f32(raw+0x24)?,loaded.f32(raw+0x28)?];
                ensure!(self.native_bird_scale.insert(sid(&s.name),scale).is_none(),"duplicate original bird owner");
            }
            ensure!(known.insert(sid(&s.name),(role,s)).is_none(),"ambiguous A1 source name");
        }
        for (role,expected) in [(Role::Locator,21),(Role::Camera,26),(Role::IgcAnchor,4),
            (Role::PartSpawner,16),(Role::WorldItem,3),(Role::StaticProp,2),(Role::Fish,5),
            (Role::Bird,3),(Role::Treasure,4),(Role::ManualNpc,16)]
        {
            ensure!(known.values().filter(|(got,_)|*got==role).count()==expected,
                "original A1 body role census drift: {role:?}");
        }
        self.required=Some(known);
        Ok(())
    }

    /// All scoped live foreground IDs must originate in an admitted raw
    /// body class. Camera/locator ownership isn't a dynamic contact source.
    /// Do not infer that missing wildlife, pickups or weapon shapes are
    /// absent just because the host currently has two registered props.
    pub(super) fn known_foreground_bound(&self,stage:&Stage,actor:LevelSpawnPlayer,
        from:glam::Vec3,delta:glam::Vec3)->Option<bool>{
        self.known_foreground_bound_expanded(stage,actor,from,delta,0.12)
    }
    fn known_foreground_bound_expanded(&self,stage:&Stage,actor:LevelSpawnPlayer,
        from:glam::Vec3,delta:glam::Vec3,expanded:f32)->Option<bool>{
        if !(0.12..=0.512).contains(&expanded) {return None;}
        let expected=self.required.as_ref()?;
        if self.invalid || !self.world_without_spawners || stage.current_player_component()!=Some(actor) {
            return None;
        }
        if stage.spawners.keys().any(|id|!expected.contains_key(id)){
            return None;
        }
        for (&id,(role,source)) in expected {
            let live=stage.spawners.get(&id)?;
            if live.name!=source.name || live.process_type!=source.process_type
                || live.position!=source.position || live.rotation!=source.rotation {
                return None;
            }
            if *role==Role::ManualNpc && stage.visible.contains(&id){return None;}
            // This slice does not consume any newly reconstructed
            // non-compound physics owner. Original HiddenTreasure
            // (BB038 → 1410B8/133AC8, v+0c BB300) is visual/particle
            // with no foreground bank, not a pickup-sweep body.
            if *role!=Role::StaticProp && stage.entities.get(&id).is_some_and(|ids|
                ids.iter().any(|&entity|entity!=actor.entity
                    && (stage.ground.body_transform(entity).is_some()
                        || stage.ground.uc1_binding_state(entity).is_some())))
            {return None;}
        }
        let mut ids=HashSet::with_capacity(2);
        for (&name,(_,source)) in expected.iter().filter(|(_, (role,_))|*role==Role::StaticProp) {
            let [entity]=stage.entities.get(&name)?.as_slice() else{return None;};
            let face_count=if source.name==uc1_jungle_crate::NAME{12}else{702};
            if stage.ground.uc1_binding_state(*entity)!=Some((true,face_count))
                || !ids.insert(*entity) {return None;}
        }
        Some(stage.ground.uc1_foreground_all_native_faces_disjoint(from,delta,expanded,
            |entity|ids.contains(&entity)))
    }
}

impl Scope {
    pub(super) fn load_wildlife(
        &self,loaded:impl Fn(&str)->Result<Loaded>,
    )->Result<HashMap<u32,super::uc1_jungle_pickup_birds::Envelope>>{
        let expected=self.required.as_ref().ok_or_else(||anyhow::anyhow!("A1 source manifest isn't complete"))?;
        let raven=loaded("raven.pak")?;
        let toucan=loaded("toucan.pak")?;
        let mut result=HashMap::new();
        for (&id,(_,source)) in expected.iter().filter(|(_, (role,_))|*role==Role::Bird) {
            let package=if source.art_group.as_deref()==Some("raven"){&raven}else{&toucan};
            let scale=*self.native_bird_scale.get(&id).ok_or_else(||anyhow::anyhow!("missing original bird scale"))?;
            result.insert(id,super::uc1_jungle_pickup_birds::Envelope::from_source(package,source,scale)?);
        }
        Ok(result)
    }

    /// Safe to admit only the exact ordinary raw 786 visibility pair.
    /// Retail bucket membership proof starts with the actual managed
    /// closed authored domain; new unretained producers make it Unknown.
    pub(super) fn current_registered_source_cut(
        &self,stage:&Stage,current:LevelSpawnPlayer,
        birds:&HashMap<u32,super::uc1_jungle_pickup_birds::Envelope>,
        from:glam::Vec3,delta:glam::Vec3,
    )->Result<Option<bool>>{
        if self.known_foreground_bound(stage,current,from,delta)!=Some(true) {return Ok(None);}
        if stage.uc1_jungle_pickup_background.packet_clear(from,delta)?!=Some(true) {
            return Ok(None);
        }
        let expected=match &self.required{Some(x)=>x,None=>return Ok(None)};
        if birds.len()!=3 {return Ok(None);}
        for (&id,(kind,_)) in expected {
            if *kind==Role::Bird
                && birds.get(&id).and_then(|bound|bound.strictly_disjoint(from,delta))!=Some(true)
            {return Ok(None);}
        }
        // This only certifies the actual source-limited collision categories
        // above. Original player pair, IGC/turret/region and runtime intake
        // still need the independent direct-Continue action fence.
        Ok(Some(true))
    }
}

impl Scope {
    pub(super) fn cold_turn_nonplayer_cut(
        &self,stage:&Stage,actor:LevelSpawnPlayer,
        birds:&HashMap<u32,super::uc1_jungle_pickup_birds::Envelope>,
        q:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Option<bool>{
        let [from,by]=[q.sphere_center,q.delta].map(glam::Vec3::from_array);
        let expected=self.required.as_ref()?;
        if q.probe.query_word!=3986 || q.probe.surface_filter()!=(0x400,0)
            || q.probe.radius!=0.2 || q.probe.tolerance!=0. || birds.len()!=3 {return None;}
        let radius=0.223;
        Some(self.known_foreground_bound_expanded(stage,actor,from,by,radius)?
            && expected.iter().filter(|(_, (role,_))|*role==Role::Bird)
            .all(|(id,_)|birds.get(id).and_then(|bird|bird.strictly_disjoint_sphere(from,by,radius))==Some(true)))
    }
    pub(super) fn a1_cold_transaction_nonplayer_clear(
        &self,stage:&Stage,actor:LevelSpawnPlayer,
        birds:&HashMap<u32,super::uc1_jungle_pickup_birds::Envelope>,
        shapes:&[[crate::uc1_player_graph::GroundCollisionWorldSweep;2]],
        supports:[crate::uc1_player_graph::GroundCollisionSupportQuery;2],
    )->Option<bool>{
        use glam::Vec3;
        let expected=self.required.as_ref()?;
        if birds.len()!=3 || shapes.is_empty() || shapes.len()>2 || !shapes.iter().all(|[lower,upper]|
            lower.delta==upper.delta && upper.sphere_center==[
                lower.sphere_center[0],lower.sphere_center[1]+0.75,lower.sphere_center[2]])
            || !shapes.iter().flatten().copied().all(|q| q.probe.query_word==914 && q.probe.radius==0.5
                && q.probe.tolerance==0.001 && q.probe.surface_filter()==(0x400,0))
            || !supports.iter().all(|q|q.probe.query_word==786 && q.probe.radius==0.1
                && q.probe.tolerance==0. && q.probe.surface_filter()==(0,0)
                && Vec3::from_array(q.delta)==Vec3::NEG_Y*0.4)
        {return None;}
        for (from,by,margin) in shapes.iter().flatten().copied().map(|q|(q.sphere_center,q.delta,0.512))
            .chain(supports.into_iter().map(|q|(q.origin,q.delta,0.12))) {
            let [from,by]=[from,by].map(Vec3::from_array);
            if !self.known_foreground_bound_expanded(stage,actor,from,by,margin)?
                || expected.iter().filter(|(_, (role,_))|*role==Role::Bird)
                    .any(|(id,_)|birds.get(id)
                        .and_then(|bird|bird.strictly_disjoint_sphere(from,by,margin))!=Some(true))
            {return Some(false);}
        }
        Some(true)
    }
    pub(super) fn crest_shaped_nonplayer_bodies_clear(
        &self,stage:&Stage,actor:LevelSpawnPlayer,
        birds:&HashMap<u32,super::uc1_jungle_pickup_birds::Envelope>,
        world:[crate::uc1_player_graph::GroundCollisionWorldSweep;2],
        support:[crate::uc1_player_graph::GroundCollisionSupportQuery;2],
    )->Option<bool>{
        use glam::Vec3;
        let slots=world.map(|q|(Vec3::from_array(q.sphere_center),Vec3::from_array(q.delta)));
        let supports=support.map(|q|(Vec3::from_array(q.origin),Vec3::from_array(q.delta)));
        if !world.iter().all(|q|q.probe.query_word==914 && q.probe.surface_filter()==(0x400,0)
            && q.probe.radius==0.5 && q.probe.tolerance==0.001)
            || !support.iter().all(|q|q.probe.query_word==786 && q.probe.surface_filter()==(0,0)
                && q.probe.radius==0.1 && q.probe.tolerance==0.)
            || slots[0].1!=slots[1].1 || slots[1].0!=slots[0].0+0.75*Vec3::Y
            || supports[1].0!=supports[0].0+slots[0].1
            || supports[0].1!=Vec3::NEG_Y*0.4 || supports[1].1!=supports[0].1 || birds.len()!=3
        {return None;}
        let expected=self.required.as_ref()?;
        for ((from,delta),radius) in slots.into_iter().map(|q|(q,0.512))
            .chain(supports.into_iter().map(|q|(q,0.12))){
            if !self.known_foreground_bound_expanded(stage,actor,from,delta,radius)?
                || expected.iter().any(|(&id,(role,_))|*role==Role::Bird
                    && birds.get(&id).and_then(|v|v.strictly_disjoint_sphere(from,delta,radius))!=Some(true))
            {return Some(false);}
        }
        Some(true)
    }
}

impl Scope {
    pub(super) fn a1_held_secondary_nonplayer_clear(
        &self,stage:&Stage,actor:LevelSpawnPlayer,
        birds:&HashMap<u32,super::uc1_jungle_pickup_birds::Envelope>,
        pairs:[[crate::uc1_player_graph::GroundCollisionWorldSweep;2];2],
    )->Option<bool>{
        use glam::Vec3;
        let expected=self.required.as_ref()?;
        let original=pairs[0][0];
        if birds.len()!=3 || original.delta!=[0.,-0.5,0.]
            || !pairs.into_iter().all(|[a,b]|a.delta==b.delta
                && b.sphere_center==[a.sphere_center[0],a.sphere_center[1]+0.75,a.sphere_center[2]]
                && a.probe==b.probe && a.probe==original.probe)
            || original.probe.query_word!=786 || original.probe.surface_filter()!=(0x400,0)
            || original.probe.radius!=0.5 || original.probe.tolerance!=0.001
        {return None;}
        for q in pairs.into_iter().flatten() {
            let [from,by]=[q.sphere_center,q.delta].map(Vec3::from_array);
            let radius=0.512;
            if !self.known_foreground_bound_expanded(stage,actor,from,by,radius)?
                || expected.iter().filter(|(_, (role,_))|*role==Role::Bird)
                    .any(|(id,_)|birds.get(id)
                        .and_then(|bird|bird.strictly_disjoint_sphere(from,by,radius))!=Some(true))
            {return Some(false);}
        }
        Some(true)
    }
}
