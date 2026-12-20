// SPDX-License-Identifier: MPL-2.0
//! BCAS20024 A0 direct Continue source/foreground census.
//! Independent of locomotion, support reduction, pickup and rendering.
use super::{LevelSpawnPlayer, Stage, sid};
use crate::{dc::Dc,mesh::Loaded,script,uc1_region,
    uc1_camera::background::Background};
use anyhow::{Result,ensure};
use glam::Vec3;
use crate::uc1_player_graph::{GroundCollisionMove,GroundSupportState};
use crate::trigger::Region;

const SOURCE:[&str;8]=[
    "jungle-a-0","jungle-a-0-ingame","jungle-a-1","jungle-a-1-ingame",
    "world-1","world-1-ingame","sky-jungle","sky-jungle-ingame",
];

/// The compatibility walker reports what this one bounded physical
/// host frame actually did. This is only a region-history receipt;
/// it never certifies native OldPlayer velocity or terrain support.
#[derive(Clone, Copy)]
pub(super) struct GroundCatchup {
    from: Vec3,
    translated: Vec3,
}

impl GroundCatchup {
    pub(super) fn observe(from:Vec3,translated:Vec3,command:Vec3,seconds:f32)->Option<Self> {
        let moved=translated-from;
        let contained=|did:f32,wanted:f32|did.abs()<=wanted.abs()+0.00001
            && (did==0. || did.signum()==wanted.signum());
        (seconds==0.1 && from.is_finite() && translated.is_finite() && command.is_finite()
            && command.y==0. && moved.y==0. && (0.4..=0.60001).contains(&command.length())
            && contained(moved.x,command.x) && contained(moved.z,command.z))
            .then_some(Self{from,translated})
    }

    fn covers(self,from:Vec3,to:Vec3)->bool {
        from==self.from && to.x==self.translated.x && to.z==self.translated.z
            && (to.y-self.translated.y).abs()<0.05
    }
}

/// One support receiver tick only. The host can otherwise ask the
/// rejected point floor at the start of the very next physics tick.
#[derive(Clone, Copy)]
pub(super) struct EstablishedMove {
    owner:LevelSpawnPlayer,
    incarnation:u64,
    root:Vec3,
    at_ms:u64,
}

impl EstablishedMove {
    pub(super) fn publish(owner:LevelSpawnPlayer,incarnation:u64,root:Vec3,at_ms:u64)->Self {
        Self{owner,incarnation,root,at_ms}
    }
    pub(super) fn belongs(self,owner:LevelSpawnPlayer,incarnation:u64,root:Vec3,now_ms:u64)->bool {
        self.owner==owner && self.incarnation==incarnation && self.root==root
            && now_ms.checked_sub(self.at_ms).is_some_and(|elapsed| (1..=32).contains(&elapsed))
    }
}

#[derive(Default)]
pub(super) struct WorldScope {
    pub(super) east_move_support:Option<EstablishedMove>,
    levels:[Option<Background>;8],
    climb_sources:[Option<EastClimbSources>;8],
    unsafe_regions:Vec<Region>,
    spawners:std::collections::HashMap<u32,(usize,super::SpawnerRecord)>,
    actor_bounds:Option<std::collections::HashMap<u32,super::uc1_jungle_pickup_birds::Envelope>>,
    a1_domain:super::uc1_jungle_pickup_domain::Scope,
    same_player:Option<LevelSpawnPlayer>,
    prior_foot:Option<Vec3>,
    early_feet:Vec<Vec3>,
    denied:bool,
}

/// Raw FEATURE_DB_2 edge windows and the only adjacent installed
/// fixed-rope root. This does not use the compatibility climb registry's
/// less complete choice of mounted PAK or currently drawable objects.
struct EastClimbSources {
    edges: Vec<crate::collision::Edge>,
    rope_min_x: Option<f32>,
}

impl EastClimbSources {
    fn load(index:usize, p:&Loaded)->Result<Self> {
        let mut edges=Vec::new();
        for row in p.directory.items.iter().filter(|i|i.kind=="FEATURE_DB_2") {
            edges.extend(crate::collision::feature_db(p,row.payload_offset as usize)?.edges);
        }
        ensure!(edges.len()==match index {1=>76,3=>455,_=>0},
            "A0 original competing feature census changed");
        let mut rope_min_x=None;
        let mut count=0;
        for row in p.directory.items.iter().filter(|i|i.kind=="SPLINE_TABLE") {
            let at=row.payload_offset as usize;
            let n=p.u32(at)?;
            ensure!(n<=9,"unexpected A0 source spline span");
            count+=n;
            for i in 0..n as usize {
                let a=at+4+i*20;
                let props=p.u32(a+12)? as usize;
                if props==0 {continue;}
                ensure!(props<=16,"unexpected original spline property table");
                let base=p.ptr(a+16)?;
                for j in 0..props {
                    let at=base+j*12;
                    if p.u32(at)?!=sid("type") {continue;}
                    let type_id=match p.u32(at+4)? {
                        1=>p.u32(at+8)?,
                        3=>{
                            let off=p.ptr(at+8)?;
                            let label=p.data.get(off..).ok_or_else(||anyhow::anyhow!("bad spline type name"))?;
                            let n=label.iter().take(128).position(|&c|c==0)
                                .ok_or_else(||anyhow::anyhow!("bad spline type label"))?;
                            crate::dc::sid_bytes(&label[..n])
                        }
                        _=>anyhow::bail!("unsupported original spline type field"),
                    };
                    if type_id!=0x7093_5cee {continue;}
                    ensure!(index==3 && rope_min_x.is_none() && p.u32(a+8)?==0x5f14_a6b2
                        && p.u32(a)?==5,"unexpected fixed-rope competitor");
                    let base=p.ptr(a+4)?;
                    let (mut lo,mut hi)=(f32::INFINITY,f32::NEG_INFINITY);
                    for j in 0..5 {
                        let x=p.f32(base+j*16)?;
                        ensure!(x.is_finite(),"nonfinite stock rope");
                        lo=lo.min(x); hi=hi.max(x);
                    }
                    // Original clamped Catmull controls: negative basis
                    // weights cannot extend either side by a whole span.
                    rope_min_x=Some(lo-(hi-lo));
                }
            }
        }
        ensure!(count==if index==3{9}else{0} && rope_min_x.is_some()==(index==3),
            "A0 fixed-rope source coverage changed");
        Ok(Self{edges,rope_min_x})
    }
}

impl WorldScope {
    pub(super) fn covers(name:&str)->bool { SOURCE.contains(&name) }
    pub(super) fn loaded_exactly(names:&std::collections::HashSet<String>)->bool {
        names.len()==SOURCE.len() && SOURCE.iter().all(|name|names.contains(*name))
    }

    pub(super) fn load(&mut self,name:&str,loaded:&Loaded,origin:Vec3)->Result<()> {
        let result=self.load_checked(name,loaded,origin);
        self.denied |= result.is_err();
        result
    }

