//! The audited ordinary PerchSkill reservation in the museum tower.
//! Do not route other AP classes through this partial implementation.
use super::{Stage, World, sid};
use crate::npc::{Agent, PerchPhase as Phase};
use glam::{Quat, Vec3};

const OWNER: u32 = 0xd195_fae8; // npc-tower-5
const POINT: u32 = 0xd2cd_8243; // perch-action-pack-135
const GRANTS: u64 = 0x1_e404_0204;

struct Target {
    approach: Vec3,
    stance: Vec3,
}

fn target(stage: &Stage, who: u32, agent: &Agent) -> Option<Target> {
    if who != OWNER
        || agent.config.skills != GRANTS
        || agent.config.zone_update_method != 3
        || agent.config.zone_marker_binding.is_some()
        || agent.separate_secondary_zone
        || !agent.has_confirmed_contact(sid("player"))
        || agent.player_sight_point.is_none()
        || agent.prefer_target.is_some_and(|t| t != sid("player"))
        || agent.order.is_some()
        || agent.bound.is_some()
        || agent.ap.is_some()
        || agent.health <= 0.
        || agent.hit_points <= 0.
        || agent.grappled
        || agent.defunct
        || stage.animations.contains_key(&who)
        || stage.disabled_aps.contains(&POINT)
        || stage
            .agents
            .agents
            .iter()
            .any(|(&n, a)| n != who && a.ap == Some(POINT))
    {
        return None;
    }
    let spawn = stage.spawners.get(&who)?;
    let mark = stage.spawners.get(&POINT)?;
    if spawn.process_type != sid("Soldier")
        || spawn.parent.is_some()
        || mark.parent.is_some()
        || !mark.properties.contains(&(
            sid("action-pack"),
            crate::ss::Property::Sid(sid("PerchActionPack")),
        ))
    {
        return None;
    }
    let center = stage.spawners.get(&sid("position-2336"))?;
    if center.parent.is_some() || agent.zones[0].radius != 2. {
        return None;
    }
    let first = agent.zones[0].center == Some(center.position);
    // ss-museum +1B01C -> 22CF24 -> 1B2DA0 moves the primary
    // search center, not the active slot or laser owner. The stock
    // #135 receipt survives this exact authored world-space rezone
    // while the actual actor still occupies its supported stance.
    // Do not use the new search radius to cancel a live receipt, or
    // grant a fresh #135 reservation in the new zone.
    let retained = !first
        && agent.ordinary_ap == Some(Phase::Occupied)
        && agent.position == mark.position
        && stage.navigation.find(mark.position.into()).is_some()
        && stage
            .spawners
            .get(&sid("position-2337"))
            .is_some_and(|p| p.parent.is_none() && agent.zones[0].center == Some(p.position));
    if !first && !retained {
        return None;
    }
    if first {
        let candidates = [
            "perch-action-pack-126",
            "perch-action-pack-133",
            "perch-action-pack-134",
            "perch-action-pack-135",
            "perch-action-pack-136",
        ];
        // 18BBA8's verified original initial-zone selector. Fail
        // closed if the authored candidate set or initial zone changed.
        let mut match_id = None;
        for n in candidates {
            let id = sid(n);
            let p = stage.spawners.get(&id)?;
            if p.parent.is_some() {
                return None;
            }
            if agent.zones[0].contains(p.position.into()) {
                if match_id.is_some() {
                    return None;
                }
                match_id = Some(id);
            }
        }
        if match_id != Some(POINT) {
            return None;
        }
    }
    let stance = Vec3::from_array(mark.position);
    let forward = Quat::from_array(mark.rotation) * Vec3::Z;
    let request = match World::property(stage, who, 0x7e8c_1423) {
        None | Some(crate::ss::Property::Float(0.)) => 0.375,
        Some(crate::ss::Property::Float(v)) => v,
        _ => return None,
    };
    let clearance = crate::nav::npc_nav_clearance(request, 0.25)?;
    // 2CBCCC -> 192614: the perch's local -Z, without the additional
    // offset of the distinct corner-cover case.
    let approach = stance - forward * clearance;
    (stance.is_finite() && approach.is_finite()).then_some(Target { approach, stance })
}

