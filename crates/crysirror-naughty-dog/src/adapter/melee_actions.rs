// SPDX-License-Identifier: MPL-2.0
//! UC3 two-participant actions. Forced lists are hashes in melee.bin,
//! not clip names or indices in player-combos.bin.
use super::{ScriptPair, Stage, World, movie_load, sid};
use crate::{
    dc::Dc,
    ss::{Animate, Runtime},
};
use anyhow::{Context, Result, ensure};

#[derive(Clone, Copy)]
pub(super) struct Action {
    id: u32,
    clips: [u32; 2],
    predicate: u32,
    callback: u32,
}

#[derive(Clone, Copy)]
pub(super) struct Playing {
    action: Action,
    owner: ScriptPair,
}

fn candidates(dc: &Dc, list: u32) -> Result<Vec<u32>> {
    let Some(module) = dc.module(sid("melee")) else {
        return Ok(Vec::new());
    };
    let m = &dc.mem;
    for &(_, map) in &module.entries {
        if m.type_of(map)? != 0x05dc_df85 {
            continue;
        }
        let count = m.u32(map)?;
        ensure!(count <= 65536, "melee list map size");
        let keys = m.u32(map + 4)?;
        let values = m.u32(map + 8)?;
        for i in 0..count {
            if m.u32(keys + 4 * i)? != list {
                continue;
            }
            let row = m.u32(values + 4 * i)?;
            let n = m.u32(row)?;
            ensure!(n <= 4096, "melee action list size");
            let ids = m.u32(row + 4)?;
            return (0..n).map(|j| m.u32(ids + 4 * j)).collect();
        }
    }
    Ok(Vec::new())
}

fn paired(dc: &Dc, id: u32) -> Result<Option<Action>> {
    let Some(&at) = dc.symbols.get(&id) else {
        return Ok(None);
    };
    let m = &dc.mem;
    if m.type_of(at)? != 0x187b_b094 || m.u32(at)? != id {
        return Ok(None);
    }
    let mut clips = [0; 2];
    for (k, clip) in clips.iter_mut().enumerate() {
        let track = m.u32(at + 0x18 + 4 * k as u32)?;
        if track == 0 || m.type_of(track)? != 0xfcae_612c || m.u32(track)? != 2 {
            return Ok(None);
        }
        *clip = m.u32(track + 4)?;
    }
    let predicate = m.u32(at + 0x24)?;
    let table = m.u32(at + 0x2c)?;
    if predicate == 0
        || m.type_of(predicate)? != sid("script-lambda")
        || table == 0
        || m.u32(table)? != 1
    {
        return Ok(None);
    }
    let event = m.u32(table + 4)?;
    if m.u32(event)? != 0 || m.u32(event + 4)? != 0 || m.u32(event + 16)? != 0x2400_0000 {
        return Ok(None);
    }
    let callback = m.u32(event + 8)?;
    if callback == 0 || m.type_of(callback)? != sid("script-lambda") {
        return Ok(None);
    }
    Ok(Some(Action {
        id,
        clips,
        predicate,
        callback,
    }))
}

// A grounded attack must not replace the foreground controller while
// the original script is awaiting its completion. The script can still
// read the raw pad during the sequence.
pub(super) fn blocks_press(stage: &Stage) -> bool {
    stage
        .animations
        .get(&sid("player"))
        .is_some_and(|track| !track.additive_reaction() && track.controller_busy(stage.now))
}

pub(super) fn press(
    rt: &mut Runtime,
    stage: &mut Stage,
    index: &movie_load::ClipIndex,
    target: u32,
    position: [f32; 3],
    yaw: f32,
) -> Result<bool> {
    let list = rt.inner.player_attack_list;
    if list == 0 {
        return Ok(false);
    }
    if stage.playing_action.is_some() {
        return Ok(true);
    }
    let player = sid("player");
    if !stage.entities.contains_key(&target) || stage.npc(target) != Some(false) {
        return Ok(false);
    }
    for id in candidates(&rt.dc, list)? {
        let Some(action) = paired(&rt.dc, id)? else {
            continue;
        };
        if !index
            .values()
            .any(|bank| action.clips.iter().all(|id| bank.contains(id)))
        {
            continue;
        }
        // Preserve the list order and evaluate the original range/facing
        // function against both live locators before changing either actor.
        let accepted = rt.run_lambda(
            stage,
            action.predicate,
            &[id, player, target, 0, 0, 0, 0, 0, 0],
        )?;
        stage.log(format!(
            "melee list {list:08x} action {id:08x} predicate {accepted}"
        ));
        if accepted == 0 {
            continue;
        }
        let opts = Animate {
            locator: Some((position, glam::Quat::from_rotation_y(yaw).to_array())),
            ..Default::default()
        };
        ensure!(
            stage.animate(player, action.clips[0], &opts)
                && stage.animate(target, action.clips[1], &opts),
            "UC3 paired action failed to bind"
        );
        let owner = ScriptPair {
            target,
            serial: [stage.animation_token(player), stage.animation_token(target)],
            main: true,
        };
        stage.close_sync = None;
        stage.script_pair = Some(owner);
        stage.playing_action = Some(Playing { action, owner });
        return Ok(true);
    }
    Ok(false)
}

