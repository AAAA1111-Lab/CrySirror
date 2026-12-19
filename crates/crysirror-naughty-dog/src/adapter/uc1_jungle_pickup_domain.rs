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
        Some(stage.ground.uc1_foreground_all_native_faces_disjoint(from,delta,0.12,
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
