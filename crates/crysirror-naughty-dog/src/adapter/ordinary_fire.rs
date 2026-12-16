// SPDX-License-Identifier: MPL-2.0
//! BCAS20097 museum courtyard Soldier primary selection and tracking lane.
//! The authored holder, graph request, retained contact and actual shot
//! permission are separate. Other NPC skills/controllers stay on their
//! original host paths; this is not the general AI or hit-history solver.
use super::*;
use glam::{Quat, Vec3};
use laser_aim::Binding;

pub(super) const ACTOR: u32 = 0x37be_1fdf;
const PISTOL: u32 = 0x8f4a_d415;
const WEAPON_SKILL: u32 = 0xb46b_5641;
const BEHAVIOR: u32 = 0x3d5e_a1d8;
pub(super) const POSE: u32 = 0x9edc41ef;
const AUTHORED_SLOTS: u64 = 0x1e4040004;

fn eligible_authored_primary(
    slots: u64,
    contact: Option<u32>,
    report: Option<[f32; 3]>,
    ready_item: bool,
) -> bool {
    // 250C90 selects the one live hostile contact, 1CAB78 chooses slot
    // 18 (slot 2 can also be eligible), 295718 invokes 1D6580.
    // Valid only within the measured roster; this is not a generic rule
    // turning all status-3 contact records into combat or permission.
    slots == AUTHORED_SLOTS
        && contact == Some(3)
        && ready_item
        && report.is_some_and(|p| p.iter().all(|v| v.is_finite()))
}