pub(super) fn advance(rt: &mut Runtime, stage: &mut Stage) -> Result<()> {
    let Some(playing) = stage.playing_action.take() else {
        return Ok(());
    };
    let Playing { action, owner } = playing;
    let player = sid("player");
    if stage.npc(owner.target) != Some(false) {
        return Ok(());
    }
    let mut pending = false;
    for (i, actor) in [player, owner.target].into_iter().enumerate() {
        let Some(track) = stage.animations.get(&actor) else {
            return Ok(());
        };
        if track.serial != owner.serial[i] || track.failed || track.clip != action.clips[i] {
            return Ok(());
        }
        pending |= track.duration.is_none();
    }
    if pending {
        stage.playing_action = Some(playing);
        return Ok(());
    }
    let primary = &stage.animations[&player];
    if primary.elapsed(stage.now) < primary.duration.context("primary action duration")? {
        stage.playing_action = Some(playing);
        return Ok(());
    }
    // Deliver the original lambda once, while its source pair still owns
    // both tracks. A cancelled or replaced participant cannot complete it.
    rt.run_lambda(
        stage,
        action.callback,
        &[action.id, player, owner.target, 0, 0],
    )?;
    stage.log(format!(
        "melee action {:08x} callback {:08x}",
        action.id, action.callback
    ));
    Ok(())
}

#[cfg(all(test, feature = "runtime"))]
#[test]
#[ignore = "requires UC3 bin.psarc and actor33.psarc"]
fn uc3_disc_attack_predicate_and_interrupted_callback() -> Result<()> {
    let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
    let source = super::tests::installed_archive_at(&base, "uc3-action", "bin.psarc")?;
    let actors = super::tests::installed_archive_at(&base, "uc3-pair", "actor33.psarc")?;
    let mut dc = Dc::default();
    dc.uc3 = true;
    for module in ["script-user-funcs", "melee-script-funcs", "melee"] {
        dc.load(
            sid(module),
            &crate::game::ModuleSource::read(&source, module)?,
        )?;
    }
    assert_eq!(
        candidates(&dc, 0x3e0077e8)?,
        [0x42650c13, 0x0a1c94ce, 0x2c8f1f6d]
    );
    let mut rt = Runtime::new(dc);
    let mut stage = Stage::default();
    let id = sid("npc-upstairs-thug-1");
    let player = sid("player");
    stage.npc_spawners.insert(id);
    stage.visible.insert(id);
    stage.entities.insert(id, vec![]);
    stage.player_locator = Some(([0.; 3], glam::Quat::IDENTITY.to_array()));
    rt.call_for_test(&mut stage, "melee-force-player-attack-list", &[0xcac67fb8])?;
    let index = movie_load::clip_index(&actors, ["anim-london-pub-upstairs.pak".to_owned()].into());
    for (distance, angle, expected) in [
        (3., std::f32::consts::PI, false),
        (1., 0., false),
        (1., std::f32::consts::PI, true),
    ] {
        stage.poses.insert(
            id,
            glam::Mat4::from_rotation_translation(
                glam::Quat::from_rotation_y(angle),
                glam::Vec3::Z * distance,
            ),
        );
        assert_eq!(
            press(&mut rt, &mut stage, &index, id, [0.; 3], 0.)?,
            expected,
            "distance {distance}, angle {angle}"
        );
    }
    assert_eq!(
        stage.animations[&player].clip,
        sid("pub-upstairs-tutorial-t1-finisher-enter-hero")
    );
    assert_eq!(
        stage.animations[&id].clip,
        sid("pub-upstairs-tutorial-t1-finisher-enter-thug-1")
    );
    assert!(blocks_press(&stage));
    assert_eq!(
        rt.call_for_test(&mut stage, "get-object-anim", &[player, 0xffff])?,
        sid("pub-upstairs-tutorial-t1-finisher-enter-hero")
    );
    stage.animations.get_mut(&id).unwrap().failed = true;
    advance(&mut rt, &mut stage)?;
    assert!(stage.playing_action.is_none());
    assert!(!stage.character_in_melee(player));
    Ok(())
}