pub(super) const ACTOR: u32 = OWNER;

/// 298154 enables the same slot-five controller as slot 18, but
/// only after the live 2C9698 stance receipt for this owner.
pub(super) fn owns_stance(stage: &Stage, who: u32, a: &Agent) -> bool {
    a.ordinary_ap == Some(Phase::Occupied)
        && target(stage, who, a).is_some_and(|q| {
            q.stance == Vec3::from_array(a.position) && stage.navigation.find(q.stance).is_some()
        })
}

fn trace(stage: &Stage, a: &Agent, phase: Phase) {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *TRACE.get_or_init(|| std::env::var_os("ND_TRACE_ORDINARY_AP").is_some()) {
        eprintln!(
            "nd-ordinary-ap t={:.3} actor={OWNER:08x} ap={POINT:08x} {phase:?} pos={:?}",
            stage.now, a.position
        );
    }
}

/// Called in the contact/skill dispatch slot, after the actor holds its
/// script-authored contact. A request does not complete until movement
/// and the second navigation query have actually run.
pub(super) fn dispatch(stage: &mut Stage, who: u32) -> bool {
    if who != OWNER {
        return false;
    }
    let Some(agent) = stage.agents.get(who) else {
        return false;
    };
    let Some(target) = target(stage, who, agent) else {
        stage.agents.get_mut(who).unwrap().ordinary_ap = None;
        return false;
    };
    if let Some(phase) = agent.ordinary_ap {
        return phase != Phase::Occupied;
    }
    if stage
        .navigation
        .path(agent.position.into(), target.approach)
        .is_none()
    {
        return false;
    }
    // Validate that the resident navigation owns both points. As in the
    // original, a reservation is not a successful stance receipt.
    if stage.navigation.find(target.stance).is_none() {
        return false;
    }
    trace(stage, agent, Phase::Approach);
    stage.agents.get_mut(who).unwrap().ordinary_ap = Some(Phase::Approach);
    true
}

pub(super) fn step(stage: &mut Stage, dt: f32, order_finished: bool) {
    let Some(a) = stage.agents.get(OWNER) else {
        return;
    };
    let Some(old) = a.ordinary_ap else {
        return;
    };
    let goal = target(stage, OWNER, a);
    let position = Vec3::from_array(a.position);

    let next = (|| {
        if order_finished {
            return None;
        }
        let Target { approach, stance } = goal?;
        let nav = &stage.navigation;
        Some(match old {
            Phase::Approach => {
                // Between this command and the first adjustment, query
                // the stand point again from the actual current polygon.
                let path = nav.path(position, approach)?;
                nav.path(position, stance)?;
                stage.agents.get_mut(OWNER)?.step_ordinary_ap(dt, path);
                Phase::Stand
            }
            Phase::Stand => {
                let path = nav.path(position, stance)?;
                if stage.agents.get_mut(OWNER)?.step_ordinary_ap(dt, path) {
                    Phase::Confirm
                } else {
                    Phase::Stand
                }
            }
            Phase::Confirm | Phase::Occupied => {
                // 2C9620 resolves the still-current reservation after
                // arrival. Require the actual root to be at the navigable
                // endpoint, rather than assuming an elapsed move succeeded.
                if nav.find(stance) != nav.find(position)
                    || nav.find(position).is_none()
                    || stance != position
                {
                    return None;
                }
                Phase::Occupied
            }
        })
    })();
    if let Some(phase) = next.filter(|p| *p != old) {
        trace(
            stage,
            stage.agents.get(OWNER).expect("reserved agent"),
            phase,
        );
    }
    stage.agents.get_mut(OWNER).unwrap().ordinary_ap = next;
}

