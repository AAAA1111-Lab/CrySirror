// SPDX-License-Identifier: MPL-2.0
//! A resident package can be held for the next level. Its state scripts
//! and automatic foreground actors need not be running yet.
//!
//! BCAS20097 BA9D0 → BA258 → C11F8 → BABF0 → B51D0 changes the display
//! bit independently of residency. B4E40 checks level+10 bit 0 before
//! enabling both B4B68 (regions) and 816C0 (spawner groups). This handles
//! that necessary condition at first dispatch only. It does not implement
//! retail's additional age/bit 3 checks or tear down processes on unload.

use super::{Game, Session, SpawnerRecord, Stage, sid};
use anyhow::{Context, Result};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Scripts {
    pub spawners: Vec<SpawnerRecord>,
    pub regions: Vec<usize>,
    pub actors: Vec<ActorBirth>,
}

pub(super) struct ActorBirth {
    pub name: u32,
    pub entity: u32,
    pub idle: Option<serde_json::Value>,
}

/// 816C0 → 811C0 → 80E00. Only defer an otherwise automatic, named
/// root SimpleActor until its level can dispatch. Keep explicit spawns,
/// other process classes, child transforms and the asset viewer separate.
/// The entity is still allocated so this never changes package load ticks.
pub(super) fn initial_visibility(
    record: &SpawnerRecord,
    task: bool,
    alternate: bool,
) -> (bool, bool) {
    let automatic = record.flags & super::NO_AUTO_BIRTH == 0;
    let deferred = task
        && alternate
        && automatic
        && record.process_type == sid("SimpleActor")
        && record.parent.is_none()
        && !record.name.is_empty();
    (!task || (automatic && !deferred), deferred)
}

/// Only an explicit mask on every resident owner can hold a group.
fn held(owners: &[u32], stage: &Stage) -> bool {
    let mut resident = owners
        .iter()
        .filter(|id| stage.levels.contains(*id))
        .peekable();
    resident.peek().is_some() && resident.all(|id| stage.script_disabled_levels.contains(id))
}

#[derive(Default)]
pub(super) struct Pending(Vec<(Vec<u32>, Scripts)>);

impl Pending {
    pub fn register(
        &mut self,
        package: &str,
        levels: &BTreeMap<String, crate::Level>,
        scripts: Scripts,
    ) {
        if scripts.spawners.is_empty() && scripts.regions.is_empty() && scripts.actors.is_empty() {
            return;
        }
        let owners = levels
            .iter()
            .filter(|(_, level)| level.packages.iter().any(|item| item == package))
            .map(|(name, _)| sid(name))
            .collect();
        self.0.push((owners, scripts));
    }

    /// First automatic birth only, not lifetime management. An explicit
    /// script activation while resident wins; do not restart its animation.
    pub fn release_actors(&mut self, stage: &mut Stage) {
        for (owners, batch) in &mut self.0 {
            if batch.actors.is_empty() || held(owners, stage) {
                continue;
            }
            for ActorBirth { name, entity, idle } in batch.actors.drain(..) {
                if !stage.visible.contains(&name) && stage.set_visible(name, true) {
                    stage.note_game_object_birth(name);
                    stage
                        .ground
                        .enable_body(entity, !stage.inert.contains(&name));
                    if let Some(op) = idle {
                        stage.ops.push(op);
                    }
                }
            }
        }
    }

    fn drain_ready(&mut self, stage: &Stage) -> Scripts {
        let mut ready = Scripts::default();
        self.0.retain_mut(|(owners, batch)| {
            if held(owners, stage) {
                return true;
            }
            ready.spawners.append(&mut batch.spawners);
            ready.regions.append(&mut batch.regions);
            false
        });
        ready
    }
}