    fn load_checked(&mut self,name:&str,loaded:&Loaded,origin:Vec3)->Result<()> {
        ensure!(origin==Vec3::ZERO,"noncanonical A0 scope origin");
        let index=SOURCE.iter().position(|item|*item==name)
            .ok_or_else(||anyhow::anyhow!("unknown A0 scope source package"))?;
        ensure!(self.levels[index].is_none(),"duplicate original A0 scope package");
        let kind_count=|kind:&str|loaded.directory.items.iter().filter(|item|item.kind==kind).count();
        if [2,3].contains(&index) { self.a1_domain.load(name,loaded)?; }
        let ingame=index%2==1;
        ensure!(kind_count("SPAWNER_GROUP")==usize::from(ingame)
            && kind_count("REGION_TREE")==usize::from(ingame)
            && kind_count("COLLISION_DATA_FOREGROUND")==0,
            "A0 mounted producer schema changed");
        let expected=match index {1=>10,3=>100,7=>1,_=>0};
        let mut records=Vec::new();
        for row in loaded.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP") {
            let group=row.payload_offset as usize;
            ensure!(loaded.u32(group+0x10)? as usize==expected,"mounted A0 role list count");
            let parsed=crate::scene::spawner_records(loaded,group)?;
            ensure!(parsed.len()==expected,"incomplete original role identities");
            if index==3 {
                ensure!(super::uc1_jungle_crate::authored_source(loaded,group)?
                    && super::uc1_jungle_rubble::authored_source(loaded,group)?,
                    "adjacent A1 cold prop constructor changed");
            }
            for (i,source) in parsed.iter().enumerate() {
                let raw=group+0x18+0x70*i;
                if index==3 && matches!(source.process_type,0xb02f_b173|0xe2b0_46b4) {
                    let n=(loaded.u32(raw+0x68)?&0xffff) as usize;
                    ensure!((1..=128).contains(&n),"manual-only A1 enemy gate");
                    let args=loaded.ptr(raw+0x6c)?;
                    let mut disabled=false;
                    for j in 0..n {
                        disabled |= loaded.u32(args+12*j)?==0xbe92_d858
                            && loaded.u32(args+12*j+8)?==0xa1a9_d6e9;
                    }
                    ensure!(disabled,"unexpected original automatically born A1 enemy");
                }
                if index==1 {
                    let expect=match source.name.as_str() {
                        "continue-player-statue-1"|"continue-camera-statue-1"=>0x1b7c_cea4,
                        "jungle-gate-9"=>0x2b80_cc44,
                        "doorlock-1"=>0x14eb_6551,
                        "cutscene-base-169"=>0x072c_e89e,
                        "hero-parachute-hungup-fma-1"=>0x7b7e_079a,
                        "treasure-58"|"treasure-59"|"treasure-60"=>0x67a8_2b28,
                        "pickup-pistol-semi-a-9"=>0x262e_333b,
                        _=>anyhow::bail!("unknown A0 original object"),
                    };
                    ensure!(source.process_type==expect,"unknown original A0 object class");
                }
            }
            records.extend(parsed);
        }
        ensure!(records.len()==expected,"missing raw A0 role records");
        for source in records {
            ensure!(source.parent.is_none(),"unexpected parented source role");
            if index==7 {
                ensure!(source.name=="part-planecrash-smoke-5" && source.process_type==0xa51c_3c09
                    && source.art_group.as_deref()==Some("part-spawner"),"unknown sky role");
            }
            ensure!(self.spawners.insert(sid(&source.name),(index,source)).is_none(),
                "duplicate mounted world role");
        }
        let mut dc=Dc::default();
        dc.uc1=true;
        for tree in loaded.directory.items.iter().filter(|i|i.kind=="REGION_TREE") {
            for raw in uc1_region::regions(loaded,tree.payload_offset as usize)? {
                let mut unknown=raw.region.state_script.is_some();
                for at in raw.callbacks.into_iter().flatten() {
                    let lambda=uc1_region::lambda(&mut dc,loaded,at)?;
                    let (statics,code)=script::lambda_code(&dc,lambda)?;
                    unknown |= !super::uc1_jungle_pickup_regions::sound_only(&dc,statics,&code);
                }
                if unknown {self.unsafe_regions.push(raw.region);}
            }
        }
        self.levels[index]=Some(Background::read(loaded,origin)?);
        // Loss of an independent jump source must not reject ordinary
        // collision/pickup wrappers that were already verified.
        self.climb_sources[index]=EastClimbSources::load(index,loaded).ok();
        Ok(())
    }

    pub(super) fn needs_actors(&self)->bool {
        !self.denied && self.actor_bounds.is_none() && self.levels.iter().all(Option::is_some)
    }

    /// Exact art-based coverage for background-adjacent A1 roles that
    /// stay conceived but don't publish foreground into the A0 host.
    /// Only untouched authored state is covered; a live animation or
    /// physical registration needs that actor's current receiver.
    pub(super) fn prepare_actors(&mut self,
        load:impl Fn(&str)->Result<Loaded>,
    )->Result<()> {
        let prep=(|| -> Result<()> {
            if self.actor_bounds.is_some() || self.spawners.len()!=111 {
                anyhow::bail!("A0 source roles incomplete or already resolved");
            }
            for label in ["hero-parachute-hungup-fma","treasure-cs","fish"] {
                let p=load(label)?;
                ensure!(crate::collision::uc1_empty_foreground_descriptor(&p),
                    "A0 source art does not own an empty registered collision: {label}");
            }
            let mut domain=self.a1_domain.load_wildlife(|path|{
                let stem=path.strip_suffix(".pak")
                    .ok_or_else(||anyhow::anyhow!("original wildlife pack suffix"))?;
                load(stem)
            })?;
            for (label,art,rubble) in [
                (super::uc1_jungle_crate::NAME,super::uc1_jungle_crate::ART,false),
                (super::uc1_jungle_rubble::NAME,super::uc1_jungle_rubble::ART,true),
            ] {
                let id=sid(label);
                let (3,row)=self.spawners.get(&id).ok_or_else(||anyhow::anyhow!("missing A1 static role {label}"))?
                    else{anyhow::bail!("A1 static role registered in the wrong level")};
                let pak=load(art)?;
                let rig=crate::skeleton::of_package(&pak)?
                    .ok_or_else(||anyhow::anyhow!("A1 original static prop skeleton"))?;
                let (geometry,palette)=if rubble {
                    let wall=super::uc1_jungle_rubble::Mount::read(&pak,&rig)?;
                    (wall.intact,wall.pose.palette)
                }else{
                    let pieces=super::uc1_jungle_crate::pieces(&pak)?;
                    // The crate's root bind-space property is a unit
                    // SimpleActor with no animated collision palette.
                    (super::uc1_bound_prop_collision(&rig,pieces)?,vec![glam::Mat4::IDENTITY])
                };
                let root=glam::Mat4::from_rotation_translation(
                    glam::Quat::from_array(row.rotation),row.position.into());
                let (mut lo,mut hi)=(Vec3::splat(f32::INFINITY),Vec3::splat(f32::NEG_INFINITY));
                for part in geometry {
                    let joint=part.joint.and_then(|j|palette.get(j)).copied()
                        .ok_or_else(||anyhow::anyhow!("A1 exact cold static palette gap"))?;
                    let mat=root*joint;
                    for tri in part.triangles {
                        for v in tri.vertices {
                            let p=mat.transform_point3(v);
                            ensure!(p.is_finite(),"bad A1 original static bound");
                            lo=lo.min(p);hi=hi.max(p);
                        }
                    }
                }
                ensure!(lo.is_finite()&&hi.is_finite()&&lo.cmple(hi).all(),"missing A1 raw static faces");
                domain.insert(id,super::uc1_jungle_pickup_birds::Envelope{lo,hi});
            }
            self.actor_bounds=Some(domain);
            Ok(())
        })();
        self.denied |= prep.is_err();
        prep
    }

    /// This cut concerns registered foreground and independent source
    /// roles at A0 introduction. Failed native body coverage is Unknown.
    pub(super) fn foreground_subset(&self,stage:&Stage,actor:LevelSpawnPlayer,
        from:Vec3,travel:Vec3,allow_known_empty_59:bool)->Option<()> {
        self.foreground_sphere_subset(stage,actor,from,travel,0.12,allow_known_empty_59)
    }

    fn foreground_sphere_subset(&self,stage:&Stage,actor:LevelSpawnPlayer,
        from:Vec3,travel:Vec3,radius:f32,allow_known_empty_59:bool)->Option<()> {
        if self.same_player!=Some(actor) || stage.current_player_component()!=Some(actor)
            || !stage.script_npcs.is_empty() || !stage.party_spawners.is_empty()
            || !stage.uc1_npc_controls.is_empty() || !stage.script_part_spawners.is_empty()
            || stage.visible.iter().any(|id|*id!=actor.spawner && *id!=sid("player")
                && ![sid("jungle-gate-9"),sid("doorlock-1")].contains(id)
                && !(allow_known_empty_59 && *id==sid("treasure-59")))
        {return None;}
        let ()=self.source_scope(stage)?;
        let bounds=self.actor_bounds.as_ref()?;
        let gate=[sid("jungle-gate-9"),sid("doorlock-1")];
        let mut fg=[0;2];
        for (at,id) in gate.into_iter().enumerate() {
            let [entity]=stage.entities.get(&id)?.as_slice() else{return None;};
            if !stage.visible.contains(&id) || !stage.object_navigation.owns(id,*entity) {
                return None;
            }
            fg[at]=*entity;
        }
        if !stage.ground.uc1_foreground_all_native_faces_disjoint(
            from,travel,radius,|entity|fg.contains(&entity))
        {return None;}
        for (&id,envelope) in bounds {
            if stage.visible.contains(&id) || stage.animations.contains_key(&id)
                || envelope.strictly_disjoint_sphere(from,travel,radius)!=Some(true)
            {return None;}
        }
        // Regions and authored task managers are the only original
        // external spawn/mutation source for the manual Pirate/Warrior
        // roles and resting WeaponPickup bodies. The latter's +128
        // stays nil unless the explicit 6131C8 physicalize command runs.
        // This rejects any newly observed role at runtime as well.
        for (&id,(index,row)) in &self.spawners {
            if gate.contains(&id) || id==actor.spawner {continue;}
            if *index==3 || row.name=="pickup-pistol-semi-a-9" {
                if stage.visible.contains(&id) || stage.animations.contains_key(&id)
                    || stage.entities.get(&id).is_some_and(|owners|owners.iter()
                        .any(|&entity|stage.ground.body_transform(entity).is_some()))
                {return None;}
            }
        }
        Some(())
    }

    pub(super) fn foot_sample(&mut self,stage:&Stage,actor:LevelSpawnPlayer,root:Vec3,
        catchup:Option<GroundCatchup>)->Option<()> {
        if self.denied{return None;}
        if stage.current_player_component()!=Some(actor) || !root.is_finite()
            || self.same_player.is_some_and(|old|old!=actor)
        {self.denied=true;return None;}
        self.same_player=Some(actor);
        if self.levels.iter().any(Option::is_none) {
            // Preserve actual early samples until all original region
            // owners are resident. A timeout is unresolved, not empty.
            if self.early_feet.len()==256 {self.denied=true;}else{
                self.early_feet.push(root);
            }
            return None;
        }
        let previous=self.prior_foot;
        let touched=|from,to|self.unsafe_regions.iter().find(|region|
            region.flags&1==0 && (region.categories.is_empty() || region.categories.contains(&sid("player")))
            && region.shapes.iter().any(|shape|super::uc1_jungle_pickup_regions::touches(shape,from,to)));
        let mut prior=previous;
        let history=self.early_feet.drain(..).map(|feet|(feet,None));
        for (new,observed) in history.chain([(root,catchup)]){
            let from=prior.unwrap_or(new);
            let crossing=touched(from,new);
            if ((new-from).length()>0.40 && !observed.is_some_and(|r|r.covers(from,new)))
                || crossing.is_some() {
                #[cfg(test)]
                if std::env::var_os("ND_TEST_UC1_A0_EAST_SUPPORT_FOREGROUND").is_some() {
                    eprintln!("East source history refused {from} → {new}, distance {}, region {:?}",(new-from).length(),
                        crossing.map(|r|&r.name));
                }
                self.denied=true;
                return None;
            }
            prior=Some(new);
        }
        self.prior_foot=prior;
        Some(())
    }

    pub(super) fn source_scope(&self,stage:&Stage)->Option<()> {
        if self.denied || self.levels.iter().any(Option::is_none) || self.spawners.len()!=111 {
            return None;
        }
        for (&name,live) in &stage.spawners {
            let Some((_,source))=self.spawners.get(&name) else {
                #[cfg(test)]
                if std::env::var_os("ND_TEST_UC1_A0_EAST_SUPPORT_FOREGROUND").is_some() {
                    eprintln!("East source has unexpected live spawner {}",live.name);
                }
                return None;
            };
            if source.name!=live.name || source.process_type!=live.process_type
                || source.position!=live.position || source.rotation!=live.rotation
            {
                #[cfg(test)]
                if std::env::var_os("ND_TEST_UC1_A0_EAST_SUPPORT_FOREGROUND").is_some() {
                    eprintln!("East source changed original {} record {}, transform {:?}/{:?} → {:?}/{:?}",
                        source.name,live.name,source.position,source.rotation,live.position,live.rotation);
                }
                return None;
            }
        }
        Some(())
    }

    /// The early A0 heightfield handoff does not use the first
    /// single-ray center floor. Apply the original established-primary
    /// support-vote only to the actual scoped Move segment, with the
    /// preceding owned face positively confirmed. Neither query
    /// translates Drake or provides an original horizontal solver.
    pub(super) fn east_established_support(&self,stage:&Stage,actor:LevelSpawnPlayer,
        before:Vec3,after:Vec3,queued:&[serde_json::Value])->Result<Option<GroundSupportState>>{
        use crate::uc1_player_graph::GroundSupportHit;
        let move_delta=after-before;
        if self.prior_foot!=Some(before) || self.same_player!=Some(actor)
            || !before.is_finite() || !after.is_finite()
            || move_delta.y!=0. || !(0. ..=0.4).contains(&move_delta.length()) || before==after
            || !self.early_feet.is_empty()
            || self.unsafe_regions.iter().any(|region|
                region.flags&1==0 && (region.categories.is_empty() || region.categories.contains(&sid("player")))
                && region.shapes.iter().any(|s|super::uc1_jungle_pickup_regions::touches(s,before,after)))
        {return Ok(None);}
        let known_empty_treasure=super::uc1_jungle_treasure_receiver::live(stage).is_some();
        let mut guarded=[actor.entity,0,0,0];
        for (i,name) in ["jungle-gate-9","doorlock-1"].into_iter().enumerate() {
            let Some([entity])=stage.entities.get(&sid(name)).map(Vec::as_slice)
                else{return Ok(None);};
            guarded[1+i]=*entity;
        }
        if let Some(treasure)=super::uc1_jungle_treasure_receiver::live(stage) {
            guarded[3]=treasure.weak.entity;
        }
        // Queued world changes are not yet seen by the mounted physics
        // records. No stale actor or foreground shape participates.
        if queued.iter().any(|issue|issue["op"]=="clear" || issue["op"]=="spawn"
            || issue["id"].as_u64().is_some_and(|id|guarded.contains(&(id as u32))
                && matches!(issue["op"].as_str(),Some("set_transform"|"set_node_pose"|"set_parent"|
                    "set_animation"|"set_visible"|"set_physics"|"despawn"))))
        {return Ok(None);}
        let Some(main)=self.levels[0].as_ref() else{return Ok(None);};
        let mut vote=GroundSupportState::native_birth(false);
        for endpoint in [before,after] {
            let Some(packet)=GroundCollisionMove::support_at(endpoint.to_array(),true) else{return Ok(None);};
            let Some((fraction,normal,pat))=main.a0_east_established_contact(packet)? else{return Ok(None);};
            for level in &self.levels[1..] {
                let Some(level)=level.as_ref() else{return Ok(None);};
                if !level.is_clear_of_established_primary_prefix(packet,fraction)? {return Ok(None);}
            }
            if self.foreground_subset(stage,actor,packet.origin.into(),packet.delta.into(),
                known_empty_treasure).is_none() || vote.accept_primary(Some(GroundSupportHit {
                    native_pat:pat.into(),normal_y:f32::from(normal[1])/32768.,
                })).is_some()
            {return Ok(None);}
        }
        Ok(Some(vote))
    }

    /// A planted A0 lip support vote; no world step, velocity or
    /// standstill inferred. Both possible preceding +134 values must
    /// independently lead to the same admission on the closed world.
    pub(super) fn eastern_climb_plant_support(&self,stage:&Stage,actor:LevelSpawnPlayer,
        feet:Vec3)->Result<Option<[[f32;2];2]>> {
        if self.prior_foot!=Some(feet) || self.same_player!=Some(actor)
            || stage.current_player_component()!=Some(actor)
        {return Ok(None);}
        self.east_ordinary_first_body_votes(stage,actor,feet)
    }

    #[cfg(test)]
    fn east_pool16_body_scope(&self,stage:&Stage,actor:LevelSpawnPlayer,
        before:Vec3,after:Vec3,queued:&[serde_json::Value])->bool {
        if self.prior_foot!=Some(before) || self.same_player!=Some(actor)
            || stage.current_player_component()!=Some(actor) || !after.is_finite()
            || (after-before).length()>0.05 || after.y<=before.y
            || self.unsafe_regions.iter().any(|region|region.flags&1==0
                && (region.categories.is_empty() || region.categories.contains(&sid("player")))
                && region.shapes.iter().any(|shape|
                    super::uc1_jungle_pickup_regions::touches(shape,before,after)))
            || queued.iter().any(|command|matches!(command["op"].as_str(),
                Some("clear"|"spawn"|"despawn"|"set_physics"|"set_transform"|"set_parent")))
        {return false;}
        true
    }

    #[cfg(test)]
    pub(super) fn east_first_pool16_body_support(&self,stage:&Stage,actor:LevelSpawnPlayer,
        before:Vec3,after:Vec3,queued:&[serde_json::Value])->Result<Option<[[f32;2];2]>> {
        if !self.east_pool16_body_scope(stage,actor,before,after,queued) {return Ok(None);}
        self.east_ordinary_first_body_votes(stage,actor,after)
    }

    /// Distinguish an actual established-query miss from the absence of
    /// our one known positive face. This reports the following exact
    /// source request; it does not pretend the following solver ran.
    #[cfg(test)]
    pub(super) fn east_pool16_established_primary_miss(&self,stage:&Stage,actor:LevelSpawnPlayer,
        before:Vec3,after:Vec3,queued:&[serde_json::Value])->Result<Option<[f32;3]>> {
        if !self.east_pool16_body_scope(stage,actor,before,after,queued) {return Ok(None);}
        let Some(q)=GroundCollisionMove::support_at(after.to_array(),true) else{return Ok(None);};
        for level in &self.levels {
            let Some(level)=level.as_ref() else{return Ok(None);};
            if !level.is_clear_of_established_primary_prefix(q,1.0)? {return Ok(None);}
        }
        let allow_treasure=super::uc1_jungle_treasure_receiver::live(stage).is_some();
        if self.foreground_subset(stage,actor,q.origin.into(),q.delta.into(),allow_treasure).is_none() {
            return Ok(None);
        }
        let mut state=GroundSupportState::native_birth(false);
        let Some(drop)=state.accept_primary(None) else{return Ok(None);};
        // Both original r10=1 shape centers need current role closure.
        // No secondary background contact/final support is guessed.
        for height in [0.5,1.25] {
            if self.foreground_sphere_subset(stage,actor,after+Vec3::Y*height,
                drop.into(),0.52,allow_treasure).is_none()
            {return Ok(None);}
        }
        Ok(Some(drop))
    }

    /// Complete the first real missed-primary frame only. The same
    /// restored Stage/registered body, all background wrappers and both
    /// current foreground envelopes must cover each native worker batch.
    #[cfg(test)]
    pub(super) fn east_pool16_solve_first_drop(&self,stage:&Stage,actor:LevelSpawnPlayer,
        before:Vec3,after:Vec3,queued:&[serde_json::Value])->Result<Option<([f32;3],bool)>> {
        use crate::uc1_player_graph::GroundDropZeroRetry;
        if !self.east_pool16_body_scope(stage,actor,before,after,queued) {return Ok(None);}
        let Some(delta)=self.east_pool16_warm_rejection(stage,actor,after)?else{return Ok(None);};
        let Some(main)=self.levels.first().and_then(Option::as_ref)else{return Ok(None);};
        let Some([lower,upper])=main.a0_drop_first_zero_rows(after)?else{return Ok(None);};
        let Some(retry)=GroundDropZeroRetry::from_reduced(after.to_array(),[0.;2],lower,upper)
        else{return Ok(None);};
        let treasure=super::uc1_jungle_treasure_receiver::live(stage).is_some();
        let init=after+Vec3::Y*0.5;
        let again=Vec3::from_array(retry.lower_center);
        let original=Vec3::from_array(delta);
        let residual=Vec3::from_array(retry.delta);
        for (first,by) in [(init,original),(init+Vec3::Y*0.75,original),
            (again,residual),(again+Vec3::Y*0.75,residual)]
        {
            if self.foreground_sphere_subset(stage,actor,first,by,0.52,treasure).is_none() {
                return Ok(None);
            }
            for level in &self.levels[1..] {
                let Some(level)=level.as_ref()else{return Ok(None);};
                if !level.a0_drop_entire_other_shape_clear(first,by)? {return Ok(None);}
            }
        }
        if !main.a0_drop_second_lower_separates(again,residual)?
            || !main.a0_drop_entire_other_shape_clear(again+Vec3::Y*0.75,residual)?
        {return Ok(None);}
        let movement=retry.after_certified_double_miss();
        let mut state=GroundSupportState::native_birth(false);
        state.accept_primary(None);
        if !state.accept_drop(movement) {return Ok(None);}
        Ok(Some((movement,state.supported)))
    }

    /// The same already-owned Pool16 frame may reach the other
    /// native 2DE8F8 branch as the stock clip rises. Verify all live
    /// registrations for both initial swept slots AND retry slots
    /// independently. This is only a retained next request: neither
    /// retry receipt nor support/root publication is asserted.
    #[cfg(test)]
    pub(super) fn east_pool16_prepare_late_lower(&self,stage:&Stage,actor:LevelSpawnPlayer,
        before:Vec3,after:Vec3,queued:&[serde_json::Value])
        ->Result<Option<crate::uc1_player_graph::GroundDropZeroRetry>>
    {
        use crate::uc1_player_graph::GroundDropZeroRetry;
        if !self.east_pool16_body_scope(stage,actor,before,after,queued) {return Ok(None);}
        let Some(delta)=self.east_pool16_warm_rejection(stage,actor,after)?else{return Ok(None);};
        let Some(main)=self.levels.first().and_then(Option::as_ref)else{return Ok(None);};
        let Some(lower)=main.a0_drop_initial_lower_precedes_upper(after)?else{return Ok(None);};
        let Some(retry)=GroundDropZeroRetry::from_certified_upper_nonzero(after.to_array(),lower)
        else{return Ok(None);};
        let treasure=super::uc1_jungle_treasure_receiver::live(stage).is_some();
        let initial=after+Vec3::Y*0.5;
        let retried:Vec3=retry.lower_center.into();
        for (root,delta) in [(initial,Vec3::from_array(delta)),(retried,Vec3::from_array(retry.delta))] {
            for center in [root,root+Vec3::Y*0.75] {
                if self.foreground_sphere_subset(stage,actor,center,delta,0.52,treasure).is_none() {
                    return Ok(None);
                }
                for level in &self.levels[1..] {
                    let Some(level)=level.as_ref()else{return Ok(None);};
                    if !level.a0_drop_entire_other_shape_clear(center,delta)?{return Ok(None);}
                }
            }
        }
        Ok(Some(retry))
    }

    /// Ambiguous local stock lower face ordering may still own the
    /// same support bit and no +0 change. Close both alternative
    /// packets independently; never report one displacement/winner
    /// as the native answer. Both queries must be true no-row cuts.
    #[cfg(test)]
    pub(super) fn east_pool16_late_lower_unsupported_consensus(&self,stage:&Stage,actor:LevelSpawnPlayer,
        before:Vec3,after:Vec3,queued:&[serde_json::Value])->Result<Option<[f32;2]>>
    {
        use crate::uc1_player_graph::GroundDropZeroRetry;
        if !self.east_pool16_body_scope(stage,actor,before,after,queued) {return Ok(None);}
        let Some(delta)=self.east_pool16_warm_rejection(stage,actor,after)?else{return Ok(None);};
        let Some(main)=self.levels.first().and_then(Option::as_ref)else{return Ok(None);};
        let Some(rows)=main.a0_drop_initial_lower_possible_parents(after)?else{return Ok(None);};
        if !(2..=3).contains(&rows.len()) {return Ok(None);}
        let initial=after+Vec3::Y*0.5;
        let treasure=super::uc1_jungle_treasure_receiver::live(stage).is_some();
        let mut bounds=[f32::INFINITY,0f32];
        for (_,row) in rows {
            if row.surface!=3 || f32::from(row.normal_q15[1])/32768.>=0.4 {return Ok(None);}
            let Some(retry)=GroundDropZeroRetry::from_certified_upper_nonzero(after.to_array(),row)
            else{return Ok(None);};
            let center:Vec3=retry.lower_center.into();
            let projected:Vec3=retry.delta.into();
            for (base,delta) in [(initial,Vec3::from_array(delta)),(center,projected)] {
                for from in [base,base+Vec3::Y*0.75] {
                    if self.foreground_sphere_subset(stage,actor,from,delta,0.52,treasure).is_none() {
                        return Ok(None);
                    }
                    for level in &self.levels[1..] {
                        let Some(level)=level.as_ref()else{return Ok(None);};
                        if !level.a0_drop_late_miss_at_endpoint(from,delta)?{return Ok(None);}
                    }
                }
            }
            if !main.a0_drop_late_miss_at_endpoint(center,projected)?
                || !main.a0_drop_late_miss_at_endpoint(center+Vec3::Y*0.75,projected)?
            {return Ok(None);}
            let result=retry.after_certified_double_miss();
            let mut state=GroundSupportState::native_birth(false);
            if state.accept_world_normal(row.normal_q15.map(|n|f32::from(n)/32768.),3)
                || state.accept_primary(None)!=Some([0.,-0.5,0.])
                || !state.accept_drop(result) || state.supported
            {return Ok(None);}
            let len=Vec3::from_array(result).length();
            bounds=[bounds[0].min(len),bounds[1].max(len)];
        }
        Ok(Some(bounds))
    }

    /// A later same-frame fallback contains two actual positive lower
    /// slots and a tiny final remainder. All other stage owners must
    /// still independently cover both new sweeps of each iteration.
    #[cfg(test)]
    pub(super) fn east_pool16_finish_late_lower(&self,stage:&Stage,actor:LevelSpawnPlayer,
        first:crate::uc1_player_graph::GroundDropZeroRetry)->Result<Option<([f32;3],bool)>>
    {
        let Some(main)=self.levels.first().and_then(Option::as_ref)else{return Ok(None);};
        let treasure=super::uc1_jungle_treasure_receiver::live(stage).is_some();
        let mut retry=first;
        for last in [false,true] {
            let start:Vec3=retry.lower_center.into();
            let delta:Vec3=retry.delta.into();
            let upper=start+Vec3::Y*0.75;
            if !main.a0_drop_entire_other_shape_clear(upper,delta)? {
                eprintln!("Pool16 later stock upper wrapper unresolved, last={last}, {upper} along {delta}");
                return Ok(None);
            }
            for center in [start,upper] {
                if self.foreground_sphere_subset(stage,actor,center,delta,0.52,treasure).is_none() {
                    eprintln!("Pool16 later live foreground exclusion unresolved, last={last}, {center} along {delta}");
                    return Ok(None);
                }
                for (i,level) in self.levels[1..].iter().enumerate() {
                    let Some(level)=level.as_ref()else{return Ok(None);};
                    if !level.a0_drop_entire_other_shape_clear(center,delta)? {
                        eprintln!("Pool16 later adjacent wrapper {} unresolved, last={last}, {center} along {delta}",i+1);
                        return Ok(None);
                    }
                }
            }
            if !last && main.a0_drop_late_miss_at_endpoint(start,delta)?
                && main.a0_drop_late_miss_at_endpoint(upper,delta)?
            {
                let motion=retry.after_certified_double_miss();
                let mut support=GroundSupportState::native_birth(false);
                support.accept_primary(None);
                if !support.accept_drop(motion) {return Ok(None);}
                return Ok(Some((motion,support.supported)));
            }
            let Some((row,center,fraction))=main.a0_drop_late_3155_retry(start,delta,last)?
            else{
                eprintln!("Pool16 later lower finite carrier unresolved, last={last}, {start} along {delta}");
                return Ok(None);
            };
            if !last {
                let Some(next)=retry.after_second_lower(row,fraction,center)else{
                    eprintln!("Pool16 later lower recenter rejected actual fraction {fraction}, row {row:?}");
                    return Ok(None);
                };
                retry=next;
            }else{
                let Some(motion)=retry.finish_on_tiny_third_lower(row,fraction)else{
                    eprintln!("Pool16 later lower finish rejected actual fraction {fraction}, row {row:?}");
                    return Ok(None);
                };
                let mut support=GroundSupportState::native_birth(false);
                support.accept_primary(None);
                if !support.accept_drop(motion) {return Ok(None);}
                return Ok(Some((motion,support.supported)));
            }
        }
        Ok(None)
    }

    /// Final original AP position has a cold primary miss and a
    /// separate *zero accepted displacement* fallback. Current weak
    /// foreground + every loaded wrapper must be closed for all three
    /// request packets. Do not write an analytical edge normal to +0.
    #[cfg(test)]
    pub(super) fn east_pool16_terminal_body(&self,stage:&Stage,actor:LevelSpawnPlayer,
        before:Vec3,after:Vec3,queued:&[serde_json::Value])->Result<Option<()>>
    {
        if !self.east_pool16_body_scope(stage,actor,before,after,queued) {return Ok(None);}
        let Some(main)=self.levels.first().and_then(Option::as_ref) else{return Ok(None);};
        let Some(cold)=GroundCollisionMove::support_at(after.to_array(),false) else{return Ok(None);};
        let allow_treasure=super::uc1_jungle_treasure_receiver::live(stage).is_some();
        if !main.a0_pool16_terminal_cold_miss(cold)?
            || self.foreground_subset(stage,actor,cold.origin.into(),cold.delta.into(),allow_treasure).is_none()
        {return Ok(None);}
        for level in &self.levels[1..] {
            let Some(level)=level.as_ref() else{return Ok(None);};
            if !level.is_clear_of_established_primary_prefix(cold,1.)? {return Ok(None);}
        }
        self.east_pool16_terminal_dual(stage,actor,after,allow_treasure)
    }

    /// The world update one tick later has identical registered XYZ
    /// but selects the established primary request. The real warm
    /// PAT3 hit rejects its support threshold; the same secondary
    /// proof follows without moving the root a second time.
    #[cfg(test)]
    pub(super) fn east_pool16_terminal_unchanged(&self,stage:&Stage,actor:LevelSpawnPlayer,
        root:Vec3,queued:&[serde_json::Value])->Result<Option<()>>
    {
        if self.prior_foot!=Some(root) || self.same_player!=Some(actor)
            || stage.current_player_component()!=Some(actor) || !root.is_finite()
            || self.unsafe_regions.iter().any(|region|region.flags&1==0
                && (region.categories.is_empty() || region.categories.contains(&sid("player")))
                && region.shapes.iter().any(|shape|
                    super::uc1_jungle_pickup_regions::touches(shape,root,root)))
            || queued.iter().any(|command|matches!(command["op"].as_str(),
                Some("clear"|"spawn"|"despawn"|"set_physics"|"set_transform"|"set_parent")))
            || self.east_pool16_warm_rejection(stage,actor,root)?!=Some([0.,-0.5,0.])
        {return Ok(None);}
        self.east_pool16_terminal_dual(stage,actor,root,
            super::uc1_jungle_treasure_receiver::live(stage).is_some())
    }

    #[cfg(test)]
    fn east_pool16_terminal_dual(&self,stage:&Stage,actor:LevelSpawnPlayer,
        after:Vec3,allow_treasure:bool)->Result<Option<()>>
    {
        use crate::uc1_player_graph::{ground_unadvanced_zero_drop,GroundUnadvancedDrop,
            select_ground_dual_contact_rows};
        let Some(main)=self.levels.first().and_then(Option::as_ref) else{return Ok(None);};
        let lower=after+Vec3::Y*0.5;
        let upper=lower+Vec3::Y*0.75;
        if !main.a0_pool16_terminal_upper_initial_clear(upper)? {return Ok(None);}
        let mut inbound=[0.,-0.5,0.];
        let down=[0.,-1.,0.];
        for iteration in 0..3 {
            let delta:Vec3=inbound.into();
            if iteration>0 && !main.a0_drop_late_miss_at_endpoint(upper,delta)? {return Ok(None);}
            for center in [lower,upper] {
                if self.foreground_sphere_subset(stage,actor,center,delta,0.52,allow_treasure).is_none() {
                    return Ok(None);
                }
                for other in &self.levels[1..] {
                    let Some(other)=other.as_ref() else{return Ok(None);};
                    if !other.a0_drop_late_miss_at_endpoint(center,delta)? {return Ok(None);}
                }
            }
            let Some((plate,edge))=main.a0_pool16_terminal_source(lower,delta)? else{return Ok(None);};
            if iteration<2 {
                if select_ground_dual_contact_rows(inbound,&[plate,edge])!=Some([Some(plate),None]) {
                    return Ok(None);
                }
                let Some(GroundUnadvancedDrop::Retry(next))=ground_unadvanced_zero_drop(
                    lower.to_array(),inbound,down,0.,plate) else{return Ok(None);};
                inbound=next;
            }else{
                if select_ground_dual_contact_rows(inbound,&[plate,edge])!=Some([Some(edge),None]) {
                    return Ok(None);
                }
                // The edge's Q15 projection can differ slightly from
                // original integer packing. Check a conservative cone
                // lying strictly away from both branch thresholds.
                // No one reconstructed retained normal is published.
                let n=Vec3::from_array(edge.normal_q15.map(|x|f32::from(x)/32768.));
                let projected=delta-n*n.dot(delta);
                if n.y<=0.6 || n.dot(delta)>=-0.3
                    || projected.try_normalize().is_none_or(|v|v.dot(Vec3::NEG_Y)>=-0.2)
                    || !matches!(ground_unadvanced_zero_drop(lower.to_array(),inbound,down,0.,edge),
                        Some(GroundUnadvancedDrop::Terminal{..}))
                {return Ok(None);}
            }
        }
        let mut state=GroundSupportState::native_birth(false);state.supported=false;
        if state.accept_primary(None)!=Some([0.,-0.5,0.]) || !state.accept_drop([0.;3]) || !state.supported {
            return Ok(None);
        }
        Ok(Some(()))
    }

    /// Warm can fail on an actual opposing collision as well as no row.
    /// Only the exact finite original rock face with normal.y < .4 is
    /// admitted as a material warm veto by this current scope.
    #[cfg(test)]
    fn east_pool16_warm_rejection(&self,stage:&Stage,actor:LevelSpawnPlayer,
        after:Vec3)->Result<Option<[f32;3]>> {
        use crate::uc1_player_graph::GroundSupportHit;
        let Some(main)=self.levels.first().and_then(Option::as_ref)else{return Ok(None);};
        let Some(query)=GroundCollisionMove::support_at(after.to_array(),true)else{return Ok(None);};
        let selected=main.a0_east_pool16_rock_primary_contact(query)?;
        let zero_pat3=selected.is_none() && main.a0_east_pool16_warm_zero_veto(query)?;
        if selected.is_none() && !zero_pat3 && !main.is_clear_of_established_primary_prefix(query,1.)? {
            return Ok(None);
        }
        for level in &self.levels[1..] {
            let Some(level)=level.as_ref()else{return Ok(None);};
            if !level.is_clear_of_established_primary_prefix(query,selected.map_or(
                if zero_pat3{0.}else{1.},|row|row.0))?
            {return Ok(None);}
        }
        let treasure=super::uc1_jungle_treasure_receiver::live(stage).is_some();
        if self.foreground_subset(stage,actor,query.origin.into(),query.delta.into(),treasure).is_none()
        {return Ok(None);}
        let mut support=GroundSupportState::native_birth(false);
        // For a zero-cut closure we prove the outcome, not the
        // winning normal value. PAT3 clears the same fast-mix lane and
        // all admitted normalized Y are below the warm threshold.
        if zero_pat3 {return Ok(Some([0.,-0.5,0.]));}
        let hit=selected.map(|(_,n,p)|GroundSupportHit{native_pat:p.into(),normal_y:f32::from(n[1])/32768.});
        Ok(support.accept_primary(hit))
    }

    /// The following original primary must select its cold shape from
    /// the preceding rejected fallback, not from the generic grounded
    /// flag. Only the actually queried cold shape must be proved here;
    /// a counterfactual warm probe is not part of this native branch.
    #[cfg(test)]
    pub(super) fn east_pool16_reacquire_after_drop(&self,stage:&Stage,actor:LevelSpawnPlayer,
        before:Vec3,after:Vec3,queued:&[serde_json::Value])->Result<Option<[f32;2]>> {
        use crate::uc1_player_graph::GroundSupportHit;
        if !self.east_pool16_body_scope(stage,actor,before,after,queued) {return Ok(None);}
        let Some(main)=self.levels.first().and_then(Option::as_ref)else{return Ok(None);};
        let Some(cold)=GroundCollisionMove::support_at(after.to_array(),false) else{return Ok(None);};
        let floor=main.a0_east_planted_primary_contact(cold)?;
        let rock=match main.a0_east_pool16_rock_primary_contact(cold)? {
            Some(hit)=>Some(hit),None=>main.a0_east_pool16_cold_initial_zero(cold)?,
        };
        let (fraction,normal,pat)=match (floor,rock){
            (Some(one),None)|(None,Some(one))=>one,
            _=>return Ok(None),
        };
        for level in &self.levels[1..] {
            let Some(level)=level.as_ref()else{return Ok(None);};
            if !level.is_clear_of_established_primary_prefix(cold,fraction)? {
                return Ok(None);
            }
        }
        let treasure=super::uc1_jungle_treasure_receiver::live(stage).is_some();
        if self.foreground_subset(stage,actor,cold.origin.into(),cold.delta.into(),treasure).is_none()
        {return Ok(None);}
        let normal_y=f32::from(normal[1])/32768.;
        let mut state=GroundSupportState::native_birth(false);
        state.supported=false;
        if state.accept_primary(Some(GroundSupportHit{native_pat:pat.into(),normal_y})).is_some()
            || !state.supported {return Ok(None);}
        Ok(Some([fraction,normal_y]))
    }

    fn east_ordinary_first_body_votes(&self,stage:&Stage,actor:LevelSpawnPlayer,
        feet:Vec3)->Result<Option<[[f32;2];2]>> {
        use crate::uc1_player_graph::GroundSupportHit;
        let treasure=super::uc1_jungle_treasure_receiver::live(stage).is_some();
        let Some(main)=self.levels.first().and_then(Option::as_ref) else{return Ok(None);};
        let mut receipts=[[0.;2];2];
        for (established,receipt) in [false,true].into_iter().zip(&mut receipts) {
            let Some(packet)=GroundCollisionMove::support_at(feet.to_array(),established) else{return Ok(None);};
            let Some((fraction,normal,pat))=main.a0_east_planted_primary_contact(packet)? else{return Ok(None);};
            for level in &self.levels[1..] {
                let Some(level)=level.as_ref() else{return Ok(None);};
                if !level.is_clear_of_established_primary_prefix(packet,fraction)? {return Ok(None);}
            }
            if self.foreground_subset(stage,actor,packet.origin.into(),packet.delta.into(),treasure).is_none() {
                return Ok(None);
            }
            let normal_y=f32::from(normal[1])/32768.;
            let mut vote=GroundSupportState::native_birth(established);
            if vote.accept_primary(Some(GroundSupportHit{native_pat:pat.into(),normal_y})).is_some()
                || !vote.supported
            {return Ok(None);}
            *receipt=[fraction,normal_y];
        }
        Ok(Some(receipts))
    }

    /// The higher vault and short-climb pools consume authored
    /// edge windows and evaluate a height inside the endpoints' Y
    /// interval. A0's original pre-query reaches six metres (35BA04)
    /// with .3 margin (35B9C8). Bound the entire sphere, not just an
    /// arbitrary front-facing choice. The prior fixed-rope branch is
    /// separately excluded by witnessed spline/body ownership.
    pub(super) fn eastern_medium_prior_competitors_clear(&self,stage:&Stage,actor:LevelSpawnPlayer,
        feet:Vec3,mapped_radius:f32)->Option<()> {
        if !feet.is_finite() || !(-79. ..-78.).contains(&feet.x)
            || !(-12. ..-11.).contains(&feet.z)
            || !(0. ..f32::from_bits(0x3f66_6666)).contains(&mapped_radius)
            || mapped_radius==0.
        {return None;}
        const ENVELOPE:f32=6.32;
        let treasure=super::uc1_jungle_treasure_receiver::live(stage).is_some();
        self.foreground_sphere_subset(stage,actor,feet,Vec3::ZERO,ENVELOPE,treasure)?;
        for source in &self.climb_sources {
            let records=source.as_ref()?;
            if records.rope_min_x.is_some_and(|x|x<=feet.x+ENVELOPE) {return None;}
            for edge in &records.edges {
                if !edge.p0.is_finite() || !edge.p1.is_finite() {return None;}
                let y=(edge.p0.y.min(edge.p1.y)-feet.y,edge.p0.y.max(edge.p1.y)-feet.y);
                // Pool17 inclusive .4..1.3 strictly contains Pool18
                // inclusive .7..1.2, so one outward guard covers both.
                if y.1>=0.399 && y.0<=1.301
                    && crate::ground::segment_distance(feet,edge.p0,edge.p1)<=ENVELOPE
                {return None;}
            }
        }
        Some(())
    }

    /// Establish one interior Pool16 winner over the complete installed
    /// static source set, including candidates the compatibility
    /// geometry cannot evaluate. A rival gets the benefit of every
    /// possible clear collision and best angle on its segment.
    pub(super) fn eastern_medium_unique(&self,stage:&Stage,actor:LevelSpawnPlayer,
        root:Vec3,direction:Vec3,mapped_radius:f32)->Result<Option<crate::uc1_player_graph::MediumClimbFit>> {
        use crate::uc1_player_graph::MediumClimbFit;
        if self.eastern_medium_prior_competitors_clear(stage,actor,root,mapped_radius).is_none() {
            return Ok(None);
        }
        let candidates=self.climb_sources.iter().enumerate().flat_map(|(source,table)|
            table.iter().flat_map(move |t|t.edges.iter().enumerate().map(move |(index,edge)|((source,index),edge))));
        for (key,edge) in candidates.clone() {
            let Some(fit)=MediumClimbFit::interior(root,direction,edge) else {continue;};
            let Some(score)=fit.rank(root,direction) else {continue;};
            // The values are authored float computations, not exact
            // algebra. Never break a tie near arithmetic uncertainty.
            if !candidates.clone().all(|(rival,edge)|rival==key
                || MediumClimbFit::optimistic_rival_rank(root,direction,edge)
                    .is_some_and(|bound|bound>f64::from(score)+0.002)) {continue;}
            if self.eastern_medium_climb_fit(stage,actor,fit)?.is_some() {return Ok(Some(fit));}
        }
        Ok(None)
    }

    /// Same live scene/actor cut for both original medium-climb packets.
    /// Positive does not offer selection: prioritization, input and the
    /// current frame's script mutation/physics publication stay separate.
    pub(super) fn eastern_medium_climb_fit(&self,stage:&Stage,actor:LevelSpawnPlayer,
        fit:crate::uc1_player_graph::MediumClimbFit)->Result<Option<()>> {
        let treasure=super::uc1_jungle_treasure_receiver::live(stage).is_some();
        for (packet,fraction,radius) in [(fit.approach,1.,0.22),(fit.support,0.0851,0.18)] {
            for level in &self.levels {
                let Some(level)=level.as_ref() else{return Ok(None);};
                if !level.uc1_medium_climb_prefix_clear(packet)? {return Ok(None);}
            }
            let Some(())=self.foreground_sphere_subset(stage,actor,
                packet.center,packet.delta*fraction,radius,treasure)
            else{return Ok(None);};
        }
        Ok(Some(()))
    }

    /// Exact ordinary stationary pickup input. The calling frame must
    /// have the current original Move/neutral graph and real Triangle
    /// edge, not configured buttons or a translated target.
    pub(super) fn allows_low_treasure(&self,stage:&Stage,actor:LevelSpawnPlayer,
        root:Vec3,yaw:f32,item:super::uc1_jungle_treasure_mount::Registered)->Result<bool>{
        use super::uc1_jungle_pickup_approach as original;
        let dest=Vec3::from_array(item.origin);
        let off=dest-root;
        let walk=off.with_y(0.);
        let xz=walk.length();
        if self.support_subset(actor,root)?.is_none() || !yaw.is_finite()
            || original::inside_stock_ahead_sector(root.to_array(),item.origin,
                glam::Quat::from_rotation_y(yaw).to_array())!=Some(true)
            || original::passes_stock_proximity(xz,off.y,true,None)!=Some(true)
            || -off.y<f32::from_bits(0xbf33_3333) || xz<=0.15
        {return Ok(false);}
        // No other regular collectible / world item in the selective
        // radius; never approximate the original priority or list order.
        for (name,(_,row)) in &self.spawners {
            if *name==sid(super::uc1_jungle_treasure_mount::NAME) {continue;}
            if matches!(row.process_type,0x67a8_2b28|0x262e_333b) {
                let d=Vec3::from_array(row.position)-root;
                if original::inside_ordinary_bounds(d.with_y(0.).length(),d.y) {
                    return Ok(false);
                }
            }
        }
        let from=Vec3::new(root.x,dest.y+0.15,root.z);
        let travel=walk-0.15*walk/xz;
        if self.visibility_subset(from,travel)?.is_none()
            || self.foreground_subset(stage,actor,from,travel,true).is_none()
        {return Ok(false);}
        for prior in [false,true] {
            let Some(packet)=GroundCollisionMove::support_at(root.to_array(),prior) else{return Ok(false);};
            if self.foreground_subset(stage,actor,packet.origin.into(),packet.delta.into(),true).is_none(){
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Compare the native old-primary and new-primary shapes, never
    /// infer either from the host fall timer. Their single-face support
    /// outcomes must independently agree. Still no foreground admission.
    pub(super) fn support_subset(&self,actor:LevelSpawnPlayer,root:Vec3)->Result<Option<()>> {
        if self.denied || self.same_player!=Some(actor) || self.prior_foot!=Some(root) {
            return Ok(None);
        }
        for prior in [false,true] {
            let Some(packet)=GroundCollisionMove::support_at(root.to_array(),prior) else{return Ok(None);};
            let mut found=None;
            for (src,background) in SOURCE.into_iter().zip(&self.levels) {
                let Some(background)=background else{return Ok(None);};
                match background.a0_treasure_support_interior(src,root,packet)? {
                    Some(None)=>(),
                    Some(Some(vote)) if found.is_none()=>found=Some(vote),
                    _=>return Ok(None),
                }
            }
            if found.is_none(){return Ok(None);}
            let mut vote=GroundSupportState::native_birth(false);
            vote.supported=prior;
            if vote.accept_primary(found).is_some(){return Ok(None);}
        }
        Ok(Some(()))
    }

    pub(super) fn visibility_subset(&self,origin:Vec3,travel:Vec3)->Result<Option<()>> {
        if self.denied{return Ok(None);}
        for (src,background) in SOURCE.into_iter().zip(&self.levels) {
            let Some(background)=background else{return Ok(None);};
            if background.a0_treasure_pickup_background_clear(src,origin,travel)?!=Some(true){
                return Ok(None);
            }
        }
        Ok(Some(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a0_catchup_only_covers_the_actual_pad_walk_and_its_small_floor_settle() {
        let from=Vec3::new(-103.9335,0.5552251,-7.5537);
        let wanted=Vec3::new(0.5999756,0.,0.00542974);
        let translated=from+wanted;
        let receipt=GroundCatchup::observe(from,translated,wanted,0.1).unwrap();
        assert!(receipt.covers(from,translated+Vec3::Y*0.0222731));
        assert!(!receipt.covers(from+Vec3::Y*0.001,translated));
        assert!(!receipt.covers(from,translated+Vec3::Y*0.051));
        assert!(!receipt.covers(from,translated+Vec3::Z*0.001));
        assert!(GroundCatchup::observe(from,translated,wanted,0.016).is_none());
        assert!(GroundCatchup::observe(from,from-wanted,wanted,0.1).is_none());
    }
}
