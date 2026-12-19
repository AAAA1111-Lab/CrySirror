// SPDX-License-Identifier: MPL-2.0
//! Retail Temple 1 scaffold StateObject. This is the burning doorway
//! blocker in Temple 1, not the later collapsing scaffold in Temple 2.
use crate::{dc::sid, scene::SpawnerRecord, ss::Property, uc1_state_object::Definition};

pub(crate) const ART: &str = "temple-scaffold-burn";
pub(crate) const OBJECT: u32 = sid("temple-scaffold-burn-2");
pub(crate) const EVENT: u32 = sid("burn-scaffold");
pub(crate) const TASK: &str = "temple-1-burn-scaffold";
pub(crate) const IDLE: &str = "idle";
pub(crate) const BURN: &str = "burn";
const GRAPH: &str = "*so-temple-scaffold-burn*";

/// Gate each authored property and transition, not just the model name.
/// The immediate story callback and delayed physical replacement are
/// distinct phases; neither can substitute for the other.
pub(crate) fn stock(spawner:&SpawnerRecord, def:&Definition)->bool {
    if sid(&spawner.name)!=OBJECT || spawner.process_type!=sid(ART)
        || spawner.art_group.as_deref()!=Some(ART) || spawner.parent.is_some()
        || !spawner.properties.iter().any(|(key,value)| *key==sid("script")
            && matches!(value,Property::Str(s) if s==GRAPH))
        || def.id!=sid(GRAPH) || def.name!="so-temple-scaffold-burn"
    {return false}
    let exact=|fields:&[crate::uc1_state_object::Property], authored:&[(&str,&str)]| {
        fields.len()==authored.len() && authored.iter().all(|&(key,value)|fields.iter().any(|row|
            row.id==sid(key) && row.name==key && row.value_flags==0 && row.value_id==sid(value)
                && row.text.as_deref()==Some(value)))
    };
    let [idle,burn,wait,end]=def.states.as_slice()else{return false};
    let edge=|row:&crate::uc1_state_object::Transition,fields:&[(&str,&str)]|row.selector==0 && exact(&row.properties,fields);
    exact(&def.properties,&[("spawn",IDLE),("nav-blocker","disable")])
        && exact(&idle.properties,&[("name",IDLE),("anim",IDLE),("navmesh","block")])
        && matches!(idle.transitions.as_slice(),[start,return_task,restored]
            if edge(start,&[("state",BURN),("event","burn-scaffold")])
                && edge(return_task,&[("state","return-trip"),("task-active?","temple-1-return-return-trip"),("event","always")])
                && edge(restored,&[("state","return-trip"),("task-complete?",TASK),("event","always")]))
        && exact(&burn.properties,&[("id","0"),("name",BURN),("anim",BURN),("task-complete",TASK),
            ("igc-signal","temple-sullivan-brazier-hints"),("igc-signal-name","terminate-sully-hints")])
        && matches!(burn.transitions.as_slice(),[after]
            if edge(after,&[("state","fire-wait"),("event","animation-overflowed")]))
        && exact(&wait.properties,&[("name","fire-wait")])
        && matches!(wait.transitions.as_slice(),[after]
            if edge(after,&[("state","return-trip"),("event","timer"),("time","1.0")]))
        && exact(&end.properties,&[("id","0"),("name","return-trip"),("anim",BURN),("anim-phase","1.0"),
            ("collision","col-end"),("navmesh","unblock")])
        && end.transitions.is_empty()
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="mounts original Temple 1 actor and both placements"]
fn uc1_temple_scaffold_original_collision_and_skin()->anyhow::Result<()> {
    use anyhow::Context;
    use crysirror_core::vfs::VfsProvider;
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc=crate::dc::Dc::default();
    let module=dc.load(sid(crate::uc1_state_object::MODULE),
        &std::fs::read(disc.join("dc1/state-object-defines.bin"))?)?.clone();
    let defs=crate::uc1_state_object::read(&module,&dc.mem)?;
    let state=defs.get(&sid(GRAPH)).context("mounted native scaffold definition")?;
    let maps=crate::adapter::tests::installed_archive_at(&disc,"uc1-scaffold-native-maps","pak19.psarc")?;
    for file in ["temple-1-ingame.pak","temple-1-return-ingame.pak"] {
        let p=crate::mesh::Loaded::read(maps.open(file)?.as_ref(),128*1024*1024)?;
        let placements=p.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP")
            .map(|row|crate::scene::spawner_records(&p,row.payload_offset as usize))
            .collect::<anyhow::Result<Vec<_>>>()?.into_iter().flatten().collect::<Vec<_>>();
        let object=placements.iter().find(|x|sid(&x.name)==OBJECT).context("original scaffold placement")?;
        assert!(stock(object,state));
        assert!(placements.iter().filter(|x|stock(x,state)).count()==1);
        let mut changed=state.clone();
        changed.states[2].transitions[0].properties.retain(|p|p.name!="time");
        assert!(!stock(object,&changed),"do not accept a changed terminal clock");
    }
    let art=crate::adapter::tests::installed_archive_at(&disc,"uc1-scaffold-native-art","actor20.psarc")?;
    let file=crate::mesh::Loaded::read(art.open(&format!("{ART}.pak"))?.as_ref(),128*1024*1024)?;
    let rig=crate::skeleton::of_package(&file)?.context("stock scaffold rig")?;
    assert_eq!((rig.hash,rig.animation_bank),(0x3a76_d858,0x315));
    let mut proofs=Vec::new();
    for clip in [IDLE,BURN] {
        let (n,at)=crate::anim::items(&file).find(|(n,_)|*n==clip).context("stock scaffold motion")?;
        assert!(crate::anim::controller_clip_binds(&file,at,&rig)?);
        let c=crate::anim::decode(&file,at,n,rig.animated)?;
        assert!(c.unsupported.is_empty() && !c.additive);
        proofs.push((c.frames,c.fps,c.looping));
    }
    let (idle,terminal)=crate::collision::uc1_temple_scaffold_shapes(&file)?;
    assert_eq!((idle[0].joint,idle[0].triangles.len(),terminal.triangles.len()),(0,16,38));
    eprintln!("Temple 1 scaffold: original clip (frames, rate, loop) {proofs:?}; original idle joint {} with {} triangles, named terminal {}",
        idle[0].joint,idle[0].triangles.len(),terminal.triangles.len());
    Ok(())
}