/// Start each eligible group once, in the same spawner-then-region order
/// as the unfiltered path. Re-evaluation never replays a finished process.
pub(super) fn start(session: &mut Session, visibility_only: bool) -> Result<usize> {
    let (Some(game), Some(modules)) = (&mut session.game, &session.modules) else {
        return Ok(0);
    };
    // Cached levels can become active without any load step.
    session.level_scripts.release_actors(&mut session.stage);
    let ready = session.level_scripts.drain_ready(&session.stage);
    if visibility_only && ready.spawners.is_empty() && ready.regions.is_empty() {
        return Ok(0);
    }
    // UC3 levels name their script modules with `symbol` directives.
    let symbols: Vec<String> = session.plan.iter().flat_map(|p| p.levels.iter())
        .filter_map(|l| session.all_levels.get(l)).flat_map(|l| l.symbols.iter().cloned()).collect();
    game.load_symbols(modules, &mut session.stage, &symbols)?;
    let n = game.start(modules, &mut session.stage, &ready.spawners)?;
    start_regions(game, &session.stage, ready.regions)?;
    Ok(n)
}

pub(super) fn start_regions(
    game: &mut Game,
    stage: &Stage,
    indices: impl IntoIterator<Item = usize>,
) -> Result<()> {
    for index in indices {
        let region = &stage.regions[index].0;
        if let Some(script) = region.state_script
            && game.rt.process_by_name(region.id).is_none()
        {
            if !game.rt.dc.symbols.contains_key(&script) {
                game.rt.inner.error(format!(
                    "region {} state script {script:#010x} is not loaded",
                    region.name
                ));
                continue;
            }
            game.rt
                .spawn(region.id, script, Some(region.id))
                .with_context(|| format!("region {} state script {script:#010x}", region.name))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(name: &str) -> SpawnerRecord {
        SpawnerRecord {
            name: name.into(),
            art_group: None,
            process_type: 0xc013_a7cd,
            flags: 0,
            position: [0.; 3],
            rotation: [0., 0., 0., 1.],
            properties: vec![(
                crate::game::PROP_STATE_SCRIPT,
                crate::ss::Property::Str(name.into()),
            )],
            parent: None,
        }
    }
    fn setup() -> (Pending, Stage) {
        let mut stage = Stage::default();
        let mut queue = Pending::default();
        let train = sid("train-wreck-b");
        let sewer = sid("museum-sewer-start");
        // level-load-train-wreck-first-1, scheme 4
        stage.levels.extend([train, sewer]);
        stage.script_disabled_levels.insert(sewer);
        queue.0.push((
            vec![train],
            Scripts {
                spawners: vec![script("active")],
                regions: vec![1],
                ..Scripts::default()
            },
        ));
        queue.0.push((
            vec![sewer],
            Scripts {
                spawners: vec![
                    script("ss-museum-start-flynn-controller-1"),
                    script("ss-flashlight-controller-2"),
                    script("ss-start-hint-controller-1"),
                    script("ss-sewer-start-1"),
                ],
                regions: vec![2, 3],
                ..Scripts::default()
            },
        ));
        queue.0.push((
            vec![train],
            Scripts {
                spawners: vec![script("later")],
                regions: vec![4],
                ..Scripts::default()
            },
        ));
        (queue, stage)
    }

    #[test]
    fn hidden_cache_does_not_start_before_its_live_level_or_replay_after_release() {
        let (mut queue, mut stage) = setup();
        let train = queue.drain_ready(&stage);
        assert_eq!(
            train
                .spawners
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["active", "later"]
        );
        assert_eq!(train.regions, [1, 4]);
        assert!(queue.drain_ready(&stage).spawners.is_empty());
        stage.script_disabled_levels.clear();
        let sewer = queue.drain_ready(&stage);
        assert_eq!(sewer.spawners.len(), 4);
        assert_eq!(sewer.spawners[3].name, "ss-sewer-start-1");
        assert_eq!(sewer.regions, [2, 3]);
        stage
            .script_disabled_levels
            .insert(sid("museum-sewer-start"));
        assert!(queue.drain_ready(&stage).regions.is_empty());
        stage.script_disabled_levels.clear();
        assert!(queue.drain_ready(&stage).regions.is_empty());
        assert!(queue.0.is_empty());
    }

    #[test]
    fn package_registration_retains_unknown_and_shared_resident_owners() {
        let (_, mut stage) = setup();
        let mut pending = Pending::default();
        let levels = BTreeMap::from([
            (
                "museum-sewer-start".into(),
                crate::Level {
                    packages: vec!["shared".into()],
                    ..Default::default()
                },
            ),
            (
                "train-wreck-b".into(),
                crate::Level {
                    packages: vec!["shared".into()],
                    ..Default::default()
                },
            ),
            (
                "other".into(),
                crate::Level {
                    packages: vec!["shared".into()],
                    ..Default::default()
                },
            ),
        ]);
        let enqueue = |pending: &mut Pending| {
            for (index, name) in ["shared", "unknown"].iter().enumerate() {
                pending.register(
                    name,
                    &levels,
                    Scripts {
                        spawners: vec![],
                        regions: vec![index],
                        ..Scripts::default()
                    },
                )
            }
        };
        enqueue(&mut pending);
        assert_eq!(pending.drain_ready(&stage).regions, [0, 1]);
        stage.script_disabled_levels.insert(sid("train-wreck-b"));
        enqueue(&mut pending);
        assert_eq!(pending.drain_ready(&stage).regions, [1]);
        stage.script_disabled_levels.remove(&sid("train-wreck-b"));
        assert_eq!(pending.drain_ready(&stage).regions, [0]);
    }
    #[test]
    fn only_auto_root_simple_actor_waits_and_explicit_activation_wins() {
        let mut r = script("held-clip");
        assert_eq!(initial_visibility(&r, true, true), (true, false));
        r.process_type = sid("SimpleActor");
        assert_eq!(initial_visibility(&r, true, true), (false, true));
        assert_eq!(initial_visibility(&r, true, false), (true, false));
        r.parent = Some("some-parent".into());
        assert_eq!(initial_visibility(&r, true, true), (true, false));
        r.parent = None;
        r.flags = super::super::NO_AUTO_BIRTH;
        assert_eq!(initial_visibility(&r, true, true), (false, false));
        assert_eq!(initial_visibility(&r, false, true), (true, false));

        let (mut pending, mut stage) = setup();
        let name = sid(&r.name);
        stage.entities.insert(name, vec![10]);
        pending.0[1].1.actors.push(ActorBirth {
            name,
            entity: 10,
            idle: Some(serde_json::json!({"op":"set_animation","id":10})),
        });
        pending.release_actors(&mut stage);
        assert!(stage.ops.is_empty());
        assert!(stage.set_visible(name, true));
        stage.ops.clear();
        stage.script_disabled_levels.clear();
        pending.release_actors(&mut stage);
        assert!(stage.ops.is_empty());
        assert!(stage.set_visible(name, false));
        pending.release_actors(&mut stage);
        assert!(!stage.visible.contains(&name));
    }

    #[cfg(feature = "runtime")]
    #[test]
    #[ignore = "requires local BCAS20097 via UNCHARTED2_ROOT"]
    fn installed_train_masks_the_preloaded_museum_ladder_until_first_birth() -> Result<()> {
        use super::super::{PACKAGE_LIMIT, tests::installed_archive};
        use crysirror_core::vfs::VfsProvider;
        use glam::{Mat4, Quat, Vec3};
        let a = installed_archive("actor-sewer-resident", "pak22.psarc")?;
        let load = |name: &str| crate::mesh::Loaded::read(a.open(name)?.as_ref(), PACKAGE_LIMIT);
        let world = load("world-train-wreck-first-ingame10.pak")?;
        let at = world
            .directory
            .items
            .iter()
            .find(|i| i.kind == "REGION_TREE")
            .context("world regions")?
            .payload_offset as usize;
        let volume = crate::region::load_regions(&world, at)?
            .into_iter()
            .find(|r| r.name == "level-load-train-wreck-first-1")
            .context("streaming volume")?;
        let (resident, invisible) = crate::region::levels(&volume, 4);
        let sewer = "museum-sewer-start";
        assert!(resident.iter().any(|n| n == sewer) && invisible.iter().any(|n| n == sewer));
        let pkg = "museum-sewer-start-ingame10";
        let pak = load(&format!("{pkg}.pak"))?;
        let mut records = vec![];
        for item in pak
            .directory
            .items
            .iter()
            .filter(|e| e.kind == "SPAWNER_GROUP")
        {
            records.extend(crate::scene::spawner_records(
                &pak,
                item.payload_offset as usize,
            )?);
        }
        let s = records
            .iter()
            .find(|r| r.name == "boost-ladder-1")
            .context("ladder")?;
        assert_eq!(s.art_group.as_deref(), Some("mus-ladder-well"));
        let name = sid(&s.name);
        assert_eq!(name, 0x06f4037a);
        assert_eq!(s.flags, 0);
        assert_eq!(initial_visibility(s, true, true), (false, true));
        let art = installed_archive("actor-sewer-body", "actor27.psarc")?;
        let loaded =
            crate::mesh::Loaded::read(art.open("mus-ladder-well.pak")?.as_ref(), PACKAGE_LIMIT)?;
        let own = crate::skeleton::of_package(&loaded)?;
        let bind = |j: usize| {
            own.as_ref()
                .and_then(|r| r.inverse_bind.get(j))
                .map(|m| Mat4::from_cols_array(m).inverse())
        };
        let shape = crate::ground::PropCollision::read(&loaded, &bind)?;
        let m = Mat4::from_rotation_translation(
            Quat::from_array(s.rotation).normalize(),
            Vec3::from_array(s.position),
        );
        let [a, b, c] = shape
            .objects
            .iter()
            .flat_map(|o| &o.triangles)
            .map(|t| t.vertices.map(|v| m.transform_point3(v)))
            .max_by(|[a, b, c], [x, y, z]| {
                (*b - *a)
                    .cross(*c - *a)
                    .length_squared()
                    .total_cmp(&(*y - *x).cross(*z - *x).length_squared())
            })
            .context("ladder triangles")?;
        let mid = (a + b + c) / 3.;
        let normal = (b - a).cross(c - a).normalize();
        let hit = |stage: &Stage| {
            stage
                .ground
                .raycast_owned((mid + normal).to_array(), (mid - normal).to_array())
                .and_then(|(owner, _)| owner)
        };
        let mut stage = Stage::default();
        stage.levels.extend(resident.iter().map(|n| sid(n)));
        stage
            .script_disabled_levels
            .extend(invisible.iter().map(|n| sid(n)));
        let entity = 730;
        stage.entities.insert(name, vec![entity]);
        stage
            .ground
            .add_prop_collision(entity, &shape, m.to_cols_array(), false);
        let mut pending = Pending::default();
        let levels = BTreeMap::from([(
            sewer.into(),
            crate::Level {
                packages: vec![pkg.into()],
                ..Default::default()
            },
        )]);
        let idle = serde_json::json!({"op":"set_animation","id":entity});
        pending.register(
            pkg,
            &levels,
            Scripts {
                actors: vec![ActorBirth {
                    name,
                    entity,
                    idle: Some(idle.clone()),
                }],
                ..Default::default()
            },
        );
        pending.release_actors(&mut stage);
        pending.drain_ready(&stage);
        assert!(stage.ops.is_empty() && !stage.visible.contains(&name));
        assert_eq!(hit(&stage), None);
        stage.script_disabled_levels.remove(&sid(sewer));
        pending.release_actors(&mut stage);
        assert!(stage.visible.contains(&name));
        assert_eq!(hit(&stage), Some(entity));
        assert_eq!(
            stage.ops,
            [
                serde_json::json!({"op":"set_visible","id":entity,"visible":true}),
                idle
            ]
        );
        pending.release_actors(&mut stage);
        pending.drain_ready(&stage);
        assert!(pending.0.is_empty());
        assert_eq!(stage.ops.len(), 2);
        Ok(())
    }
}
