// SPDX-License-Identifier: MPL-2.0
//! Exact upper-brazier StateObject and the independent travelling fire
//! prop. The brazier itself is always invisible and non-colliding; it
//! is not a decorative fire mesh or a substitute for its particle owner.
use crate::{
    dc::sid,
    scene::SpawnerRecord,
    ss::Property,
    uc1_amazon_intro::{BRAZIER,BRAZIER_FLAME},
    uc1_state_object::Definition,
};

pub(crate) const BRAZIER_ART:&str="temple-hanging-lamp";
pub(crate) const TRAVEL_ART:&str="temple-fire-travel";
pub(crate) const BURN_CLIP:&str="brazier-burn";
pub(crate) const TRAVEL_CLIP:&str="travel";
const GRAPH:&str="*so-temple-brazier*";
const LAMP_GRAPH:&str="*so-temple-hanging-lamp*";
pub(crate) const LAMP_BURN_CLIP:&str="burning-idle";
pub(crate) const LAMP_IDLE_CLIP:&str="idle";

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct FireSource {
    pub(crate) event:u32,
    pub(crate) particle:u32,
    pub(crate) animation:u32,
}

impl FireSource {
    pub(crate) fn read(spawner:&SpawnerRecord,state:&Definition)->Option<Self>{
        if spawner.name!=BRAZIER || spawner.process_type!=0xfa1f5939
            || spawner.art_group.as_deref()!=Some(BRAZIER_ART) || spawner.parent.is_some()
            || !spawner.properties.iter().any(|(k,v)|*k==sid("script")
                && matches!(v,Property::Str(s) if s==GRAPH))
            || state.id!=sid(GRAPH) || state.name!="so-temple-brazier"
        {return None;}
        let [idle,restore,burn,done]=state.states.as_slice()else{return None;};
        let exact_values=|row:&crate::uc1_state_object::State,fields:&[(&str,&str)]| {
            row.properties.len()==fields.len() && fields.iter().all(|&(k,v)|row.properties.iter().any(|p|
                p.id==sid(k)&&p.value_id==sid(v)&&p.value_flags==0&&p.text.as_deref()==Some(v)))
        };
        if !exact_values(idle,&[("name","idle"),("anim","brazier-idle"),("hidden","true"),("collision","off")])
            || !exact_values(burn,&[("name","burn"),("anim",BURN_CLIP),("particle",crate::uc1_particles::flame::GROUP),
                ("hidden","true"),("collision","off")])
            || !restore.named(sid("burn-check")) || !done.named(sid("done"))
        {return None;}
        let enter=idle.transitions.iter().find(|t|t.on(sid("burn")) && t.selector==0)?;
        if enter.properties.len()!=2 || !enter.properties.iter().any(|p|p.id==sid("state")
            &&p.value_id==sid("burn")&&p.value_flags==0){return None;}
        Some(Self{event:sid("burn"),particle:sid(crate::uc1_particles::flame::GROUP),animation:sid(BURN_CLIP)})
    }
}

/// The native lambda addresses four IDs, but the retail Temple 1
/// forward and return packages only mount lamps 3–5. Do not invent the
/// missing process or substitute the invisible brazier for it.
pub(crate) fn upper_lamp(spawner:&SpawnerRecord,state:&Definition)->bool{
    use crate::uc1_amazon_intro::BRAZIERS_LAMPS;
    if !BRAZIERS_LAMPS[1..].contains(&spawner.name.as_str()) || spawner.process_type!=0xfa1f5939
        || spawner.art_group.as_deref()!=Some(BRAZIER_ART) || spawner.parent.is_some()
        || !spawner.properties.iter().any(|(k,v)|*k==sid("script")
            && matches!(v,Property::Str(s) if s==LAMP_GRAPH))
        || state.id!=sid(LAMP_GRAPH) || state.name!="so-temple-hanging-lamp"
    {return false;}
    let has=|props:&[crate::uc1_state_object::Property],key:&str,value:&str|
        props.iter().any(|p|p.id==sid(key)&&p.value_id==sid(value)&&p.value_flags==0
            && p.text.as_deref()==Some(value));
    let Some(idle)=state.states.first().filter(|r|r.named(sid(LAMP_IDLE_CLIP)))else{return false};
    let Some(burn)=state.states.get(5).filter(|r|r.named(sid(LAMP_BURN_CLIP)))else{return false};
    let condition=|key,value|idle.transitions.iter().any(|t|t.selector==0&&t.on(sid("always"))
        && t.properties.len()==3 && has(&t.properties,"state",LAMP_BURN_CLIP)
        && has(&t.properties,key,value));
    has(&idle.properties,"anim",LAMP_IDLE_CLIP) && burn.properties.len()==3
        && has(&burn.properties,"anim",LAMP_BURN_CLIP) && has(&burn.properties,"set-flag","on-fire")
        && condition("flag-set?","on-fire") && condition("task-complete?","temple-1-door-1")
}

