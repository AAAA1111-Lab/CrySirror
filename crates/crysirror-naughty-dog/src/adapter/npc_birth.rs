// SPDX-License-Identifier: MPL-2.0
//! Verified Rescuer cold initialization only. A later base transition,
//! scripted intro or support-reconciliation event has different ownership.
use super::{Npc, Stage};
use crate::{
    anim_sets::AnimSets, anim_state::StateTable, anim_tree::Graph, dc::sid,
    player::{ClipInfo, InitialNpcJob, NpcBaseLife}, scene::SpawnerRecord, ss::{Property, World},
};
use std::collections::HashMap;

fn profile(spawn: &SpawnerRecord, stage: &Stage) -> Option<(u32,u32)> {
    if spawn.process_type != sid("Rescuer") || spawn.art_group.as_deref() != Some("rescuer")
        || spawn.parent.is_some()
        || spawn.properties.iter().any(|(key,_)| matches!(*key,0x388f_178a | 0xe3db_0e62))
    { return None; }
    let get = |key| spawn.properties.iter().find(|(id,_)| *id == key).and_then(|(_, prop)| {
        match prop {
            Property::Str(s) => Some(sid(s)), Property::Sid(id) => Some(*id), _ => None,
        }
    });
    let arch = get(sid("archetype"))?;
    if arch != sid("rescuer") || get(0x7c87_ff22) != Some(sid("gunout")) { return None; }
    let (a, skill, weapon) = stage.combat.as_ref()?.npc_weapon(arch)?;
    // 1CF7A8@1CFB14 writes the resolved 1E33E8 skill, not the
    // declared posture. This exact known archetype+skill is required.
    if a.weapon_skill != 0x8de4_2026 || skill?.weapon != 0xf7db_f4c5 || weapon.is_none() { return None; }
    match get(0x1d91_f3e7)? {
        0x3a73_d108 => Some((0x1804_c26f, sid("idle"))),
        0x4651_23bf => Some((0x9edc_41ef, sid("res-gunout-poses-idle"))),
        _ => None,
    }
}

/// One observation of a newly active weak Actor in its own update.
/// Consuming/failing registration later cannot be retried as "birth".
pub(super) struct ColdAdmission(NpcBaseLife);

pub(super) fn observe(stage: &Stage, npc: &mut Npc) -> Option<ColdAdmission> {
    if npc.guardian || npc.birth.is_some() || !npc.sets.contains(&sid("*rescuer-anim-set*"))
        || stage.npc(npc.name) != Some(false) || !stage.visible.contains(&npc.name)
        || !stage.entities.get(&npc.name).is_some_and(|items|items.as_slice() == [npc.entity])
    { return None; }
    let life = (npc.name,npc.entity,stage.binding_generation(npc.name));
    npc.animator.observe_npc_birth(life).then_some(ColdAdmission(life))
}

/// Late normal Animator stage: a previously unknown or retired Actor
/// is never accepted based on the visible pose. No reader of +441,
/// position, navigation or SSC is enabled by this receipt.
pub(super) fn step(
    admission: ColdAdmission, stage: &Stage, npc: &mut Npc, graph: &mut Graph, table: &StateTable,
    clips: &HashMap<u32, ClipInfo>, sets: &AnimSets,
) -> Option<InitialNpcJob> {
    let ColdAdmission(life)=admission;
    if graph.module != sid("anim-npc")
        || life != (npc.name,npc.entity,stage.binding_generation(npc.name)) { return None; }
    // These are applicability fences, not claimed original +512
    // equivalents. The known cold job must not displace a host override.
    if stage.animations.contains_key(&npc.name) || stage.buddy_traversals.contains_key(&npc.name)
        || stage.agent_boarded.contains_key(&npc.name) || stage.rear_terminal.contains_key(&npc.name)
        || stage.scripted_deaths.contains_key(&npc.name)
        || !stage.agents.get(npc.name).is_some_and(|agent|agent.archetype==sid("rescuer")
            && !agent.defunct && !agent.grappled && agent.bound.is_none() && agent.order.is_none())
    { return None; }
    let (state, expected) = profile(stage.spawners.get(&npc.name)?, stage)?;
    let state = table.get(state)?;
    let clip = sets.resolve(&npc.sets,graph.primary_clip(state).ok()?);
    if clip != expected || state.entry_phase != 0 || state.update_phase != 0
        || !npc.animator.bind_initial_npc_base(life,state.id,clip,clips.get(&clip)?)
    { return None; }
    npc.animator.release_initial_npc_birth(life)
}