#[cfg(all(test, feature = "runtime"))]
mod tests {
    use super::*;
    use crate::adapter::{PACKAGE_LIMIT, tests::installed_archive};
    use crate::scene::spawner_records;
    use anyhow::Result;
    use crysirror_core::vfs::VfsProvider;

    fn installed_stage() -> Result<Stage> {
        let levels = installed_archive("tower-perch", "pak22.psarc")?;
        let level = crate::mesh::Loaded::read(
            levels.open("museum-tower-ingame10.pak")?.as_ref(),
            PACKAGE_LIMIT,
        )?;
        let mut stage = Stage::default();
        for mesh in crate::nav::nav_meshes(&level, &level.directory)? {
            stage.navigation.add(mesh);
        }
        for item in level
            .directory
            .items
            .iter()
            .filter(|i| i.kind == "SPAWNER_GROUP")
        {
            for record in spawner_records(&level, item.payload_offset as usize)? {
                stage.spawners.insert(sid(&record.name), record);
            }
        }
        let spawn = &stage.spawners[&OWNER];
        let mut a = Agent::new(spawn.position, spawn.rotation);
        a.config.skills = GRANTS;
        (a.zones, a.separate_secondary_zone) = stage.spawn_combat_zones(OWNER, spawn.position);
        // The test starts at the script writes immediately after return
        // (+1AEFC sets update method 3; +1AF0C sets radius 2).
        let center = stage.spawners[&sid("position-2336")].position;
        a.zones[0].center = Some(center);
        a.zones[0].radius = 2.;
        a.config.zone_update_method = 3;
        a.config.zone_marker = Some(center);
        a.contacts.insert(sid("player"), 3);
        a.player_sight_point = Some([-133.04335, 20.14625, 0.34905258]);
        stage.agents.agents.insert(OWNER, a);
        Ok(stage)
    }

    #[test]
    #[ignore = "requires installed Uncharted 2 disc"]
    fn installed_tower_rezone_keeps_live_receipt_not_a_fresh_reservation() -> Result<()> {
        let mut stage = installed_stage()?;
        assert!(dispatch(&mut stage, OWNER));
        for _ in 0..120 {
            step(&mut stage, 0.016, false);
            if owns_stance(&stage, OWNER, stage.agents.get(OWNER).unwrap()) {
                break;
            }
        }
        assert!(owns_stance(&stage, OWNER, stage.agents.get(OWNER).unwrap()));
        let point = stage.spawners[&POINT].position;
        let next = stage.spawners[&sid("position-2337")].position;
        let a = stage.agents.get_mut(OWNER).unwrap();
        a.zones[0].center = Some(next);
        a.config.zone_marker = Some(next);
        assert!(!a.zones[0].contains(point.into()));
        // A durable current receipt and the same nav-backed stance.
        for _ in 0..30 {
            assert!(!dispatch(&mut stage, OWNER), "not a new move");
            step(&mut stage, 0.016, false);
            let a = stage.agents.get(OWNER).unwrap();
            assert_eq!(a.position, point);
            assert!(owns_stance(&stage, OWNER, a));
        }
        // Release/absence/other pose is not evidence of occupancy and
        // must not use the new zone to reserve the old point anew.
        stage.disabled_aps.insert(POINT);
        assert!(!dispatch(&mut stage, OWNER));
        assert!(stage.agents.get(OWNER).unwrap().ordinary_ap.is_none());
        stage.disabled_aps.remove(&POINT);
        assert!(!dispatch(&mut stage, OWNER));
        assert!(!owns_stance(
            &stage,
            OWNER,
            stage.agents.get(OWNER).unwrap()
        ));
        Ok(())
    }