pub(crate) mod calendar_pillar {
    use crate::{dc::sid,scene::SpawnerRecord,ss::Property,uc1_state_object::Definition};
    pub(crate) const ART:&str="temple-collapse-giant-pillar";
    pub(crate) const OBJECT:u32=sid("temple-collapse-giant-pillar-1");
    pub(crate) const GRAPH:&str="*so-temple-collapse-giant-pillar*";
    pub(crate) const FALL:&str="fall";
    pub(crate) const IDLE:&str="idle";
    pub(crate) const SPLINE:u32=sid("spline-675");
    pub(crate) const LADDER:u32=sid("temple-sully-climbs-down-ladder");

    pub(crate) fn stock(s:&SpawnerRecord,d:&Definition)->bool{
        if sid(&s.name)!=OBJECT || s.process_type!=sid(ART) || s.art_group.as_deref()!=Some(ART)
            || s.parent.is_some() || !s.properties.iter().any(|(k,p)|*k==sid("script")
                && matches!(p,Property::Str(name) if name==GRAPH))
            || d.id!=sid(GRAPH) || d.name!="so-temple-collapse-giant-pillar"
        {return false}
        let exact=|fields:&[crate::uc1_state_object::Property],authored:&[(&str,&str)]|{
            fields.len()==authored.len() && authored.iter().all(|&(name,value)|fields.iter().any(|r|
                r.id==sid(name) && r.name==name && r.value_flags==0 && r.value_id==sid(value)
                    && r.text.as_deref()==Some(value)))
        };
        let edge=|s:&crate::uc1_state_object::Transition,p:&[(&str,&str)]|s.selector==0&&exact(&s.properties,p);
        let [idle,fall,shake,done,enabled,restored,disabled]=d.states.as_slice()else{return false};
        exact(&d.properties,&[("vvv","1.0"),("zzz","2.0"),("spawn",IDLE)])
            && exact(&idle.properties,&[("name",IDLE),("anim",IDLE),("spline-disable","spline-675")])
            && matches!(idle.transitions.as_slice(),[hit,restore]
                if edge(hit,&[("state",FALL),("event","explode")])
                    && edge(restore,&[("state","return-trip"),("task-complete?","temple-1-calendar"),("event","always")]))
            && exact(&fall.properties,&[("name",FALL),("anim",FALL),("anim-speed","1.5"),("navmesh","block"),
                ("igc-play","temple-explosion-freeze-player"),("igc-signal","temple-sullivan-ladder-hints"),
                ("igc-signal-name","terminate-sully-hints")])
            && matches!(fall.transitions.as_slice(),[timer] if edge(timer,&[("state","shake"),("event","timer"),("time","2.4")]))
            && exact(&shake.properties,&[("name","shake"),("camera-shake","0.4")])
            && matches!(shake.transitions.as_slice(),[overflow] if edge(overflow,&[("state","done"),("event","animation-overflowed")]))
            && exact(&done.properties,&[("name","done"),("collision","col_end"),
                ("igc-signal","temple-sullivan-barrel-hints"),("igc-signal-name","temple-sullivan-ladder-hints"),
                ("igc-play","temple-sully-climbs-down-ladder")])
            && matches!(done.transitions.as_slice(),[enable] if edge(enable,&[("state","done-enabled"),("event","enable-spline")]))
            && exact(&enabled.properties,&[("name","done-enabled"),("collision","col_end"),("spline-enable","spline-675")])
            && enabled.transitions.is_empty()
            && exact(&restored.properties,&[("name","return-trip"),("anim",FALL),("anim-phase","1.0"),
                ("spline-enable","spline-675"),("collision","col_end")])
            && matches!(restored.transitions.as_slice(),[enable,disable]
                if edge(enable,&[("state","done-enabled"),("event","enable-spline")])
                    && edge(disable,&[("state","done-disabled"),("event","disable-spline")]))
            && exact(&disabled.properties,&[("name","done-disabled"),("spline-disable","spline-675")])
            && matches!(disabled.transitions.as_slice(),[enable] if edge(enable,&[("state","done-enabled"),("event","enable-spline")]))
    }