/// Retail attack transition key and its exact four authored target
/// states. This does not infer a side from aim direction: the native
/// 1B8E18/1B8F30 branch compares the actual body joint's name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct LampContactSource {
    states:[u32;4],
}
pub(crate) const SCAFFOLD_LAMP:u32=sid("temple-hanging-lamp-5");
pub(crate) const LAMP_JOINTS:[&str;4]=["front","back","left","right"];

impl LampContactSource {
    pub(crate) fn read(spawner:&SpawnerRecord,state:&Definition)->Option<Self>{
        if sid(&spawner.name)!=SCAFFOLD_LAMP || !upper_lamp(spawner,state)
            || !spawner.properties.iter().any(|(key,value)|*key==sid("hit-event")
                && matches!(value,Property::Str(event) if event=="burn-scaffold"))
            || state.states.len()!=11
        {return None}
        fn match_prop(property:&crate::uc1_state_object::Property,key:&str,name:&str,flags:u32)->bool{
            property.id==sid(key)&&property.value_id==sid(name)&&property.value_flags==flags
                && property.text.as_deref()==Some(name)
        }
        fn has(list:&[crate::uc1_state_object::Property],key:&str,name:&str)->bool{
            list.iter().any(|p|match_prop(p,key,name,0))
        }
        let burning=&state.states[5];
        let attack=burning.transitions.iter().find(|r|r.selector==0 && r.on(sid("attack")))?;
        if attack.properties.len()!=10 || !has(&attack.properties,"state","burning-hit-front"){
            return None
        }
        let mut out=[0u32;4];
        for (index,joint) in ["front","left","right","back"].into_iter().enumerate(){
            let name=format!("burning-hit-{joint}");
            if !has(&attack.properties,&format!("attack-joint-{}",index+1),joint)
                || !has(&attack.properties,&format!("attack-state-{}",index+1),&name) {return None}
            let target=&state.states[6+index];
            if target.properties.len()!=2 || !has(&target.properties,"name",&name) || !has(&target.properties,"anim",&name)
                || !matches!(target.transitions.as_slice(),[timer]
                    if timer.selector==0 && timer.on(sid("timer")) && timer.properties.len()==3
                        && has(&timer.properties,"state","explode2") && has(&timer.properties,"time","1.5")) {return None}
            out[LAMP_JOINTS.iter().position(|&n|n==joint)?]=sid(&name);
        }
        let fire=&state.states[10];
        if fire.properties.len()!=3 || !has(&fire.properties,"name","explode2")
            || !has(&fire.properties,"event-target","temple-scaffold-burn-2")
            || !fire.properties.iter().any(|p|match_prop(p,"send-event","hit-event",1))
            || !fire.transitions.iter().any(|r|r.selector==0 && r.on(sid("timer")) && r.properties.len()==3
                && has(&r.properties,"time","3.0") && has(&r.properties,"state","burning-idle"))
        {return None}
        Some(Self{states:out})
    }

    pub(crate) fn for_joint(self,joint:usize)->Option<u32>{
        self.states.get(joint.checked_sub(5)?).copied()
    }
}