#[cfg(all(test, feature = "runtime"))]
mod tests {
    use super::*;
    use crate::adapter::{self, PACKAGE_LIMIT};
    use anyhow::{Context,Result};
    use crysirror_core::vfs::VfsProvider;
    use crysirror_resource::read_all;
    use std::sync::Arc;

    fn drive(stage: &Stage, npc: &mut Npc, graph: &mut Graph, table: &StateTable,
        clips: &HashMap<u32,ClipInfo>, sets: &AnimSets) -> Option<InitialNpcJob>
    {
        step(observe(stage,npc)?,stage,npc,graph,table,clips,sets)
    }

    #[test]
    #[ignore = "BCAS20097 installed actor, graph and clips; no game or presentation"]
    fn installed_rescuer_original_birth_uses_the_owned_cold_base_job() -> Result<()> {
        let data = adapter::tests::installed_archive("p596-spawn-ai","dc1.psarc")?;
        let actors = adapter::tests::installed_archive("p596-spawn-actors","actor27.psarc")?;
        let levels = adapter::tests::installed_archive("p596-spawn-levels","pak22.psarc")?;
        let whole = |n:&str| read_all(data.open(n)?.as_ref(),PACKAGE_LIMIT);
        let anim = whole("anim-npc.bin")?;
        let mut graph=Graph::load("anim-npc",&anim)?;
        let table=crate::anim_state::parse_module(&graph.dc,sid("anim-npc"))?;
        let sets = AnimSets::parse(&whole("anim-sets.bin")?)?;
        let characters = crate::characters::parse(&whole("spawn-character.bin")?)?;
        let (rig,packages) = crate::characters::rig_of(&characters,"rescuer").context("Rescuer character mount")?;
        assert_eq!(packages,["anim-rescuer-lite","anim-rescuer"]);
        let chain = sets.sets_for(["rescuer"]);
        let wanted = adapter::npc_controller_clips(&graph,&table,&sets,&chain);
        let (_,library) = adapter::NaughtyDogVm::npc_rig(&actors,&rig.unwrap(),&packages,&wanted)?
            .context("genuine loaded base bank")?;
        let clips = adapter::npc_clip_infos(&library, &sets,&chain);
        let ai=whole("ai.bin")?;
        let weapons=whole("weapons.bin")?;
        let parsed = Arc::new(crate::combat::CombatData::parse(&[("ai",&ai),("weapons",&weapons)])?);
        let expected: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/data/nd-rescuer-initial-base-job.json"))?;
        for (map, who, mark) in [
            ("village-2-hub-2a-ingame10.pak","continue-ally-start-position-57","res-waits-17"),
            ("village-3-a-1-ingame10.pak","continue-ally-start-position-7","res-waits-1"),
        ] {
            let pak=crate::mesh::Loaded::read(levels.open(map)?.as_ref(),PACKAGE_LIMIT)?;
            let source=pak.directory.items.iter().filter(|r|r.kind=="SPAWNER_GROUP")
                .flat_map(|r|crate::scene::spawner_records(&pak,r.payload_offset as usize).unwrap())
                .find(|r|r.name==who).context("actual installed Actor declaration")?;
            let name=sid(who);
            let mut stage=Stage{combat:Some(Arc::clone(&parsed)),..Default::default()};
            stage.install_spawner(source.clone());
            stage.declare_npc(name);
            stage.entities.insert(name,vec![596]);
            let mut npc=Npc{name,entity:596,guardian:false,gunout:true,birth:None,consumed_release:None,
                sensor_head:None,sensor_shoulder:None,sensor_socket:None,pair_pose:Vec::new(),
                animator:crate::player::Animator::new(crate::anim_state::Machine {
                    state:sid("s_ambient-idle"),time:0.,previous:None,fade:0.,
                }),sets:chain.clone(),rig:"rescuer-base".to_string()};
            assert!(drive(&stage,&mut npc,&mut graph,&table,&clips,&sets).is_none(),
                "a loaded drawable does not create an Animator weak life");
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            assert_ne!(npc.animator.machine.state,profile(&source,&stage).unwrap().0);
            let made=drive(&stage,&mut npc,&mut graph,&table,&clips,&sets).context("same-life real controller job")?;
            let native=&expected[mark];
            assert_eq!(made.life,(name,596,stage.binding_generation(name)));
            assert_eq!(u64::from(made.state),native["state"].as_u64().unwrap());
            assert_eq!(sid(native["clip"].as_str().unwrap()),made.primary);
            assert!((made.rate-native["rate"].as_f64().unwrap() as f32).abs()<1e-7);
            assert_eq!(f64::from(made.motion),native["motion"].as_f64().unwrap());
            assert_eq!(f64::from(made.phase),native["phase"].as_f64().unwrap());
            assert_eq!(npc.animator.machine.state,made.state);
            assert!(npc.animator.machine.previous.is_none());
            assert!(npc.animator.main_sample().is_none(), "no renderer pose sample is used");
            assert!(drive(&stage,&mut npc,&mut graph,&table,&clips,&sets).is_none(), "not a second receipt");
            let mut stale=crate::player::Animator::new(crate::anim_state::Machine::new(&table));
            assert!(stale.observe_npc_birth(made.life));
            assert!(stale.bind_initial_npc_base(made.life,made.state,made.primary,&clips[&made.primary]));
            stale.machine.force(made.state,0.4);
            assert!(stale.release_initial_npc_birth(made.life).is_none(),
                "a replacement animation with the same SID cannot borrow the old head");
            let ceiling = 0.9999_f32;
            assert!(InitialNpcJob{motion:ceiling,..made}.releases_birth());
            assert!(!InitialNpcJob{motion:f32::from_bits(ceiling.to_bits()-1),..made}.releases_birth());
            let barrier=0.9_f32;
            let intro=InitialNpcJob{state:0x34a9_9977,motion:1.,phase:barrier,..made};
            assert!(!intro.releases_birth());
            assert!(InitialNpcJob{phase:f32::from_bits(barrier.to_bits()+1),..intro}.releases_birth());
            assert!(World::kill(&mut stage,name));
            assert!(drive(&stage,&mut npc,&mut graph,&table,&clips,&sets).is_none(), "retired source");
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            // Exposes wrong-life binding while old animation is still in
            // this drawable. A missing native primary does not pass based
            // on a recognized state, or get a second chance in that life.
            let mut missing=clips.clone();
            assert!(missing.remove(&made.primary).is_some());
            assert!(drive(&stage,&mut npc,&mut graph,&table,&missing,&sets).is_none());
            assert!(npc.animator.release_initial_npc_birth(made.life).is_none());
            assert!(drive(&stage,&mut npc,&mut graph,&table,&clips,&sets).is_none());
            assert!(World::kill(&mut stage,name));
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            let respawn=drive(&stage,&mut npc,&mut graph,&table,&clips,&sets).context("new actual cold job")?;
            assert_ne!(made.life,respawn.life);
            assert_eq!((made.primary,made.rate),(respawn.primary,respawn.rate));
            assert!(World::kill(&mut stage,name));
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            let pending=observe(&stage,&mut npc).context("born before a real controller tick")?;
            assert!(World::kill(&mut stage,name));
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            assert!(step(pending,&stage,&mut npc,&mut graph,&table,&clips,&sets).is_none());
            assert!(observe(&stage,&mut npc).is_some(), "one fresh update admits the new weak life");
            assert!(drive(&stage,&mut npc,&mut graph,&table,&clips,&sets).is_none(),
                "a skipped first update does not recover the cold token in a later update");
        }
        Ok(())
    }
}