    #[cfg(all(test,feature="runtime"))]
    #[test]
    #[ignore="mounts the original Calendar pillar graph, art, and forward/return placements"]
    fn uc1_calendar_pillar_source_owns_native_collapse_mesh_and_ladder_gate()->anyhow::Result<()>{
        use anyhow::Context;
        use crysirror_core::vfs::VfsProvider;
        let root=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let mut dc=crate::dc::Dc::default();
        let state=dc.load(sid(crate::uc1_state_object::MODULE),
            &std::fs::read(root.join("dc1/state-object-defines.bin"))?)?.clone();
        let defs=crate::uc1_state_object::read(&state,&dc.mem)?;
        let graph=defs.get(&sid(GRAPH)).context("Calendar pillar native definition")?;
        let levels=crate::adapter::tests::installed_archive_at(&root,"uc1-calendar-pillar-placements","pak19.psarc")?;
        for file in ["temple-1-ingame.pak","temple-1-return-ingame.pak"] {
            let p=crate::mesh::Loaded::read(levels.open(file)?.as_ref(),128*1024*1024)?;
            let placements=p.directory.items.iter().filter(|row|row.kind=="SPAWNER_GROUP")
                .map(|row|crate::scene::spawner_records(&p,row.payload_offset as usize))
                .collect::<anyhow::Result<Vec<_>>>()?.into_iter().flatten().collect::<Vec<_>>();
            let pillar=placements.iter().find(|s|sid(&s.name)==OBJECT).context("original Calendar pillar spawner")?;
            assert!(stock(pillar,graph),"{file}");
            let mut bad=graph.clone();
            bad.states[3].properties.retain(|row|row.id!=sid("igc-play"));
            assert!(!stock(pillar,&bad),"a collider-only animation is not the original ladder gate");
        }
        let art=crate::adapter::tests::installed_archive_at(&root,"uc1-calendar-pillar-native-art","actor20.psarc")?;
        let p=crate::mesh::Loaded::read(art.open(&format!("{ART}.pak"))?.as_ref(),128*1024*1024)?;
        let (initial,end)=crate::collision::uc1_temple_calendar_pillar_shapes(&p)?;
        let rig=crate::skeleton::of_package(&p)?.context("original Calendar pillar rig")?;
        let mut clips=Vec::new();
        for wanted in [IDLE,FALL]{
            let (name,at)=crate::anim::items(&p).find(|(s,_)|*s==wanted).context("stock pillar animation")?;
            assert!(crate::anim::controller_clip_binds(&p,at,&rig)?);
            let clip=crate::anim::decode(&p,at,name,rig.animated)?;
            assert!(clip.unsupported.is_empty()&&!clip.additive);
            clips.push((clip.frames,clip.fps,clip.looping));
        }
        assert_eq!((initial.len(),end.len()),(8,10));
        eprintln!("Mounted Calendar original pillar rig {:08x}/{}; motions {clips:?}; native joint/terminal faces {}/{}; terminal StateObject launches {:08x}",
            rig.hash,rig.animation_bank,initial.iter().map(|p|p.triangles.len()).sum::<usize>(),end.iter().map(|p|p.triangles.len()).sum::<usize>(),LADDER);
        Ok(())
    }
}

pub(crate) mod calendar_props {
    use super::*;
    use crate::uc1_amazon_intro::CALENDAR_BARRELS;
    const GRAPH:&str="*so-barrel-large-explosion*";
    pub(crate) const ART:&str="barrel-spanish-explosive";

