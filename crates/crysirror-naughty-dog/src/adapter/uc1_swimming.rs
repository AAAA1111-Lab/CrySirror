// SPDX-License-Identifier: MPL-2.0
//! Narrow live bridge for the original Dive Boat paired swim-failure cue.
//! Authority belongs to the admitted player and current stock manager, not
//! a splash effect or the shared script's standing request to arm.
use super::{LevelSpawnPlayer, NaughtyDogVm, RigRef, Session, Stage};
use crate::dc::sid;
use crate::ss::{Animate, TaskIncarnation, World};
use crate::task::Activation;
use crate::uc1_encounter::{SWIM_HERO_CLIP, SWIM_PIRATE_CLIP, SwimFailureCue, SwimFailureOp};
use anyhow::Result;
use crysirror_core::service::HostServices;

const PLAYER: u32 = sid("player");
const PUPPET: u32 = sid("pirate-swimmer-drowning-1");

pub(super) struct LiveCue {
    player: LevelSpawnPlayer,
    task: TaskIncarnation,
    clock: SwimFailureCue,
    puppet_generation: Option<u64>,
    hero_animation: Option<u64>,
    pub(super) failed: bool,
}

pub(super) fn tick(now: f64) -> u64 { (now * 300.).round() as u64 }

fn current_puppet(stage: &Stage, generation: Option<u64>) -> bool {
    generation == Some(stage.binding_generation(PUPPET))
        && stage.visible.contains(&PUPPET)
        && stage.entities.get(&PUPPET).is_some_and(|ids| ids.len() == 1)
}

pub(super) fn poll(vm: &NaughtyDogVm, host: &mut dyn HostServices, session: &mut Session) -> Result<()> {
    if !session.started || session.streaming { return Ok(()); }
    let now = tick(session.stage.now);
    let entry = session.stage.uc1_dive_swim_entry.take();
    let mut live = session.stage.uc1_live_swim_cue.take();

    if live.is_none()
        && let Some((player, id)) = entry
        && session.stage.current_player_component() == Some(player)
        && session.stage.uc1_swim_igc() == Some(id)
        && session.stage.player_killed.is_none() && session.death.is_none()
        && session.plan.as_ref().is_some_and(|p| p.level == "dive-boat")
        && let Some(game) = &session.game
        && let Some(task) = game.rt.task_incarnation()
        && let Some(at) = game.rt.inner.task
        && game.rt.uc1_dive_playable_retry(at)?.is_some()
        && game.rt.inner.tasks.activation(&game.rt.dc, at)? == Activation::Running
        && let Some(definition) = game.uc1_igc_definition(id)
        && let Some(clock) = SwimFailureCue::start(definition, &game.rt.dc, now)?
    {
        // Require both exact clips to bind; otherwise keep ordinary water
        // contact instead of leaving an unsupported revision in a dead end.
        let puppet_rig = session.stage.entities.get(&PUPPET)
            .filter(|ids| ids.len() == 1 && !session.stage.visible.contains(&PUPPET))
            .and_then(|ids| session.entity_rigs.get(&ids[0])).cloned();
        if let Some(rig) = puppet_rig
            && (matches!(&rig, RigRef::Npc(_)) || matches!(&rig, RigRef::Own(art) if art == "pir-smg-10a"))
            && session.stage.uc1_dive_swim_puppet
            && session.stage.uc1_action_pack_reference(PLAYER, sid(SWIM_HERO_CLIP)).is_some()
        {
            let ready = vm.animation_library(host, session, &RigRef::Player, sid(SWIM_HERO_CLIP), false)
                .and_then(|_| vm.animation_library(host, session, &rig, sid(SWIM_PIRATE_CLIP), false));
            match ready {
                Ok(_) => live = Some(LiveCue {
                    player, task, clock, puppet_generation: None, hero_animation: None, failed: false,
                }),
                Err(error) => session.stage.log(format!("UC1 Dive Boat swim cue controller binding: {error:#}")),
            }
        }
    }

    let Some(mut live) = live else { return Ok(()); };
    let owner_alive = session.stage.current_player_component() == Some(live.player)
        && session.game.as_ref().and_then(|g| g.rt.task_incarnation()) == Some(live.task);
    if !owner_alive {
        if current_puppet(&session.stage, live.puppet_generation) {
            session.stage.animations.remove(&PUPPET);
            session.stage.kill(PUPPET);
        }
        if live.hero_animation == session.stage.animations.get(&PLAYER).map(|a| a.serial) {
            session.stage.animations.remove(&PLAYER);
        }
        if live.failed {
            if let Some(game) = session.game.as_mut() {
                game.rt.cancel_uc1_dive_swim_fail(live.task);
            }
            session.stage.player_killed = None;
        }
        return Ok(());
    }
    let reference = session.stage.uc1_action_pack_reference(PLAYER, sid(SWIM_HERO_CLIP));
    let puppet_bound = current_puppet(&session.stage, live.puppet_generation);
    let dead = session.death.is_some() || session.stage.player_killed.is_some();
    for operation in live.clock.poll(now, owner_alive, dead, reference.is_some(), puppet_bound) {
        match operation {
            SwimFailureOp::BirthPuppet => {
                if session.stage.spawn(PUPPET) && session.stage.visible.contains(&PUPPET) {
                    live.puppet_generation = Some(session.stage.binding_generation(PUPPET));
                }
            }
            SwimFailureOp::CancelCue => {
                if current_puppet(&session.stage, live.puppet_generation) {
                    session.stage.animations.remove(&PUPPET);
                    session.stage.kill(PUPPET);
                }
                return Ok(());
            }
            SwimFailureOp::PairAnimations => {
                // 186e60 copies the option floats (rate 1, blend 0)
                // and 1872fc takes the explicit AP for the pirate only.
                let base = Animate { rate: Some(1.), blend_in: Some(0.), ..Default::default() };
                if session.stage.animate(PLAYER, sid(SWIM_HERO_CLIP), &base) {
                    live.hero_animation = Some(session.stage.animation_token(PLAYER));
                }
                session.stage.animate(PUPPET, sid(SWIM_PIRATE_CLIP), &Animate { locator: reference, ..base });
            }
            // HostServices has no vibration transport. No fake success
            // or audio substitution for the independent stock rumble lane.
            SwimFailureOp::StartRumble => (),
            SwimFailureOp::FailActiveTask => {
                if let Some(game) = session.game.as_mut()
                    && game.rt.queue_uc1_dive_swim_fail(live.task, now)?
                {
                    // The original disable-death-sound (2c3aa8 ->
                    // 226f08) precedes the no-animation request. This
                    // route does not start generic death music or clear
                    // the paired animation. TaskManager owns Continue.
                    session.stage.kill_player(false, true, f32::from_bits(0x3d88_8889));
                    live.failed = true;
                } else {
                    if current_puppet(&session.stage, live.puppet_generation) {
                        session.stage.animations.remove(&PUPPET);
                        session.stage.kill(PUPPET);
                    }
                    return Ok(());
                }
            }
        }
    }
    session.stage.uc1_live_swim_cue = Some(live);
    Ok(())
}