pub(crate) fn travel(spawner:&SpawnerRecord)->bool{
    spawner.name==BRAZIER_FLAME && spawner.process_type==0xc11e3ba9
        && spawner.art_group.as_deref()==Some(TRAVEL_ART) && spawner.parent.is_none()
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="mounts stock Temple fire StateObject and exact art rigs"]
fn uc1_temple_brazier_state_objects_and_motion()->anyhow::Result<()>{
    use anyhow::{Context,Result};
    use crysirror_core::vfs::VfsProvider;
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc=crate::dc::Dc::default();
    let module=dc.load(sid(crate::uc1_state_object::MODULE),&std::fs::read(disc.join("dc1/state-object-defines.bin"))?)?.clone();
    let state=crate::uc1_state_object::read(&module,&dc.mem)?;
    let def=state.get(&sid(GRAPH)).context("native burn StateObject")?;
    let archive=crate::adapter::tests::installed_archive_at(&disc,"uc1-temple-fire-state","pak19.psarc")?;
    let art=crate::adapter::tests::installed_archive_at(&disc,"uc1-temple-fire-art","actor20.psarc")?;
    let motion=|art_name,clip_name|->Result<_>{
        let p=crate::mesh::Loaded::read(art.open(&format!("{art_name}.pak"))?.as_ref(),128*1024*1024)?;
        let rig=crate::skeleton::of_package(&p)?.context("native Temple fire skeleton")?;
        let (_,at)=crate::anim::items(&p).find(|(name,_)|*name==clip_name).context("native fire motion")?;
        anyhow::ensure!(crate::anim::controller_clip_binds(&p,at,&rig)?,"native fire rig ownership");
        let clip=crate::anim::decode(&p,at,clip_name,rig.animated)?;
        anyhow::ensure!(clip.unsupported.is_empty() && clip.fps==30.,"native fire motion streams {:?}",clip.unsupported);
        Ok(clip)
    };
    let burn=motion(BRAZIER_ART,BURN_CLIP)?;
    let flow=motion(TRAVEL_ART,TRAVEL_CLIP)?;
    let hanging_burn=motion(BRAZIER_ART,LAMP_BURN_CLIP)?;
    let hanging_idle=motion(BRAZIER_ART,LAMP_IDLE_CLIP)?;
    assert!(hanging_idle.looping && hanging_burn.looping);
    assert_eq!(hanging_burn.frames,4);
    let lamps=state.get(&sid(LAMP_GRAPH)).context("native hanging lamp StateObject")?;
    // The invisible brazier's burn pose is deliberately one stock
    // frame (zero playback phase), not a malformed animated receiver.
    assert_eq!((burn.frames,burn.phase_frames,burn.additive),(1,0,false));
    assert_eq!((flow.frames,flow.phase_frames,flow.additive,flow.looping),(61,60,false,false));
    for pak in ["temple-1-ingame.pak","temple-1-return-ingame.pak"] {
        let p=crate::mesh::Loaded::read(archive.open(pak)?.as_ref(),128*1024*1024)?;
        let rows=p.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP")
            .map(|i|crate::scene::spawner_records(&p,i.payload_offset as usize))
            .collect::<Result<Vec<_>>>()?.into_iter().flatten().collect::<Vec<_>>();
        let brazier=rows.iter().find(|p|p.name==BRAZIER).context("native Temple invisible fire emitter")?;
        let source=FireSource::read(brazier,def).context("exact idle/burn StateObject receiver")?;
        assert!(rows.iter().any(travel));
        let contacts=rows.iter().filter_map(|s|LampContactSource::read(s,lamps)).collect::<Vec<_>>();
        assert_eq!(contacts.len(),1,"only the mounted third lamp names the original scaffold");
        assert_eq!((5..=8).map(|i|contacts[0].for_joint(i)).collect::<Vec<_>>(),
            LAMP_JOINTS.map(|direction|Some(sid(&format!("burning-hit-{direction}")))));
        assert_eq!(contacts[0].for_joint(4),None);
        let mut matches=rows.iter().filter(|s|upper_lamp(s,lamps)).map(|s|s.name.as_str()).collect::<Vec<_>>();
        matches.sort_unstable();
        assert_eq!(matches,crate::uc1_amazon_intro::BRAZIERS_LAMPS[1..]);
        assert!(!rows.iter().any(|s|s.name==crate::uc1_amazon_intro::BRAZIERS_LAMPS[0]));
        assert_eq!((source.event,source.particle,source.animation),
            (sid("burn"),sid("group-temple-brazier-flame"),sid("brazier-burn")));
    }
    eprintln!("Original Temple fire: hidden/no-collision state, distinct particle event and skin; travel {} frames at {} fps, burn {} frames at {} fps",
        flow.frames,flow.fps,burn.frames,burn.fps);
    Ok(())
}


#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="mounted original Temple variants' exact split opacity and depth material"]
fn uc1_temple_spiderweb_authored_alpha_depth()->anyhow::Result<()>{
    use anyhow::Context;
    use crysirror_core::vfs::VfsProvider;
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let archive=crate::adapter::tests::installed_archive_at(&disc,"uc1-temple-web-mask","pak19.psarc")?;
    for pack in ["temple-1.pak","temple-1-return.pak"] {
        let reader=archive.open(pack)?;
        let loaded=crate::mesh::Loaded::read(reader.as_ref(),128*1024*1024)?;
        let meshes=crate::scene::meshes_of(&loaded,&loaded.directory)?.into_iter()
            .filter(|m|m.groups.iter().any(|g|g.material.name=="Levels/amazon/temple-1/tmpl1-spiderweb-02/Default"))
            .collect::<Vec<_>>();
        let matched=meshes.iter().flat_map(|m|&m.groups)
            .filter(|g|g.material.name=="Levels/amazon/temple-1/tmpl1-spiderweb-02/Default").collect::<Vec<_>>();
        assert!(!matched.is_empty(),"{pack} original mounted web geometry");
        assert!(matched.iter().all(|g|g.material.depth_cutout==Some((0x958d8d27,127))),
            "{pack} original web's green threshold; don't import an opaque depth card");
        let doc=crate::scene::document(pack,&meshes,reader.as_ref(),&loaded.directory,512)?;
        let mat=doc.materials.iter().find(|m|m.name=="Levels/amazon/temple-1/tmpl1-spiderweb-02/Default")
            .context("converted web base draw")?;
        assert_eq!((mat.alpha_mode,mat.alpha_cutoff.to_bits()),("MASK",(127f32/255.).to_bits()+1));
        assert_eq!(mat.engine.as_ref().unwrap().alpha_mode,crysirror_asset::pbr::AlphaMode::Mask);
        let mask=crysirror_image::DecoderRegistry::default().decode("web.png",
            &doc.images[mat.base_color_texture.context("composed web coverage texture")?].0)?;
        let [solid,holes]=mask.rgba.chunks_exact(4).fold([0usize;2],|mut a,p|{a[usize::from(p[3]<=127)]+=1;a});
        assert!(solid>0&&holes>0);
        eprintln!("{pack}: {} original web subsets, exact green cutout 0x7f, {solid} solid/{holes} uncovered texels",matched.len());
    }
    Ok(())
}