    /// These are three directed Calendar actors, not all copies of
    /// the same art group. The actual source requires an initial
    /// go-idle and then an attack with the project's fictional
    /// projectile event type (or the stock cascade's explode event).
    pub(crate) fn stock(spawn:&SpawnerRecord,def:&Definition)->bool{
        if !CALENDAR_BARRELS.contains(&spawn.name.as_str()) || spawn.art_group.as_deref()!=Some(ART)
            || spawn.process_type!=0xeafb_ad1a || spawn.parent.is_some()
            || def.id!=sid(GRAPH) || def.name!="so-barrel-large-explosion"
        {return false;}
        let property=|name,value|spawn.properties.iter().any(|(k,found)|*k==sid(name)
            && matches!(found,Property::Str(text) if text==value));
        if !property("script",GRAPH) {return false;}
        let exact=|fields:&[crate::uc1_state_object::Property],authored:&[(&str,&str)]|{
            fields.len()==authored.len() && authored.iter().all(|&(key,value)|fields.iter().any(|entry|
                entry.id==sid(key) && entry.name==key && entry.value_flags==0 && entry.value_id==sid(value)
                    && entry.text.as_deref()==Some(value)))
        };
        let edge=|row:&crate::uc1_state_object::Transition,fields:&[(&str,&str)]|row.selector==0 && exact(&row.properties,fields);
        let [pre,idle,fire,retire]=def.states.as_slice()else{return false;};
        exact(&def.properties,&[("spawn","pre-idle"),("process-tree","main")])
            && exact(&pre.properties,&[("name","pre-idle")])
            && matches!(pre.transitions.as_slice(),[arm] if edge(arm,&[("state","idle"),("event","go-idle")]))
            && exact(&idle.properties,&[("name","idle"),("anim","idle")])
            && matches!(idle.transitions.as_slice(),[shot,chain]
                if edge(shot,&[("state","explode"),("event","attack"),("attack-criteria","projectile")])
                    && edge(chain,&[("state","explode"),("event","explode")]))
            && exact(&fire.properties,&[("name","explode"),("explosion","*barrel-large-explosion-settings*"),
                ("igc-play",crate::uc1_amazon_intro::CALENDAR_PILLAR_PRODUCER)])
            && matches!(fire.transitions.as_slice(),[done] if edge(done,&[("event","always"),("state","die")]))
            && exact(&retire.properties,&[("name","die"),("kill","me")]) && retire.transitions.is_empty()
    }

    #[cfg(all(test,feature="runtime"))]
    #[test]
    #[ignore="uses original Temple state graph and the three authored fictional barrels"]
    fn uc1_calendar_barrel_states_must_arm_before_accepting_native_event()->anyhow::Result<()>{
        use anyhow::Context as _;
        use crysirror_core::vfs::VfsProvider as _;
        let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let mut dc=crate::dc::Dc::default();
        let module=dc.load(sid(crate::uc1_state_object::MODULE),
            &std::fs::read(disc.join("dc1/state-object-defines.bin"))?)?.clone();
        let defs=crate::uc1_state_object::read(&module,&dc.mem)?;
        let def=defs.get(&sid(GRAPH)).context("real Calendar receiver")?;
        let levels=crate::adapter::tests::installed_archive_at(&disc,"uc1-calendar-physical-props","pak19.psarc")?;
        let pak=crate::mesh::Loaded::read(levels.open("temple-1-ingame.pak")?.as_ref(),128<<20)?;
        let spawns=pak.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP")
            .map(|i|crate::scene::spawner_records(&pak,i.payload_offset as usize))
            .collect::<anyhow::Result<Vec<_>>>()?.into_iter().flatten().collect::<Vec<_>>();
        let selected=spawns.iter().filter(|p|stock(p,def)).map(|p|p.name.as_str()).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(selected,CALENDAR_BARRELS.into_iter().collect(),
            "native class/state: {:?}; installed spawners: {:?}",def,
            spawns.iter().filter(|p|CALENDAR_BARRELS.contains(&p.name.as_str())).collect::<Vec<_>>());
        let mut wrong=def.clone();
        wrong.states[0].transitions.clear();
        assert!(spawns.iter().all(|p|!stock(p,&wrong)));
        let parts=crate::adapter::tests::installed_archive_at(&disc,"uc1-calendar-prop-rig","actor20.psarc")?;
        let pak=crate::mesh::Loaded::read(parts.open("barrel-spanish-explosive.pak")?.as_ref(),128<<20)?;
        let rig=crate::skeleton::of_package(&pak)?.context("original Calendar barrel art rig")?;
        let shape=crate::collision::uc1_calendar_barrel_named_col(&pak)?;
        assert_eq!(shape.len(),32);
        eprintln!("Original three Calendar barrel placements, all require pre-idle→idle; rig {:08x}/{} has no skinned foreground. Named standalone COL2: {} actual faces",
            rig.hash,rig.animation_bank,shape.len());
        Ok(())
    }
}