    #[test]
    #[ignore = "requires installed Uncharted 2 disc"]
    fn installed_tower_perch_receipt_requires_actual_stance() -> Result<()> {
        let mut stage = installed_stage()?;
        let goal = target(&stage, OWNER, stage.agents.get(OWNER).unwrap()).expect("isolated #135");
        assert_eq!(goal.stance, Vec3::new(-124.8759, 20.25774, -35.53186));
        assert!(
            goal.approach
                .distance(Vec3::new(-124.82968, 20.25774, -36.06012))
                < 1e-5
        );
        let initial = Vec3::from_array(stage.agents.get(OWNER).unwrap().position);
        assert!(dispatch(&mut stage, OWNER));
        assert_eq!(
            stage.agents.get(OWNER).unwrap().ordinary_ap,
            Some(Phase::Approach)
        );
        assert!(!dispatch(&mut stage, sid("npc-tower-4")));

        let mut previous = initial;
        let mut seq = vec![Phase::Approach];
        for _ in 0..150 {
            step(&mut stage, 0.016, false);
            let actor = stage.agents.get(OWNER).unwrap();
            let got = actor.ordinary_ap.expect("keep contact and ownership");
            let pos = Vec3::from_array(actor.position);
            assert!(pos.distance(previous) <= crate::npc::Motion::Walk.speed() * 0.016 + 0.00002);
            assert!(stage.navigation.find(pos).is_some());
            assert!(actor.ap.is_none(), "must not pretend to be a scripted AP");
            previous = pos;
            if seq.last() != Some(&got) {
                seq.push(got);
            }
            if got == Phase::Occupied {
                break;
            }
            assert!(
                !owns_stance(&stage, OWNER, actor),
                "no early slot-five command"
            );
            assert!(
                dispatch(&mut stage, OWNER),
                "direct-sight fallback does not own pending movement"
            );
        }
        assert_eq!(
            seq,
            [
                Phase::Approach,
                Phase::Stand,
                Phase::Confirm,
                Phase::Occupied
            ]
        );
        assert_eq!(previous, goal.stance);
        assert!(owns_stance(&stage, OWNER, stage.agents.get(OWNER).unwrap()));
        assert!(
            !dispatch(&mut stage, OWNER),
            "post-receipt gameplay is not changed here"
        );

        // Approaching, no valid path, lost reservation, conflicting
        // ScriptSkill, missing grant/contact, and wrong root at receipt.
        let change = |stage: &mut Stage, c| {
            let a = stage.agents.get_mut(OWNER).unwrap();
            match c {
                0 => a.config.skills &= !(1 << 9),
                1 => {
                    a.contacts.clear();
                }
                2 => {
                    a.order = Some(crate::npc::Order::Turn { yaw: 1. });
                }
                3 => {
                    stage.disabled_aps.insert(POINT);
                }
                4 => {
                    stage.navigation.clear();
                }
                5 => {
                    let mut occupant = Agent::new(a.position, [0., 0., 0., 1.]);
                    occupant.ap = Some(POINT);
                    stage.agents.agents.insert(sid("unrelated"), occupant);
                }
                _ => unreachable!(),
            }
        };
        for c in 0..6 {
            let mut stage = installed_stage()?;
            assert!(dispatch(&mut stage, OWNER));
            change(&mut stage, c);
            step(&mut stage, 0.125, false);
            let a = stage.agents.get(OWNER).unwrap();
            assert_eq!(a.position, initial.to_array(), "negative {c}");
            assert_eq!(a.ordinary_ap, None, "negative {c}");
            assert!(!dispatch(&mut stage, OWNER), "negative {c}");
        }
        for point in [initial, goal.approach] {
            let mut stage = installed_stage()?;
            let a = stage.agents.get_mut(OWNER).unwrap();
            a.ordinary_ap = Some(Phase::Confirm);
            a.position = point.to_array();
            step(&mut stage, 0.016, false);
            let a = stage.agents.get(OWNER).unwrap();
            assert_eq!(a.ordinary_ap, None);
            assert_eq!(Vec3::from_array(a.position), point);
        }
        Ok(())
    }
}