#[cfg(all(test, feature = "runtime"))]
#[test]
#[ignore = "uses original UC1 Dive Boat assets and the real CPU host"]
fn uc1_retail_swim_failure_plays_pair_and_reloads_the_current_checkpoint() -> Result<()> {
    use super::{ClientId, Config};
    const CLIENT: ClientId = ClientId(1);
    use anyhow::Context;
    use serde_json::json;

    let disc = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let game_root = disc.ancestors().nth(4).context("installed PS3 game directory")?;
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
    }
    let writable = std::env::temp_dir().join(format!("crysirror-uc1-swim-host-{}", std::process::id()));
    std::fs::create_dir(&writable)?;
    let scratch = Scratch(writable);
    let task = "dive-boat/encounter-first-wave";
    let project = serde_json::from_value(json!({
        "schema":2,"name":"UC1 retail swim failure host","content_revision":"1","canvas":[1280,720],
        "assets":"PS3_GAME","clients":[{"name":"manual-fixture","adapter":"crysirror-script-v1","game":"transport","program":[]}]
    }))?;
    // This fixture owns the live native adapter to seed one physical
    // input pose. A halted validation client owns only storage and lets
    // the real Runtime publish each host batch, without constructing a
    // second Naughty Dog game or retaining uploads across load steps.
    let registry = crysirror_runtime::AdapterRegistry::default();
    let mut runtime = crysirror_runtime::runtime::Runtime::with_asset_root(project, game_root, &scratch.0, registry)?;
    let config = Config { title: Some("uc1".into()), task: Some(task.into()), language: Some(2), ..Default::default() };
    let mut vm = NaughtyDogVm::new(CLIENT, config)?;
    let mut session = vm.boot(&mut runtime.host)?;
    let ready = |session: &mut Session, runtime: &mut crysirror_runtime::runtime::Runtime| -> Result<()> {
        for _ in 0..4000 {
            if session.pending.is_empty() { break; }
            vm.load_next(&mut runtime.host, session)?;
            runtime.tick(0, super::InputFrame::default())?;
            if !session.pending.is_empty() { std::thread::sleep(std::time::Duration::from_millis(2)); }
        }
        anyhow::ensure!(session.pending.is_empty() && session.started, "cold checkpoint did not publish");
        Ok(())
    };
    ready(&mut session, &mut runtime)?;
    let initial_player = session.stage.current_player_component().context("continued Player")?;
    let initial_task = session.game.as_ref().and_then(|game| game.rt.task_incarnation()).context("continued task")?;
    let cp = session.player.as_ref().context("live Player")?.position;
    let id = sid("dive-boat-swim-death");
    assert!(!session.stage.visible.contains(&PUPPET));
    // Advance the stock common encounter lane (not a synthetic arm signal).
    for step in 0..=160 {
        session.stage.now = f64::from(step) / 10.;
        let game = session.game.as_mut().unwrap();
        game.tick(session.modules.as_ref().unwrap(), &mut session.stage)?;
        if session.stage.uc1_swim_igc() == Some(id) { break; }
    }
    assert_eq!(session.stage.uc1_swim_igc(), Some(id));
    assert!(session.stage.uc1_dive_river_contact(cp.into()).is_none(), "authored deck is dry");
    poll(&vm, &mut runtime.host, &mut session)?;
    assert!(session.stage.uc1_live_swim_cue.is_none());

    // An underwater rigid placement, still queried against the installed
    // original collision grid. No forced task/IGC/actor/set-visible event.
    let feet = glam::Vec3::new(-11., -3., 20.);
    session.player.as_mut().unwrap().position = feet.to_array();
    let rotation = glam::Quat::IDENTITY.to_array();
    session.stage.player_locator = Some((feet.to_array(), rotation));
    session.stage.now = 15.;
    assert!(session.stage.uc1_dive_river_contact(feet).is_some());
    assert_eq!(session.stage.uc1_dive_swim_entry.map(|x| x.1), Some(id));
    poll(&vm, &mut runtime.host, &mut session)?;
    assert!(session.stage.uc1_dive_swim_puppet);
    assert!(session.stage.uc1_live_swim_cue.is_some(), "original pair rejected: {:?}",
        session.stage.log.iter().rev().take(10).collect::<Vec<_>>());
    assert!(session.stage.visible.contains(&PUPPET));
    assert_eq!(session.stage.foreground_animation(PLAYER), None);

    session.stage.now = 16.;
    let hero_reference = session.stage.uc1_action_pack_reference(PLAYER, sid(SWIM_HERO_CLIP)).unwrap();
    poll(&vm, &mut runtime.host, &mut session)?;
    let mut world = Vec::new();
    vm.script_animations(&mut runtime.host, &mut session, &mut world, None, None, None);
    let body = |actor, clip, entity| -> Result<()> {
        let animation = session.stage.animations.get(&actor).context("live paired transport")?;
        assert_eq!(animation.clip, sid(clip));
        assert!(animation.source.is_some() && animation.root.is_some() && !animation.failed);
        assert!(world.iter().any(|op| op["op"] == "set_animation" && op["id"] == entity
            && op["animation"]["layers"].as_array().is_some_and(|layers| layers.iter().any(|row| row["clip"] == clip))),
            "decoded pair not published as a host animation: {world:?}");
        Ok(())
    };
    body(PLAYER, SWIM_HERO_CLIP, initial_player.entity)?;
    body(PUPPET, SWIM_PIRATE_CLIP, session.stage.entities[&PUPPET][0])?;
    assert_eq!(session.stage.animations[&PUPPET].options.locator, Some(hero_reference));
    assert!(session.stage.animations[&PLAYER].options.locator.is_none());
    let mut submitted = std::mem::take(&mut session.stage.ops);
    submitted.append(&mut world);
    runtime.host.submit_engine(CLIENT, 1, &serde_json::to_vec(&json!({"layers":[],"world":submitted}))?)?;
    runtime.tick(0, super::InputFrame::default())?;
    let live = runtime.host.engine.world.entities(CLIENT);
    for (name, clip) in [("hero-divesuit:dive-boat-continue-player-1", SWIM_HERO_CLIP),
        ("pir-smg-10a:pirate-swimmer-drowning-1", SWIM_PIRATE_CLIP)]
    {
        let (_, _, body) = live.iter().find(|(_,_,body)| body.name == name).context("loaded pair drawable")?;
        assert!(body.visible && body.geometry.is_some());
        assert!(body.animation.as_ref().is_some_and(|a| a.layers.iter().any(|x| x.clip == clip)));
    }

    session.stage.now = 17.5;
    poll(&vm, &mut runtime.host, &mut session)?;
    assert!(session.stage.uc1_live_swim_cue.as_ref().unwrap().failed);
    assert_eq!(session.stage.player_killed, Some((false, true, f32::from_bits(0x3d88_8889))));
    assert!(session.game.as_ref().unwrap().rt.inner.task_change.is_none());
    session.stage.now = 21.49;
    vm.restart_requested_task(&mut runtime.host, &mut session)?;
    assert_eq!(session.game.as_ref().unwrap().rt.task_incarnation(), Some(initial_task));
    session.stage.now = 21.5;
    vm.restart_requested_task(&mut runtime.host, &mut session)?;
    assert_ne!(session.game.as_ref().unwrap().rt.task_incarnation(), Some(initial_task));
    assert_eq!(session.plan.as_ref().unwrap().name, "encounter-first-wave");
    assert!(!session.started);
    assert!(session.stage.player_killed.is_none());
    ready(&mut session, &mut runtime)?;
    assert_eq!(session.player.as_ref().unwrap().position, cp);
    assert!(session.stage.uc1_live_swim_cue.is_none() && !session.stage.visible.contains(&PUPPET));
    Ok(())
}