fn candidate_primary(session: &Session, name: u32, a: &crate::npc::Agent) -> bool {
    let stage = &session.stage;
    let g = stage.binding_generation(name);
    let player = sid("player");
    if name != ACTOR
        || !scope(stage, a)
        || a.knowledge != 0
        || a.defunct
        || a.health <= 0.
        || a.ap.is_some()
        || a.order.is_some()
        || a.bound.is_some()
        || a.entry_patrol.is_some()
        || a.grappled
        || a.speed != 0.
        || !a.weapon_visible
        || a.weapon_lowered
        || stage.animations.contains_key(&name)
        || stage.player_focus_ignored
        || a.contacts.len() != 1
        || a.prefer_target.is_some_and(|n| n != player)
        || !upper::ordinary_player(session)
    {
        return false;
    }
    let held = session.npcs.iter().any(|n| {
        n.name==name && n.gunout && !n.guardian
            && n.birth.as_ref().and_then(|b|b.last_generation)==Some(g)
            // Adapter guard for the verified held-item lookup; the
            // original test depends on inventory, not graphics residency.
            && stage.combat.as_ref().is_some_and(|data| {
                session.carried.previous_root_axis(data, PISTOL, n.entity,n.sensor_socket).is_some()
            })
    });
    eligible_authored_primary(
        a.config.skills,
        a.contacts.get(&player).copied(),
        a.player_sight_point,
        held,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Primary {
    Select(Binding),
    Request(Binding),
    Ready(Binding),
}
impl Primary {
    fn route(self) -> Binding {
        match self {
            Self::Select(k) | Self::Request(k) | Self::Ready(k) => k,
        }
    }
}
pub(super) fn update_primary(session: &mut Session, name: u32, a: &crate::npc::Agent) -> bool {
    if name != ACTOR || !scope(&session.stage, a) {
        return false;
    }
    let eligible = candidate_primary(session, name, a);
    let key = Binding::for_player(&session.stage, name);
    let query = &mut session.stage.courtyard_weapon_query;
    if !eligible {
        query.primary = None;
        return false;
    }
    let (next, commit) = match query.primary.filter(|prior| prior.route() == key) {
        None => (Some(Primary::Select(key)), false),
        Some(Primary::Select(_)) => (Some(Primary::Request(key)), false),
        Some(Primary::Request(_)) => (query.primary, false),
        Some(Primary::Ready(_)) => (None, true),
    };
    if query.primary != next && std::env::var_os("ND_TRACE_ORDINARY_WEAPON").is_some() {
        eprintln!(
            "nd-ordinary-ticket t={:.3} actor={name:08x} after={next:?} committed={commit}",
            session.stage.now
        );
    }
    query.primary = next;
    if commit {
        query.target.begin(key);
    }
    commit
}
pub(super) fn requires_ticket(stage: &Stage, name: u32, a: &crate::npc::Agent) -> bool {
    name == ACTOR
        && scope(stage, a)
        && !a.in_combat()
        && stage
            .courtyard_weapon_query
            .primary
            .is_some_and(|s| s.route() == Binding::for_player(stage,name))
}
pub(super) fn requested_pose(
    stage: &Stage,
    name: u32,
    a: &crate::npc::Agent,
    state: u32,
    birth: Option<u64>,
) -> bool {
    name == ACTOR
        && scope(stage, a)
        && !a.in_combat()
        && a.speed == 0.
        && a.order.is_none()
        && a.bound.is_none()
        && a.ap.is_none()
        && a.weapon_visible
        && !a.weapon_lowered
        && a.health > 0.
        && !a.defunct
        && !stage.animations.contains_key(&name)
        && matches!(state, 0x1804c26f | POSE)
        && birth == Some(stage.binding_generation(name))
        && matches!(stage.courtyard_weapon_query.primary,Some(Primary::Request(k)|Primary::Ready(k)) if k==Binding::for_player(stage,name))
}
pub(super) fn acknowledge_pose(stage: &mut Stage, name: u32, generation: Option<u64>) {
    // P492 and P504 controls: 21D798 acknowledges the installed
    // incoming graph state, NOT the eventual weight 1.0. Only actual
    // presentation of the request's branch supplies this receipt.
    if name != ACTOR || generation != Some(stage.binding_generation(name)) {
        return;
    }
    let key = Binding::for_player(stage, name);
    if stage.courtyard_weapon_query.primary == Some(Primary::Request(key)) {
        stage.courtyard_weapon_query.primary = Some(Primary::Ready(key));
    }
}

fn scope(stage: &Stage, a: &crate::npc::Agent) -> bool {
    stage.levels.contains(&sid("museum-tower"))
        && a.archetype == 0x06b8_356f
        && a.combat_behavior == BEHAVIOR
        && a.faction == Some(2)
        && stage
            .spawners
            .get(&ACTOR)
            .is_some_and(|s| s.process_type == sid("Soldier"))
        && stage.combat.as_ref().is_some_and(|data| {
            data.archetypes
                .get(&a.archetype)
                .is_some_and(|r| r.weapon_skill == WEAPON_SKILL)
                && data
                    .skills
                    .get(&WEAPON_SKILL)
                    .is_some_and(|s| s.weapon == PISTOL)
                && data.carried_root_axis.contains(&PISTOL)
        })
}

// BCAS20097 2953D0 runs the selected owner's 291458 before the
// shoulder-visibility flag or the weight/phase of the visual aim layer.
// A point is not permission to dispatch. Scope to the proven single
// authored combat owner; do not guess whether someone else owns focus.
#[derive(Default)]
struct SelectedTarget {
    owner: Option<Binding>,
    point: Option<Vec3>,
}
impl SelectedTarget {
    fn begin(&mut self, owner: Binding) {
        self.owner = Some(owner);
        self.point = None;
    }
    fn update(&mut self, owner: Binding, eligible: bool, report: Option<[f32; 3]>) {
        if self.owner != Some(owner) || !eligible {
            *self = Self::default();
            return;
        }
        // A temporary lost view is not a re-selection or a new observation.
        // 23A808 preserves a confirmed primary's last valid report; when
        // the primary itself is lost, eligibility clears this cache.
        if let Some(p) = report.map(Vec3::from_array).filter(|p| p.is_finite()) {
            self.point = Some(p);
        }
    }
    fn point(&self, owner: Binding) -> Option<Vec3> {
        (self.owner == Some(owner)).then_some(self.point).flatten()
    }
}

pub(super) fn publish_report(stage: &mut Stage) {
    let Some(previous) = stage.courtyard_weapon_query.target.owner else { return; };
    let actor = previous.owner.name;
    let owner = Binding::for_player(stage, actor);
    let (eligible, report) = stage.agents.get(actor).map_or((false, None), |a| {
        let player = sid("player");
        (
            scope(stage, a)
                && a.in_combat()
                && !a.defunct
                && a.health > 0.
                && !a.grappled
                && !stage.player_focus_ignored
                && a.contacts.len() == 1
                && a.has_confirmed_contact(player)
                && a.prefer_target.is_none_or(|name| name == player)
                && a.ap.is_none()
                && a.bound.is_none()
                && a.order.is_none()
                && !stage.animations.contains_key(&actor),
            a.player_sight_point,
        )
    });
    let query = &mut stage.courtyard_weapon_query;
    query.target.update(owner, eligible, report);
}

#[derive(Default)]
pub(super) struct Query {
    primary: Option<Primary>,
    target: SelectedTarget,
}
impl Query {
    pub(super) fn retire(&mut self, object: u32) {
        let references = |key:Binding| key.owner.name == object || key.target.name == object;
        if self.primary.is_some_and(|p| references(p.route())) {
            self.primary = None;
        }
        if self.target.owner.is_some_and(references) {
            self.target = SelectedTarget::default();
        }
    }
}

fn occupied_fire_zone(zone: crate::npc::Zone, world: Vec3) -> bool {
    let Some(center) = zone.center.map(Vec3::from_array) else {
        return false;
    };
    let d = world - center;
    // 1B5594 passes a 0.5m vertical allowance to 2550C8. The
    // existing 254B98 proposed cover-point test remains untouched.
    d.y.abs() <= zone.y_threshold + 0.5 && d.x.mul_add(d.x, d.z * d.z) <= zone.radius * zone.radius
}

fn permits_settled_action(current_sight: bool, zone: bool) -> bool {
    // Scope to the measured settled no-AP slot18 range/ready branch:
    // 294078 -> 1B5594 -> 24C438's tracking case 6. Other skill
    // substates use their own authority, not this occupied-zone rule.
    current_sight && zone
}

pub(super) fn manages_ground(actor: u32) -> bool { actor == ACTOR }

pub(super) fn tracking_permission(
    session: &mut Session,
    name: u32,
    a: &crate::npc::Agent,
    profile: Option<crate::combat::LaserAimProfile>,
    sees: bool,
    point: Option<[f32; 3]>,
    tick: u32,
    dt: f32,
) -> laser_aim::Permit {
    use laser_aim::{AimPoint, Check, Observation, Permit};
    if !manages_ground(name) {
        return Permit::Unmanaged;
    }
    let stage = &session.stage;
    let binding = Binding::for_player(stage, name);
    let key = (binding.owner.generation, binding.target.generation); // trace only
    let cur = stage.courtyard_weapon_query.target.point(binding);
    let player = sid("player");
    let source = laser_aim::installed_profile(profile);
    let cohort = scope(stage, a)
        && a.config.skills == AUTHORED_SLOTS
        && a.config.zone_update_method == 3
        && !a.separate_secondary_zone
        && a.zones[0] == a.zones[1]
        && !stage.player_focus_ignored
        && a.ap.is_none()
        && a.order.is_none()
        && a.bound.is_none()
        && a.entry_patrol.is_none()
        && a.speed == 0.
        && !a.defunct
        && a.health > 0.
        && !a.grappled
        && a.weapon_visible
        && !a.weapon_lowered
        && !a.config.shooting_disabled
        && a.contacts.len() == 1
        && a.has_confirmed_contact(player)
        && a.prefer_target.is_none_or(|target| target == player)
        && !stage.animations.contains_key(&name)
        && upper::ordinary_player(session);
    let root = session
        .player
        .as_ref()
        .map(|p| Vec3::from_array(p.position));
    let pose = point
        .or_else(|| upper::posed_player(stage))
        .map(Vec3::from_array);
    let position = Vec3::from_array(a.position);
    let (facing, zone) = (
        Quat::from_rotation_y(a.yaw) * Vec3::Z,
        occupied_fire_zone(a.zones[0], position),
    );
    if !cohort || source.is_none() {
        session.stage.laser_authority.forget(name);
        return Permit::Unmanaged;
    }
    let (Some(profile), Some(root), Some(pose), Some(report)) = (source, root, pose, cur) else {
        // A scripted contact alone cannot establish a fresh ray report or
        // make this known selected skill fall back to an unmanaged shot.
        return session.stage.laser_authority.reject(binding, source.expect("checked profile").id, None);
    };
    if !pose.is_finite() || !root.is_finite() || !report.is_finite() {
        session.stage.laser_authority.forget(name);
        return Permit::Denied;
    }
    // 57C5D4 -> 708C1C gives this ordinary Player its 0x1000 class flag.
    // After slot5 readiness, 249E90 reaches the same D692D8 tracker as
    // the occupied Perch. A +16 script contact is not a fresh +20 report.
    let observed = sees && point.is_some();
    let sample = Observation { seen: observed, report, posed: pose, root, evade_since: session.stage.laser_evade_since };
    let check = Check {
        origin: position, facing, aim: AimPoint::Held,
        skill_permits: permits_settled_action(observed, zone),
    };
    let (permit, before, after) = session.stage.laser_authority.update(binding, profile, sample, check, tick, dt);
    let allowed = matches!(permit, Permit::Ready(_));
    if std::env::var_os("ND_TRACE_COURTYARD_TRACK").is_some() {
        eprintln!(
            "nd-courtyard-tracking t={:.3} gen={key:?} {before}->{after} observed={observed} zone={zone} allowed={allowed} root={position:.5?} report={report:.5?}",
            session.stage.now
        );
    }
    permit
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_authored_report_selects_combat_but_does_not_supply_fire_permission() {
        let report = Some([-97.87856, 9.096778, -18.885645]);
        assert!(eligible_authored_primary(
            AUTHORED_SLOTS,
            Some(3),
            report,
            true
        ));
        assert!(!eligible_authored_primary(
            AUTHORED_SLOTS,
            None,
            report,
            true
        ));
        assert!(!eligible_authored_primary(
            AUTHORED_SLOTS,
            Some(2),
            report,
            true
        ));
        assert!(!eligible_authored_primary(
            AUTHORED_SLOTS,
            Some(3),
            None,
            true
        ));
        assert!(!eligible_authored_primary(
            AUTHORED_SLOTS,
            Some(3),
            report,
            false
        ));
        assert!(!eligible_authored_primary(
            AUTHORED_SLOTS | (1 << 9),
            Some(3),
            report,
            true
        ));
    }
    #[test]
    fn selected_report_precedes_overlay_and_never_grants_shot() {
        let mut c = SelectedTarget::default();
        let mut owner_key = Binding::for_player(&Stage::default(), sid("fixture-npc"));
        owner_key.owner.generation = 1;
        owner_key.target.generation = 2;
        let mut replacement = owner_key;
        replacement.target.generation = 3;
        let actual = Some([-99.358955, 9.139969, -16.881704]);
        c.update(owner_key, true, actual);
        assert_eq!(c.point(owner_key), None);
        c.begin(owner_key);
        c.update(owner_key, true, Some([f32::NAN, 0., 1.]));
        assert_eq!(c.point(owner_key), None);
        c.update(owner_key, true, actual);
        assert_eq!(c.point(owner_key), actual.map(Vec3::from_array));
        c.update(owner_key, true, None);
        assert_eq!(c.point(owner_key), actual.map(Vec3::from_array));
        c.update(owner_key, false, actual);
        assert_eq!(c.point(owner_key), None);
        c.begin(owner_key);
        c.update(owner_key, true, actual);
        assert_eq!(c.point(replacement), None);
        c.update(replacement, true, actual);
        assert_eq!(c.point(owner_key), None);
        assert_eq!(c.point(replacement), None);
    }

    #[test]
    fn retiring_an_object_clears_only_matching_graph_and_cached_report() {
        let mut q = Query::default();
        let mut key = Binding::for_player(&Stage::default(), sid("fixture-npc"));
        key.owner.generation = 9;
        key.target.generation = 11;
        let report = Some([1.,2.,3.]);
        q.primary = Some(Primary::Ready(key));
        q.target.begin(key);
        q.target.update(key, true, report);
        q.retire(sid("other-live-person"));
        assert_eq!(q.target.point(key),report.map(Vec3::from_array));
        assert_eq!(q.primary,Some(Primary::Ready(key)));
        q.retire(key.target.name);
        assert_eq!(q.target.point(key),None);
        assert!(q.primary.is_none());
        q.target.begin(key);
        q.target.update(key, true, report);
        q.retire(key.owner.name);
        assert_eq!(q.target.point(key),None);
    }

    #[test]
    fn original_courtyard_tracking_permission_is_not_cache_or_visual_only() {
        let zone = crate::npc::Zone {
            center: Some([-94.572342, 12.969760, -12.688580]),
            radius: 3.,
            y_threshold: 2.,
        };
        let spawn = Vec3::new(-101.26220, 13.03274, -13.17704);
        let center = Vec3::from_array(zone.center.unwrap());
        assert!(!occupied_fire_zone(zone, spawn));
        assert!(occupied_fire_zone(zone, center + Vec3::Y * 2.5));
        assert!(!occupied_fire_zone(zone, center + Vec3::Y * 2.51));
        assert!(!permits_settled_action(true, occupied_fire_zone(zone, spawn)));
        assert!(!permits_settled_action(false, true));
        assert!(permits_settled_action(true, occupied_fire_zone(zone, center)));
    }
}
