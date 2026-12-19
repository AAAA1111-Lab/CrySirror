// SPDX-License-Identifier: MPL-2.0
//! Keep the two script-facing GameObject NAV operations separate.
//! Ordinary shape rows have their own weak lifecycle and consume only
//! proven convex/NAV evidence, independent of the full live census.
use super::Stage;
use crate::{
    ground::{Ground, ObjectNavBounds},
    nav::{Navigation, ObjectPolygonMark,
        local_contact::{RectangleQuery, RectangleTicket, RectangularContacts, ResidentContactMesh},
        ObjectFootprintProbe},
    scene::SpawnerRecord,
    ss::Property,
};
use glam::Vec3;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShapeRequest {
    Refresh,
    Detach,
}

struct Live {
    entity: u32,
    // Last script intent, not proof of row attachment.
    pending_shape: Option<ShapeRequest>,
    shape: Option<ShapeGeometry>,
    polygon: Option<ObjectPolygonMark>,
}

#[derive(Default)]
struct ShapeGeometry {
    needs_refresh: bool,
    bounds: Option<ObjectNavBounds>,
    lease: Option<RectangleTicket>,
}

fn ordinary_shape(source: &SpawnerRecord) -> bool {
    let has_no_opt_out = |want| {
        let mut values = source.properties.iter().filter(|(key, _)| *key == want);
        matches!(values.next(), None | Some((_, Property::Int(0)))) && values.next().is_none()
    };
    source.process_type == 0x516a_073b // SimpleActor
        && source.parent.is_none()
        && has_no_opt_out(0xa88f_1ca6) // F45C0 no-nav-blocker
        && !source.properties.iter().any(|(key, _)| *key == 0x188f_087a) // default part 255
}

/// An open, same-cut observation of this Stage-owned shape subset.
/// Neither a positive row count nor zero accounted rows asserts that
/// the native mixed NPC/structural pool is complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ObjectContactCut {
    pub(super) query: RectangleQuery,
    pub(super) registered: usize,
    pub(super) unresolved: usize,
    pub(super) external_producers: usize,
    pub(super) after_pose_pass: bool,
    pub(super) pending_known_refreshes: usize,
    pub(super) anchor_not_published: usize,
}

#[derive(Default)]
pub(super) struct Objects(HashMap<u32, Live>, RectangularContacts, Option<u64>);

impl Objects {
    pub(super) fn owns(&self, name: u32, entity: u32) -> bool {
        self.0.get(&name).is_some_and(|live| live.entity == entity)
    }

    fn birth(&mut self, name: u32, entity: u32, nav: &mut Navigation) -> bool {
        if self.0.get(&name).is_some_and(|live| live.entity == entity) {
            return false;
        }
        self.retire(name, nav);
        self.0.insert(name, Live { entity, pending_shape: None, shape: None, polygon: None });
        true
    }

    pub(super) fn retire(&mut self, name: u32, nav: &mut Navigation) {
        if let Some(live) = self.0.remove(&name) {
            if let Some(lease) = live.shape.and_then(|shape| shape.lease) {
                self.1.retire(lease); // 2AC9B8, independent of +280
            }
            if let Some(mark) = live.polygon {
                // F8B84/F8CE4/F8E38 release the exact +280 pointer.
                nav.clear_object_polygon_mark(mark);
            }
        }
    }

    pub(super) fn clear(&mut self, nav: &mut Navigation) {
        for (_, live) in self.0.drain() {
            if let Some(mark) = live.polygon {
                nav.clear_object_polygon_mark(mark);
            }
        }
        self.1 = RectangularContacts::default();
        self.2 = None;
    }

    /// Capture observed publications, not expected rows inferred from
    /// resource count. Explicitly exclude NPC constructors here: their
    /// registrations and unresolved motion fields belong to the NPC lane.
    pub(super) fn contact_cut(
        &self, spawners: &HashMap<u32, SpawnerRecord>, ground: &Ground,
        nav: &Navigation, resident: ResidentContactMesh, frame: f64,
    ) -> ObjectContactCut {
        let mut out = ObjectContactCut {
            query: self.1.query(resident), registered: 0, unresolved: 0,
            external_producers: 0, after_pose_pass: self.2 == Some(frame.to_bits()),
            pending_known_refreshes: 0, anchor_not_published: 0,
        };
        for (&object, live) in &self.0 {
            if let Some(shape) = &live.shape && let Some(ticket) = shape.lease {
                out.registered += 1;
                out.pending_known_refreshes += usize::from(shape.needs_refresh);
                match self.1.current_ordinary_anchor(nav, object, ticket) {
                    Ok(Some(last)) if ground.object_nav_anchor(live.entity) != Some(last) => {
                        out.anchor_not_published += 1;
                    }
                    Ok(_) => {}
                    Err(()) => out.unresolved += 1,
                }
                continue;
            }
            let Some(source) = spawners.get(&object) else {
                out.unresolved += 1;
                continue;
            };
            match source.process_type {
                0x516a_073b => {
                    let mut opt = source.properties.iter().filter(|(id, _)| *id == 0xa88f_1ca6);
                    // Native F45C0 opt-out, exactly the witnessed value.
                    if !matches!(opt.next(), Some((_, Property::Int(1)))) || opt.next().is_some() {
                        out.unresolved += 1; // absent body, unsupported variant, or no lease
                    }
                }
                0xdadf_1043 | 0xc379_2632 | 0x8b7d_6f1a => out.external_producers += 1,
                _ => {} // unclassified classes belong to the open global coverage gate
            }
        }
        out
    }

    #[cfg(test)]
    pub(super) fn known_ordinary_actor_footprints<'a>(
        &'a self, nav: &Navigation, cut: ObjectContactCut, resident: ResidentContactMesh,
        relations: crate::nav::local_contact::ActorNavRelations,
    ) -> Option<Vec<&'a [Vec3; 4]>> {
        // An isolated native witness may deliberately inspect the
        // still-old rows of a queued update. The actual intake gate
        // separately rejects pending refreshes before taking its cut.
        if !cut.after_pose_pass || cut.unresolved != 0 || cut.external_producers != 0
            || cut.anchor_not_published != 0 { return None; }
        let (live, tickets) = self.1.registered_actor_fixture_rows(resident);
        if cut.query != live || cut.registered != tickets.len() { return None; }
        // Only the published structural subset, not the whole native pool.
        self.1.actor_ordinary_footprints(nav, cut.query, resident, &tickets, relations)
    }

    fn initialise_shape(&mut self, name: u32, ground: &Ground, nav: &Navigation) {
        let Some(live) = self.0.get_mut(&name) else { return; };
        if live.shape.is_none() {
            if let Some(bounds) = ground.object_nav_bounds(live.entity) {
                let anchor = ground.object_nav_anchor(live.entity);
                let lease = anchor.and_then(|p| self.1.register_ordinary(name, p));
                // FB3C8(default 255) runs FB298 immediately at birth.
                if let (Some(ticket), Some(p)) = (lease, anchor) {
                    self.1.step_ordinary(nav, ticket, Some(p),
                        Some(nav.ordinary_object_footprint(p, live.polygon, bounds)));
                }
                live.shape = Some(ShapeGeometry { needs_refresh: false, bounds: Some(bounds), lease });
            }
        }
    }

    pub(super) fn refresh_shapes(&mut self, ground: &Ground, nav: &Navigation, frame: f64) {
        for live in self.0.values_mut() {
            let Some(shape) = live.shape.as_mut() else { continue; };
            let anchor = ground.object_nav_anchor(live.entity);
            let refresh = std::mem::take(&mut shape.needs_refresh).then(|| {
                // FB518 has consumed the pose. FB028 detaches first;
                // missing/unsupported physics cannot retain stale corners.
                shape.bounds = ground.object_nav_bounds(live.entity);
                match (anchor, shape.bounds) {
                    (Some(p), Some(bounds)) => nav.ordinary_object_footprint(p, live.polygon, bounds),
                    _ => ObjectFootprintProbe::Unsupported,
                }
            });
            if let Some(ticket) = shape.lease {
                self.1.step_ordinary(nav, ticket, anchor, refresh);
            }
        }
        self.2 = frame.is_finite().then_some(frame.to_bits());
    }

    pub(super) fn request_shape(&mut self, name: u32, enable: bool) -> bool {
        let Some(live) = self.0.get_mut(&name) else { return false; };
        let request = if enable { ShapeRequest::Refresh } else { ShapeRequest::Detach };
        // Keep the latest intent scoped to this live object. Enabling
        // does not move or attach the row before the next shape step.
        live.pending_shape = Some(request);
        if let Some(shape) = live.shape.as_mut() {
            shape.needs_refresh = enable;
            if let Some(ticket) = shape.lease {
                self.1.set_requested(ticket, enable);
            }
            if !enable {
                // F44D0(0) is immediate and cancels a queued refresh.
                shape.bounds = None;
            }
        }
        true
    }

    pub(super) fn mark_polygon(&mut self, name: u32, point: Option<Vec3>, nav: &mut Navigation) -> bool {
        let Some(live) = self.0.get_mut(&name) else { return false; };
        if let Some(old) = live.polygon.take() {
            nav.clear_object_polygon_mark(old);
        }
        // F4348 clears the previous pointer before trying the new query.
        // Unblock never looks up the object's new position.
        live.polygon = point.and_then(|position| nav.mark_polygon_for_object(position));
        true
    }
}

impl Stage {
    pub(super) fn note_game_object_birth(&mut self, name: u32) -> bool {
        // A locator template or an allocated but inactive art resource
        // is not a process. Call from actual auto/scripted birth only;
        // set-visible/generic hiding is not creation or retirement.
        let Some(spawner) = self.spawners.get(&name).filter(|spawner| spawner.process_type != 0) else {
            return false;
        };
        let Some(ids) = self.entities.get(&name) else { return false; };
        let Some(&entity) = ids.first() else { return false; };
        let born = self.object_navigation.birth(name, entity, &mut self.navigation);
        if born && ids.len() == 1 && ordinary_shape(spawner) {
            // Original 80E00 passes raw spawner+40 as request+44;
            // F9898 only copies a non-null parent's +24 into +272.
            self.object_navigation.initialise_shape(name, &self.ground, &self.navigation);
        }
        if born && let Some(&source) = self.uc1_native_seat_sources.get(&name) {
            self.uc1_crew_hull_retired.remove(&name);
            self.uc1_native_seats.insert(name,
                super::uc1_crew::LiveSeats::new(source, entity, crate::ss::World::binding_generation(self, name)));
        }
        if born && name == crate::dc::sid("pirate-boat-d-1") && self.uc1_deck_attachment.is_some() {
            self.uc1_deck_live = Some((entity, self.binding_generations.get(&name).copied().unwrap_or_default(), None));
        }
        if born && name == crate::uc1_state_object::DIVE_WHEELHOUSE_ID
            && let Some(rig) = self.uc1_wheelhouse_rig
            && crate::ss::World::animate(self, name, rig.initial_clip(), &crate::ss::Animate::default())
        {
            self.uc1_wheelhouse_live = Some((entity,
                self.binding_generations.get(&name).copied().unwrap_or_default(), 0));
        }
        if born && self.uc1_dive_props.contains_key(&name)
            && crate::ss::World::animate(self, name, crate::uc1_state_object::DiveProp::INITIAL, &crate::ss::Animate::default())
        {
            self.uc1_dive_prop_states.insert(name, (entity,
                self.binding_generations.get(&name).copied().unwrap_or_default(), crate::uc1_state_object::DiveProp::INITIAL));
        }
        born
    }
}

#[cfg(all(test, feature = "runtime"))]
impl Stage {
    /// A known set of producers in an isolated authored AP module, not a
    /// declaration that the live scene has the same complete slot array.
    pub(super) fn verify_ordinary_object_ap_composition(
        &mut self,
        npc: &super::Npc,
        plan: super::scripted_ap::NavPlan,
        records: &[SpawnerRecord],
        step: f32,
    ) -> anyhow::Result<super::scripted_ap::NavPlan> {
        use super::{PACKAGE_LIMIT, sid, scripted_ap::{self, ActorInstance, ActorNavSlot, CompleteActorNavCensus},
            tests::installed_archive};
        use crate::{ground::PropCollision, mesh::Loaded,
            nav::local_contact::{ActorNavRelations, RectangleQuery}, ss::World};
        use anyhow::Context;
        use crysirror_core::vfs::VfsProvider;
        use glam::{Mat4, Quat};
        use serde::Deserialize;

        #[derive(Deserialize)]
        struct Sample { masks: [String; 3], count: usize }
        #[derive(Deserialize)]
        struct Golden {
            mark: String, shape: String, soldier: String, mesh: u32, seed: usize,
            stock: [f32; 4], near: [f32; 4], side: [f32; 4], nodes: [[f32; 3]; 2],
            hostile_header: [u8; 18], friendly_header: [u8; 18], slots: [usize; 4],
            states: HashMap<String, Sample>,
        }
        let cases: Vec<Golden> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"), "/tests/data/nd-ap-object-contact-composition.json"
        )))?;
        assert_eq!(cases.len(), 2);
        let actor = ActorInstance { object: npc.name, generation: self.binding_generation(npc.name) };
        let input = scripted_ap::script_nav_input(self, actor).context("real authored local input")?;
        let golden = cases.into_iter().find(|g| g.mesh == input.mesh.mesh).context("installed PPU AP mixture")?;
        let mark = records.iter().find(|r| r.name == golden.mark).context("same installed AP instance")?;
        assert!(self.scripted_aps.current(sid(&mark.name)).is_some());
        assert_eq!(golden.seed, input.polygon);
        assert!(plan.nodes.iter().zip(golden.nodes).all(|(a, b)| a.abs_diff_eq(b.into(), 2e-5)));
        let resident = input.mesh;
        let hostile = ActorNavRelations::from_published_header(golden.hostile_header);
        let friendly = ActorNavRelations::from_published_header(golden.friendly_header);
        assert_eq!((hostile.permits_rescuer_candidate(0), hostile.permits_rescuer_candidate(1),
            hostile.permits_rescuer_candidate(2)), (Some(true), Some(true), Some(false)));
        assert_eq!((friendly.permits_rescuer_candidate(2), friendly.permits_rescuer_candidate(12)),
            (Some(true), None));

        let blocker = records.iter().find(|r| r.name == golden.shape).context("real shape spawner")?;
        let library = installed_archive("p565-object-contact-art", "actor27.psarc")?;
        let handle = format!("{}.pak", blocker.art_group.as_ref().context("real shape art")?);
        let model = Loaded::read(library.open(&handle)?.as_ref(), PACKAGE_LIMIT)?;
        let rig = crate::skeleton::of_package(&model)?.context("actual body reference rig")?;
        let geometry = PropCollision::read(&model, &|j| rig.inverse_bind.get(j)
            .map(|m| Mat4::from_cols_array(m).inverse()))?;
        let matrix = Mat4::from_rotation_translation(Quat::from_array(blocker.rotation),
            Vec3::from_array(blocker.position));
        let (object, id) = (sid(&blocker.name), 558);
        let current = |s: &mut Stage| {
            scripted_ap::observe_stage_navigation(s, std::slice::from_ref(npc), step);
            scripted_ap::script_nav_plan(s, actor).expect("actual same-frame authored NAV plan")
        };
        let without_structural_proof = |stage: &Stage, plan, supply_other_pool: bool| {
            let rows = scripted_ap::controlled_idle_actor_rows(stage).expect("actual actor bindings");
            let mut slots = [ActorNavSlot::Vacant; 256];
            slots[..rows.len()].copy_from_slice(&rows);
            let other = RectangularContacts::default();
            scripted_ap::actor_contact_native_hashes(stage, CompleteActorNavCensus {
                plan, slots: &slots, ordinary_zero_clearance: true, relations: hostile,
                rectangles: supply_other_pool.then_some((&other, other.query(resident))),
            }).is_some()
        };
        assert!(without_structural_proof(self, plan, false),
            "the calibrated fixture initially instantiates only the requester");
        // A distinct real object constructor activated in this module
        // has no Stage row producer. Its original foreign-resident
        // control does not certify a live missing hosted +16 field.
        let levels = installed_archive("p566-unsupported-object-source", "pak22.psarc")?;
        let nearby = Loaded::read(levels.open("village-2-a-ingame10.pak")?.as_ref(), PACKAGE_LIMIT)?;
        let alternate = if golden.mark == "res-waits-17" { "nav-blocker-rect-71" } else { "nav-blocker-rect-72" };
        let mut candidates = Vec::new();
        for item in nearby.directory.items.iter().filter(|i| i.kind == "SPAWNER_GROUP") {
            candidates.extend(crate::scene::spawner_records(&nearby, item.payload_offset as usize)?);
        }
        let source = candidates.into_iter().find(|s| s.name == alternate).context("installed alternate rectangle")?;
        assert_eq!(source.process_type, 0xdadf_1043);
        let other_object = sid(&source.name);
        self.install_spawner(source);
        self.entities.insert(other_object, vec![560]);
        assert!(World::spawn(self, other_object));
        let unsupported = current(self);
        let cut = scripted_ap::script_nav_input(self, actor).unwrap().contact_cut;
        assert_eq!((cut.objects.registered, cut.objects.external_producers), (0, 1));
        assert!(!without_structural_proof(self, unsupported, false));
        assert!(World::kill(self, other_object));
        self.install_spawner(blocker.clone());
        self.entities.insert(object, vec![id]);
        // Same licensed original body/spawner, but deliberately withheld
        // its cooked foreground producer. This is unknown, not detached.
        assert!(World::spawn(self, object));
        let missing_body = current(self);
        let cut = scripted_ap::script_nav_input(self, actor).unwrap().contact_cut;
        assert_eq!((cut.objects.registered, cut.objects.unresolved), (0, 1));
        assert!(!without_structural_proof(self, missing_body, false));
        assert!(World::kill(self, object));
        // The independent no-body control has retired before the proper
        // original constructor and actual collision transform are used.
        self.ground.add_prop_collision(id, &geometry, matrix.to_cols_array(), false);
        assert!(World::spawn(self, object));

        let soldier = records.iter().find(|r| r.name == golden.soldier).context("real Soldier spawner")?;
        let soldier_id = sid(&soldier.name);
        assert_eq!(soldier.position, golden.stock[..3]);
        self.install_spawner(soldier.clone());
        self.declare_npc(soldier_id);
        self.entities.insert(soldier_id, vec![559]);
        assert!(World::spawn(self, soldier_id));
        self.sync_agents();
        let old_body = ActorInstance { object: soldier_id, generation: self.binding_generation(soldier_id) };
        assert!(self.scripted_ap_contact_sources.soldier_source(old_body).is_some_and(|r| r.standard_body));
        let checks = |stage: &Stage, plan, key: &str, relation, req: Option<RectangleQuery>, slots_expected| {
            let (observed, shapes) = stage.object_navigation.1.registered_actor_fixture_rows(resident);
            let mut known = scripted_ap::controlled_idle_actor_rows(stage).expect("real known actor registrations");
            known.extend(shapes.into_iter().map(ActorNavSlot::StructuralRectangle));
            assert_eq!(known.len(), slots_expected, "{} {key}", golden.mark);
            let mut slots = [ActorNavSlot::Vacant; 256];
            slots[..known.len()].copy_from_slice(&known);
            let computed = scripted_ap::actor_contact_native_hashes(stage, CompleteActorNavCensus {
                plan, slots: &slots, ordinary_zero_clearance: true, relations: relation,
                rectangles: Some((&stage.object_navigation.1, req.unwrap_or(observed))),
            });
            if req.is_some() {
                assert!(computed.is_none(), "{} stale/foreign observation {key}", golden.mark);
                return;
            }
            let (raw, finished) = computed.expect("proved subset produces the local raster");
            let native = &golden.states[key];
            let hex = |a| format!("{a:016x}");
            assert_eq!(hex(raw[0]), native.masks[0], "{} {key}: whole raw shape/ground plane", golden.mark);
            assert_eq!(hex(raw[2]), native.masks[2], "{} {key}: separate actor plane", golden.mark);
            if native.count == 2 {
                let after = finished.expect("original route origin still has reachable cells");
                assert_eq!(after.map(hex), [native.masks[0].clone(), native.masks[1].clone()],
                    "{} {key}: both finished masks", golden.mark);
            } else {
                assert!(finished.is_none(), "{} {key}: original start obstructed", golden.mark);
            }
        };
        let [all, without_object, only_requester, recycled] = golden.slots;
        let p = current(self);
        let cut = scripted_ap::script_nav_input(self, actor).unwrap().contact_cut;
        assert_eq!((cut.objects.registered, cut.objects.unresolved), (1, 0));
        assert!(!cut.objects.after_pose_pass, "real AP intake precedes the actual object publication hook");
        assert!(!without_structural_proof(self, p, false), "a live Stage lease cannot be omitted");
        assert!(!without_structural_proof(self, p, true), "a foreign empty table cannot stand for +88");
        assert!(!scripted_ap::resolve_static_nav_path(
            self, npc, p, scripted_ap::ContactObstacleState::ObservedRecords(0),
        ), "static witness cannot convert the live physical row to empty");
        checks(self, p, "all_spawned", hostile, None, all);

        // The P577 lane uses the actual production calls, including the
        // post-pose object pass; no hand-filled contact slot is passed to it.
        // Compare the already isolated native object subset, not a claim
        // about Soldiers, reserves, companion rows or the live mixed pool.
        {
            use crate::nav::local_contact::ActorContactRaster;
            #[derive(serde::Deserialize)]
            struct Read {
                raw: [String; 3],
            }
            #[derive(serde::Deserialize)]
            struct Native {
                mark: String,
                phase_order: HashMap<String, Read>,
            }
            let observed: Vec<Native> = serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"), "/tests/data/nd-live-contact-cut-order.json"
            )))?;
            let native = observed.into_iter().find(|row| row.mark == golden.mark)
                .context("same authored FB518 and PPU table case")?;
            let npcs = std::slice::from_ref(npc);
            let read_cut = |s: &Stage, key: &str| -> anyhow::Result<()> {
                assert!(scripted_ap::actual_nav_publication_is_current_for_test(s, npc));
                let input = scripted_ap::script_nav_input(s, actor).context("owned Stage late cut")?;
                let plan = scripted_ap::script_nav_plan(s, actor).context("original early two-node plan")?;
                let cut = input.contact_cut;
                assert_eq!(plan.nodes, golden.nodes.map(Vec3::from_array));
                assert!(cut.objects.after_pose_pass);
                assert_eq!(cut.objects.pending_known_refreshes, 0);
                assert_eq!(cut.objects.anchor_not_published, 0);
                assert_eq!(cut.mixed_pool, scripted_ap::LiveFieldPublication::Unavailable);
                assert!(!scripted_ap::has_local_nav_path_for_test(s, actor));
                let footprints = s.object_navigation.known_ordinary_actor_footprints(
                    &s.navigation, cut.objects, resident, cut.relation_header.context("real NPC header phase")?,
                ).context("actual host object leases")?;
                let grid = ActorContactRaster::build(&s.navigation, resident, input.polygon, plan.nodes, &[], &footprints)
                    .context("known rectangle subset only")?;
                let (hashes, _) = grid.native_hashes(input.origin);
                assert_eq!(hashes.map(|h| format!("{h:016x}")), native.phase_order[key].raw,
                    "{} {key}", golden.mark);
                Ok(())
            };
            let props = |s: &Stage| {
                scripted_ap::OpenSynchronousContactCut::observe(s, actor, resident).objects
            };
            let old = props(self);
            assert!(!old.after_pose_pass);
            let original_root = self.agents.get(actor.object).context("actual request owner")?.position;
            assert!(World::request_nav_blocker_shape(self, object, false));
            assert!(World::request_nav_blocker_shape(self, object, true));
            assert_eq!(props(self).pending_known_refreshes, 1);
            scripted_ap::capture_stage_navigation_prefix(self, npcs, step);
            assert!(scripted_ap::script_nav_input(self, actor).is_none(),
                "post-Agent work must not consume the earlier shape lease");
            scripted_ap::finish_stage_navigation_after_props(self, npcs, step);
            read_cut(self, "after_prop_publication")?;

            // Do not rebuild the plan with a newly posed body or use
            // the old shape receipt merely because the clock matches.
            let shifted = Mat4::from_translation(Vec3::X) * matrix;
            self.ground.move_body(id, shifted.to_cols_array());
            assert_eq!(props(self).anchor_not_published, 1);
            assert!(!scripted_ap::actual_nav_publication_is_current_for_test(self, npc));
            scripted_ap::capture_stage_navigation_prefix(self, npcs, step);
            assert!(scripted_ap::script_nav_input(self, actor).is_none());
            scripted_ap::finish_stage_navigation_after_props(self, npcs, step);
            read_cut(self, "root_changed_after_publication")?;

            assert!(World::request_nav_blocker_shape(self, object, true));
            assert!(!scripted_ap::actual_nav_publication_is_current_for_test(self, npc),
                "same-frame rearm changes the exact object-table epoch");
            let rearmed = props(self);
            assert!(rearmed.after_pose_pass);
            assert_eq!(rearmed.pending_known_refreshes, 1);

            // Cannot close over changed actor, even if this clock and
            // the known structural producers have now run.
            scripted_ap::capture_stage_navigation_prefix(self, npcs, step);
            self.agents.get_mut(actor.object).unwrap().position[0] += 0.03125;
            scripted_ap::finish_stage_navigation_after_props(self, npcs, step);
            assert!(scripted_ap::script_nav_input(self, actor).is_none());
            self.agents.get_mut(actor.object).unwrap().position = original_root;
            scripted_ap::finish_stage_navigation_after_props(self, npcs, step);
            assert!(scripted_ap::script_nav_input(self, actor).is_none(),
                "failed prefix cannot be consumed twice even after recovering original coordinates");

            self.ground.move_body(id, matrix.to_cols_array());
            // The shifted dirty recompute is deliberately issued
            // anew; otherwise original no-dirty motion retains corners.
            assert!(World::request_nav_blocker_shape(self, object, true));
            scripted_ap::capture_stage_navigation_prefix(self, npcs, step);
            let saved = self.npc_nav_controllers.clone();
            let old_query = self.npc_nav_controllers.ticket(actor).unwrap();
            assert!(self.npc_nav_controllers.reset_query(old_query).is_some());
            scripted_ap::finish_stage_navigation_after_props(self, npcs, step);
            assert!(scripted_ap::script_nav_input(self, actor).is_none(),
                "old early receipt cannot cross reset of the same bound actor");
            self.npc_nav_controllers = saved;
            scripted_ap::capture_stage_navigation_prefix(self, npcs, step);
            scripted_ap::finish_stage_navigation_after_props(self, npcs, step);
            read_cut(self, "after_prop_publication")?;
            assert_eq!(self.agents.get(actor.object).unwrap().position, original_root);
        }

        // A same-clock physics update that has not reached the ordinary
        // row publication cannot be certified as its old anchor.
        self.ground.move_body(id, (Mat4::from_translation(Vec3::X) * matrix).to_cols_array());
        let stale_pose = current(self);
        let cut = scripted_ap::script_nav_input(self, actor).unwrap().contact_cut;
        assert_eq!(cut.objects.anchor_not_published, 1);
        checks(self, stale_pose, "anchor not published", hostile, Some(cut.objects.query), all);
        self.ground.move_body(id, matrix.to_cols_array());
        self.sync_prop_activity();
        let p = current(self);
        let cut = scripted_ap::script_nav_input(self, actor).unwrap().contact_cut;
        assert!(cut.objects.after_pose_pass);
        assert_eq!(cut.objects.anchor_not_published, 0);
        use scripted_ap::LiveFieldPublication::Unavailable;
        assert_eq!((cut.actor_row_publication, cut.mixed_pool), (Unavailable, Unavailable),
            "a current shape pass does not close the other lanes");
        assert_eq!(cut.relation_header, self.nav_contact_relations.observed_header(self.now),
            "a current shape pass does not fabricate a relation publication");
        checks(self, p, "all_spawned", hostile, None, all);
        let older = self.object_navigation.1.registered_actor_fixture_rows(resident).0;
        assert!(World::request_nav_blocker_shape(self, object, false));
        let p = current(self);
        checks(self, p, "shape_detached", hostile, None, all);
        checks(self, p, "old active observation", hostile, Some(older), all);
        assert!(!without_structural_proof(self, p, false),
            "inactive participation does not extinguish the registered weak row");
        assert!(World::request_nav_blocker_shape(self, object, true));
        let p = current(self);
        checks(self, p, "shape_requested", hostile, None, all);
        self.sync_prop_activity();
        let p = current(self);
        checks(self, p, "shape_published", hostile, None, all);
        self.agents.get_mut(soldier_id).unwrap().position = golden.near[..3].try_into()?;
        // The CPU fixture only supplies established pose/relationship inputs;
        // it does not claim a live host relation publisher or NPC write phase.
        checks(self, p, "relationship_not_published", hostile, None, all);
        checks(self, p, "relationship_published", friendly, None, all);
        self.agents.get_mut(soldier_id).unwrap().position = golden.side[..3].try_into()?;
        checks(self, p, "friendly_side", friendly, None, all);
        self.agents.get_mut(soldier_id).unwrap().position = golden.near[..3].try_into()?;
        let old_ticket = self.object_navigation.0[&object].shape.as_ref().unwrap().lease.unwrap();
        assert!(World::kill(self, object));
        let removed = current(self);
        assert_eq!(scripted_ap::script_nav_input(self, actor).unwrap().contact_cut.objects.registered, 0);
        checks(self, removed, "object_retired", friendly, None, without_object);
        assert!(World::kill(self, soldier_id));
        assert!(self.scripted_ap_contact_sources.soldier_source(old_body).is_none());
        // Let the native-style lifetime tick drop the controlled Agent
        // before the following independent fixture spawns the same name.
        self.sync_agents();
        let rest = current(self);
        checks(self, rest, "both_retired", friendly, None, only_requester);
        assert!(World::spawn(self, object));
        let fresh = current(self);
        assert!(!self.object_navigation.1.set_requested(old_ticket, false));
        assert!(!without_structural_proof(self, fresh, false));
        checks(self, fresh, "retired cohort observation", hostile, Some(older), recycled);
        checks(self, fresh, "shape_recycled", hostile, None, recycled);
        assert!(World::kill(self, object));
        Ok(current(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nav::{NavMesh, Poly};

    #[test]
    fn stale_polygon_lease_cannot_touch_new_resident() {
        let point = Vec3::ZERO;
        let mesh = NavMesh { name: "unit".into(), id: 1, parent: None, origin: Vec3::ZERO,
            polys: vec![Poly { vertices: [Vec3::new(-1.,0.,-1.), Vec3::new(-1.,0.,1.),
                Vec3::new(1.,0.,1.),Vec3::new(1.,0.,-1.)], count: 4,
                flags: 0, link: u8::MAX, neighbours: [u8::MAX; 4], cost: 1. }],
             links: vec![] };
        let mut nav = Navigation::default();
        let mut objects = Objects::default();
        nav.add(mesh.clone());
        objects.birth(3, 33, &mut nav);
        assert!(objects.mark_polygon(3, Some(point), &mut nav) && nav.find(point).is_none());
        nav.clear();
        nav.add(mesh.clone());
        assert!(objects.mark_polygon(3, None, &mut nav));
        assert!(nav.find(point).is_some());
        assert!(objects.mark_polygon(3, Some(point), &mut nav));
        objects.birth(3, 34, &mut nav);
        assert!(nav.find(point).is_some());
        assert!(objects.mark_polygon(3, Some(point), &mut nav));
        nav.clear();
        let mut recovered = Navigation::default();
        recovered.add(mesh);
        recovered.mark_polygon_for_object(point).unwrap();
        objects.retire(3, &mut recovered);
        assert!(recovered.find(point).is_none());
    }

    #[cfg(feature = "runtime")]
    #[test]
    #[ignore = "requires installed BCAS20097; script dispatch, authored scene and collision modules only"]
    fn installed_object_nav_shape_commands_do_not_own_polygon_marks() -> anyhow::Result<()> {
        use super::super::{PACKAGE_LIMIT, sid, tests::installed_archive};
        use crate::{dc::Dc, ground::PropCollision, mesh::Loaded,
            scene::spawner_records, ss::{Runtime, World}};
        use anyhow::Context;
        use crysirror_core::vfs::VfsProvider;
        use glam::{Mat4, Quat};

        let levels = installed_archive("object-nav-scene", "pak22.psarc")?;
        let art = installed_archive("object-nav-art", "actor27.psarc")?;
        let scripts = installed_archive("object-nav-script", "dc1.psarc")?;
        let village = crysirror_resource::read_all(
            scripts.open("ss-village-war.bin")?.as_ref(), PACKAGE_LIMIT,
        )?;
        let cases = [
            ("village-2-hub-2a-ingame10.pak", "vil3-door-a-3", 0x87e3_ac62, 12, vec![3, 4]),
            ("village-3-a-1-ingame10.pak", "vil3-door-a-1", 0x486b_adc9, 14, vec![3, 4]),
            ("village-3-a-1-ingame10.pak", "collapse-blocker-1", 0x486b_adc9, 14, vec![0]),
            ("village-3-a-1-ingame10.pak", "vil-collapse-wall-a-1", 0x486b_adc9, 12, vec![20]),
        ];
        for (area, name, mesh_id, stock_face, joints) in cases {
            let level = Loaded::read(levels.open(area)?.as_ref(), PACKAGE_LIMIT)?;
            let mut stage = Stage::default();
            let mut spawners = Vec::new();
            for item in &level.directory.items {
                let offset = item.payload_offset as usize;
                if item.kind == "NAV_MESH_1" && level.u32(offset + 72)? == mesh_id {
                    stage.navigation.add(NavMesh::read(&level, offset)?);
                } else if item.kind == "SPAWNER_GROUP" {
                    spawners.extend(spawner_records(&level, offset)?);
                }
            }
            let source = spawners.into_iter().find(|s| s.name == name).context("spawner")?;
            assert_eq!(source.process_type, sid("SimpleActor"));
            assert!(source.parent.is_none());
            let model = format!("{}.pak", source.art_group.as_deref().context("art group")?);
            let model = Loaded::read(art.open(&model)?.as_ref(), PACKAGE_LIMIT)?;
            let skeleton = crate::skeleton::of_package(&model)?;
            let geometry = PropCollision::read(&model, &|joint| skeleton.as_ref()
                .and_then(|s| s.inverse_bind.get(joint))
                .map(|m| Mat4::from_cols_array(m).inverse()))?;
            assert_eq!(geometry.objects.iter().map(|part| part.joint.unwrap()).collect::<Vec<_>>(), joints);
            let (object, entity) = (sid(name), 201);
            let transform = Mat4::from_rotation_translation(Quat::from_array(source.rotation),
                Vec3::from_array(source.position));
            stage.ground.add_prop_collision(entity, &geometry, transform.to_cols_array(), false);
            stage.entities.insert(object, vec![entity]); // isolated renderer identity only
            stage.install_spawner(source.clone());
            stage.ground.set_parenting_joint(entity, joints[0]);
            let flags = |stage: &Stage| -> Vec<u8> {
                stage.navigation.meshes[0].polys.iter().map(|p| p.flags).collect()
            };
            assert_eq!(stage.navigation.meshes.len(), 1);
            assert_eq!(stage.navigation.find(Vec3::from_array(source.position)), Some((0, stock_face)), "{name}");
            let base = flags(&stage);
            let mut rt = Runtime::new(Dc::default());
            let script = rt.dc.load(sid("ss-village-war"), &village)?.base;
            // Verify actual compiled native call sites and self binding.
            // The test explicitly maps this process to the fixture owner;
            // it does not claim the retail state executes on these props.
            let owner = rt.spawn(sid("module-object-nav-control"), 0x3b5a_d236, Some(object))?;
            assert_eq!(rt.call_for_test(&mut stage, "block-nav-poly-under-object", &[])?, 0);
            let dispatch = |rt: &mut Runtime, stage: &mut Stage, name: &str| -> anyhow::Result<()> {
                assert_eq!(rt.call_for_test(stage, name, &[object])?, 0);
                Ok(())
            };
            dispatch(&mut rt, &mut stage, "enable-nav-blocker-object")?;
            dispatch(&mut rt, &mut stage, "block-nav-poly-under-object")?;
            assert!(!stage.object_navigation.0.contains_key(&object));
            assert_eq!(flags(&stage), base);
            assert!(World::spawn(&mut stage, object));
            stage.sync_prop_activity();
            assert!(stage.ground.authored_parent_support(entity).is_some());
            let shape = |stage: &Stage| stage.object_navigation.0[&object].pending_shape;
            assert_eq!(shape(&stage), None);
            for (native, expected) in [("disable-nav-blocker-object", ShapeRequest::Detach),
                ("enable-nav-blocker-object", ShapeRequest::Refresh),
                ("disable-nav-blocker-object", ShapeRequest::Detach)] {
                dispatch(&mut rt, &mut stage, native)?;
                assert_eq!(shape(&stage), Some(expected));
                assert_eq!(flags(&stage), base);
                assert!(stage.ground.authored_parent_support(entity).is_some());
            }
            dispatch(&mut rt, &mut stage, "block-nav-poly-under-object")?;
            let mut marked = base.clone();
            marked[stock_face] |= 2;
            assert_ne!(marked, base);
            assert_eq!(flags(&stage), marked);
            rt.run_owned_lambda_for_test(&mut stage, owner, script + 0x1a280)?;
            assert_eq!(shape(&stage), Some(ShapeRequest::Refresh));
            assert_eq!(flags(&stage), marked);
            rt.run_owned_lambda_for_test(&mut stage, owner, script + 0x1a260)?;
            assert_eq!(shape(&stage), Some(ShapeRequest::Detach));
            assert_eq!(flags(&stage), marked);
            assert!(stage.ground.authored_parent_support(entity).is_some());
            let mut outside = source.position;
            outside[1] += 100.; // explicitly not an authored locator
            World::place(&mut stage, object, outside, source.rotation);
            dispatch(&mut rt, &mut stage, "unblock-nav-poly-under-object")?;
            assert_eq!(flags(&stage), base, "clear the recorded face, not current position");
            assert_eq!(shape(&stage), Some(ShapeRequest::Detach));
            World::place(&mut stage, object, source.position, source.rotation);
            dispatch(&mut rt, &mut stage, "block-nav-poly-under-object")?;
            assert_eq!(flags(&stage), marked);
            World::place(&mut stage, object, outside, source.rotation);
            dispatch(&mut rt, &mut stage, "block-nav-poly-under-object")?;
            assert_eq!(flags(&stage), base, "replacement clears the previous face even on miss");
            World::place(&mut stage, object, source.position, source.rotation);
            dispatch(&mut rt, &mut stage, "block-nav-poly-under-object")?;
            assert!(World::set_visible(&mut stage, object, false)); // hide, not death
            dispatch(&mut rt, &mut stage, "enable-nav-blocker-object")?;
            assert_eq!(shape(&stage), Some(ShapeRequest::Refresh));
            assert_eq!(flags(&stage), marked);
            World::kill(&mut stage, object);
            assert!(!stage.object_navigation.0.contains_key(&object));
            assert_eq!(flags(&stage), base);
            assert!(World::spawn(&mut stage, object));
            assert_eq!(shape(&stage), None);
            dispatch(&mut rt, &mut stage, "block-nav-poly-under-object")?;
            assert_eq!(flags(&stage), marked);
            stage.clear_spawners();
            assert_eq!(flags(&stage), base);
            assert!(stage.object_navigation.0.is_empty());
        }
        Ok(())
    }

    #[cfg(feature = "runtime")]
    #[test]
    #[ignore = "requires installed BCAS20097; uses extracted original Module-only shape cases"]
    fn installed_object_nav_convex_shape_refresh_uses_owned_foreground_and_current_pose() -> anyhow::Result<()> {
        use super::super::{PACKAGE_LIMIT, sid, tests::installed_archive};
        use crate::{ground::PropCollision, mesh::Loaded, scene::spawner_records, ss::World};
        use anyhow::Context;
        use crysirror_core::vfs::VfsProvider;
        use glam::{Mat4, Quat};
        use serde::Deserialize;

        #[derive(Deserialize)]
        struct Part {
            joint: usize,
            identity: [[f32; 3]; 2],
            rotated: [[f32; 3]; 2],
        }
        #[derive(Deserialize)]
        struct Reference {
            name: String,
            area: String,
            part: Vec<Part>,
            union: [[f32; 3]; 2],
            moved_union: [[f32; 3]; 2],
            moved_reference: ([f32; 3], [f32; 4]),
        }
        let oracle: Vec<Reference> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"), "/tests/data/nd-object-nav-convex.json"
        )))?;
        assert_eq!(oracle.len(), 4);
        let levels = installed_archive("object-nav-convex-scene", "pak22.psarc")?;
        let actors = installed_archive("object-nav-convex-art", "actor27.psarc")?;
        let recs = |area: &str| -> anyhow::Result<Vec<SpawnerRecord>> {
            let p = Loaded::read(levels.open(area)?.as_ref(), PACKAGE_LIMIT)?;
            let mut records = Vec::new();
            for item in p.directory.items.iter().filter(|x| x.kind == "SPAWNER_GROUP") {
                records.extend(spawner_records(&p, item.payload_offset as usize)?);
            }
            Ok(records)
        };
        let accuracy = |(lo, hi): (Vec3, Vec3), golden: [[f32; 3]; 2], label: &str| {
            for (got, expect) in [(lo, golden[0]), (hi, golden[1])] {
                let err = (got - Vec3::from_array(expect)).abs().max_element();
                assert!(err < 2e-5, "{label} AABB rust={got:?} original={expect:?} error={err}");
            }
        };
        for result in oracle {
            let src = recs(&result.area)?.into_iter().find(|s| s.name == result.name).context("source")?;
            let art = src.art_group.as_ref().context("art")?;
            let art = Loaded::read(actors.open(&format!("{art}.pak"))?.as_ref(), PACKAGE_LIMIT)?;
            let skeleton = crate::skeleton::of_package(&art)?.context("stock rig")?;
            let bind = |j| skeleton.inverse_bind.get(j).map(|m| Mat4::from_cols_array(m).inverse());
            let geometry = PropCollision::read(&art, &bind)?;
            let mut decoded = Vec::new();
            crate::collision::prop_geometry(&art, &bind, &mut |_, _| {}, &mut |i, shape| decoded.push((i, shape)))?;
            assert_eq!(decoded.len(), result.part.len());
            let motion = Mat4::from_rotation_translation(Quat::from_rotation_y(0.63), Vec3::new(1.2, 0.4, -0.25));
            for ((i, shape), row) in decoded.into_iter().zip(&result.part) {
                assert_eq!(geometry.objects[i].joint, Some(row.joint));
                accuracy(shape.in_frame(Mat4::IDENTITY).unwrap(), row.identity, &result.name);
                accuracy(shape.in_frame(motion).unwrap(), row.rotated, &result.name);
                assert!(shape.in_frame(Mat4::from_scale(Vec3::new(1., 2., 1.))).is_none());
            }
            let mut stage = Stage::default();
            let (name, entity) = (sid(&src.name), 201);
            let root = Mat4::from_rotation_translation(Quat::from_array(src.rotation).normalize(), Vec3::from_array(src.position));
            stage.entities.insert(name, vec![entity]);
            stage.install_spawner(src.clone());
            stage.ground.add_prop_collision(entity, &geometry, root.to_cols_array(), false);
            let bounds = |stage: &Stage| {
                stage.object_navigation.0.get(&name).and_then(|o| o.shape.as_ref()).and_then(|s| s.bounds)
            };
            assert!(bounds(&stage).is_none(), "loading did not instantiate the object");
            assert!(World::spawn(&mut stage, name));
            let initial = bounds(&stage).context("initial FB028 geometry")?;
            assert_eq!(initial.reference, root);
            accuracy((initial.lo, initial.hi), result.union, &result.name);
            // Request alone must not replace origin or pose; the named
            // body may move between script dispatch and FB518.
            assert!(World::request_nav_blocker_shape(&mut stage, name, false));
            assert!(bounds(&stage).is_none());
            assert!(World::request_nav_blocker_shape(&mut stage, name, true));
            let mut palette = vec![Mat4::IDENTITY; skeleton.names.len()];
            palette[result.part[0].joint] = motion;
            stage.ground.pose_body(entity, &palette);
            assert!(bounds(&stage).is_none(), "enable only requests the new geometry");
            stage.sync_prop_activity();
            let different = bounds(&stage).context("post-pose refresh")?;
            accuracy((different.lo, different.hi), result.moved_union, &result.name);
            let (_, q, t) = different.reference.to_scale_rotation_translation();
            let (expect_t, expect_q) = result.moved_reference;
            assert!(t.distance(Vec3::from_array(expect_t)) < 2e-5);
            assert!(q.dot(Quat::from_array(expect_q)).abs() > 0.999999);
            if result.part.len() == 1 {
                assert_eq!((different.lo, different.hi), (initial.lo, initial.hi));
                assert_ne!(different.reference, initial.reference);
            } else {
                assert_eq!(different.reference, initial.reference);
                assert_ne!((different.lo, different.hi), (initial.lo, initial.hi));
            }
            assert!(World::request_nav_blocker_shape(&mut stage, name, true));
            assert_eq!(bounds(&stage), Some(different), "existing candidate is replaced only at refresh");
            assert!(World::request_nav_blocker_shape(&mut stage, name, false));
            stage.sync_prop_activity();
            assert!(bounds(&stage).is_none(), "not revived by the canceled update");
            assert!(World::request_nav_blocker_shape(&mut stage, name, true));
            stage.ground.add_prop_collision(entity, &PropCollision::default(), root.to_cols_array(), true);
            stage.sync_prop_activity();
            assert!(bounds(&stage).is_none(), "a missing cooked body cannot provide bounds");
            assert!(World::kill(&mut stage, name));
            assert!(bounds(&stage).is_none());
            assert!(!World::request_nav_blocker_shape(&mut stage, name, true));
            stage.ground.add_prop_collision(entity, &geometry, root.to_cols_array(), false);
            assert!(World::spawn(&mut stage, name));
            assert_eq!(bounds(&stage), Some(initial), "a fresh binding has its own geometry");
            stage.clear_spawners();
            assert!(bounds(&stage).is_none());
            let mut no_nav = src.clone();
            no_nav.properties.retain(|(key, _)| *key != 0xa88f_1ca6);
            no_nav.properties.push((0xa88f_1ca6, Property::Int(1)));
            assert!(!ordinary_shape(&no_nav));
            assert!(ordinary_shape(&src));
            no_nav = src.clone();
            no_nav.properties.push((0x188f_087a, Property::Sid(1)));
            assert!(!ordinary_shape(&no_nav));
            no_nav = src;
            no_nav.parent = Some("controlled-other-owner".into());
            assert!(!ordinary_shape(&no_nav));
        }
        Ok(())
    }
    #[cfg(feature = "runtime")]
    #[test]
    #[ignore = "installed BCAS20097 ordinary object publication and original synchronous NAV masks, no game"]
    fn installed_object_nav_shape_leases_reach_original_local_occupancy() -> anyhow::Result<()> {
        use super::super::{PACKAGE_LIMIT, sid, tests::installed_archive};
        use crate::{
            ground::PropCollision, mesh::Loaded,
            nav::local_contact::StaticGrid, scene::spawner_records, ss::World,
        };
        use anyhow::Context;
        use crysirror_core::vfs::VfsProvider;
        use glam::{Mat4, Quat, Vec2};
        use serde::Deserialize;

        #[derive(Deserialize)]
        struct Row {
            mesh: String,
            face: usize,
            anchor: [f32; 3],
            corners: [[f32; 2]; 4],
        }
        #[derive(Deserialize)]
        struct Grid {
            seed: usize,
            root: [f32; 3],
            active: [String; 2],
            empty: [String; 2],
            changed: [usize; 2],
        }
        #[derive(Deserialize)]
        struct Case {
            name: String,
            area: String,
            initial: Row,
            moved: Row,
            foreign_mark: Row,
            grid: Grid,
        }
        let expected: Vec<Case> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"), "/tests/data/nd-object-nav-publication.json"
        )))?;
        assert_eq!(expected.len(), 4);
        let areas = installed_archive("ordinary-shape-publish-NAV", "pak22.psarc")?;
        let art = installed_archive("ordinary-shape-publish-body", "actor27.psarc")?;

        for case in expected {
            let map = Loaded::read(areas.open(&case.area)?.as_ref(), PACKAGE_LIMIT)?;
            let mut spawners = vec![];
            for item in map.directory.items.iter().filter(|i| i.kind == "SPAWNER_GROUP") {
                spawners.extend(spawner_records(&map, item.payload_offset as usize)?);
            }
            let source = spawners.into_iter().find(|s| s.name == case.name).context("stock object")?;
            assert!(ordinary_shape(&source));
            let model = format!("{}.pak", source.art_group.as_ref().context("asset")?);
            let model = Loaded::read(art.open(&model)?.as_ref(), PACKAGE_LIMIT)?;
            let rig = crate::skeleton::of_package(&model)?.context("installed rig")?;
            let body = PropCollision::read(&model, &|j| {
                rig.inverse_bind.get(j).map(|m| Mat4::from_cols_array(m).inverse())
            })?;
            let pivot = body.objects[0].joint.context("installed collision-part joint")?;
            let root = Mat4::from_rotation_translation(Quat::from_array(source.rotation),
                Vec3::from_array(source.position));
            let (object, entity) = (sid(&source.name), 201);
            let mut stage = Stage::default();
            stage.navigation.add_package(&map, &map.directory)?;
            let mesh_id = u32::from_str_radix(&case.initial.mesh, 16)?;
            let index = stage.navigation.meshes.iter().position(|m| m.id == mesh_id).context("stock mesh")?;
            let resident = stage.navigation.contact_resident(index).context("stock residency")?;
            stage.entities.insert(object, vec![entity]);
            stage.install_spawner(source);
            stage.ground.add_prop_collision(entity, &body, root.to_cols_array(), false);

            let read_row = |stage: &Stage, ticket| stage.object_navigation.1.ordinary_receipt(ticket);
            let check = |stage: &Stage, ticket, reference: &Row, anchor_x_shift: f32| {
                let (anchor, footprint) = read_row(stage, ticket).expect("published row");
                assert_eq!(footprint.hit.resident, resident);
                assert_eq!(footprint.hit.resident.mesh, u32::from_str_radix(&reference.mesh, 16).unwrap());
                assert_eq!(footprint.hit.face, reference.face, "{}", case.name);
                assert!(anchor.distance(Vec3::from_array(reference.anchor) + Vec3::X * anchor_x_shift) < 2e-5);
                for (got, original) in footprint.offsets.iter().zip(reference.corners) {
                    assert!((*got - Vec2::from_array(original)).abs().max_element() < 2e-5,
                        "{}: {got:?} != {original:?}", case.name);
                }
            };
            let sample: Vec3 = case.grid.root.into();
            let build = |stage: &Stage, query| {
                stage.object_navigation.1.build_local_grid(&stage.navigation.meshes[index],
                    resident, case.grid.seed, sample, query)
            };
            let fmt = |h: [u64; 2]| h.map(|x| format!("{x:016x}"));
            let empty = &case.grid.empty;
            assert_eq!(&fmt(StaticGrid::build(&stage.navigation.meshes[index],
                case.grid.seed, sample).expect("static sample").hashes()), empty, "{}", case.name);
            assert!(case.grid.changed[0] > 0);
            let before = stage.object_navigation.1.query(resident);
            assert_eq!(&fmt(build(&stage, before).unwrap().hashes()), empty);

            assert!(World::spawn(&mut stage, object));
            let lease = stage.object_navigation.0[&object].shape.as_ref().unwrap().lease.unwrap();
            check(&stage, lease, &case.initial, 0.);
            let active = stage.object_navigation.1.query(resident);
            assert!(build(&stage, before).is_none());
            assert_eq!(fmt(build(&stage, active).unwrap().hashes()), case.grid.active, "{}", case.name);

            // Root moves in the physics module without recomputing the
            // shape: the original FB298 publishes only the new anchor.
            stage.ground.move_body(entity, (Mat4::from_translation(Vec3::X) * root).to_cols_array());
            stage.sync_prop_activity();
            check(&stage, lease, &case.initial, 1.);
            assert!(build(&stage, active).is_none());
            stage.ground.move_body(entity, root.to_cols_array());
            stage.sync_prop_activity();

            assert!(World::mark_nav_polygon_under_object(&mut stage, object, true));
            assert!(World::request_nav_blocker_shape(&mut stage, object, true));
            check(&stage, lease, &case.initial, 0.);
            stage.sync_prop_activity();
            check(&stage, lease, &case.initial, 0.);
            assert!(World::mark_nav_polygon_under_object(&mut stage, object, false));
            assert!(stage.navigation.set_blocked(root.w_axis.truncate(), true));
            assert!(World::request_nav_blocker_shape(&mut stage, object, true));
            stage.sync_prop_activity();
            check(&stage, lease, &case.foreign_mark, 0.);
            assert!(stage.navigation.set_blocked(root.w_axis.truncate(), false));
            assert!(World::request_nav_blocker_shape(&mut stage, object, true));
            stage.sync_prop_activity();

            let mut palette = vec![Mat4::IDENTITY; rig.names.len()];
            palette[pivot] = Mat4::from_rotation_translation(Quat::from_rotation_y(0.63),
                Vec3::new(1.2, 0.4, -0.25));
            stage.ground.pose_body(entity, &palette);
            // Enable while attached: the incumbent keeps its own corner data
            // until the settled body pose is consumed by this same lease.
            assert!(World::request_nav_blocker_shape(&mut stage, object, true));
            check(&stage, lease, &case.initial, 0.);
            stage.sync_prop_activity();
            check(&stage, lease, &case.moved, 0.);
            palette[pivot] = Mat4::IDENTITY;
            stage.ground.pose_body(entity, &palette);

            stage.ground.move_body(entity, (Mat4::from_translation(Vec3::Y * 100.) * root).to_cols_array());
            assert!(World::request_nav_blocker_shape(&mut stage, object, true));
            stage.sync_prop_activity();
            assert!(read_row(&stage, lease).is_none(), "dirty miss detaches incumbent");
            assert_eq!(&fmt(build(&stage, stage.object_navigation.1.query(resident)).unwrap().hashes()), empty);
            stage.ground.move_body(entity, root.to_cols_array());
            stage.sync_prop_activity();
            assert!(read_row(&stage, lease).is_none(), "moving anchor alone never reattaches");
            assert!(World::request_nav_blocker_shape(&mut stage, object, true));
            assert!(read_row(&stage, lease).is_none());
            stage.sync_prop_activity();
            check(&stage, lease, &case.initial, 0.);
            assert!(World::request_nav_blocker_shape(&mut stage, object, false));
            assert!(read_row(&stage, lease).is_none());
            assert!(World::request_nav_blocker_shape(&mut stage, object, true));
            assert!(World::request_nav_blocker_shape(&mut stage, object, false));
            stage.sync_prop_activity();
            assert!(read_row(&stage, lease).is_none(), "disable cancels the scheduled enable");
            assert_eq!(&fmt(build(&stage, stage.object_navigation.1.query(resident)).unwrap().hashes()), empty);

            // Exact loaded face flagged as pre-link is a separate
            // native row consumer. Do not publish a guessed rectangle.
            let face = case.initial.face;
            let flags = stage.navigation.meshes[index].polys[face].flags;
            stage.navigation.meshes[index].polys[face].flags |= 0x40;
            assert!(World::request_nav_blocker_shape(&mut stage, object, true));
            stage.sync_prop_activity();
            assert!(read_row(&stage, lease).is_none());
            assert!(build(&stage, stage.object_navigation.1.query(resident)).is_none());
            stage.navigation.meshes[index].polys[face].flags = flags;

            let reference = stage.ground.object_nav_bounds(entity).context("upright box")?;
            let turned = crate::ground::ObjectNavBounds {
                reference: reference.reference * Mat4::from_rotation_x(0.23), ..reference
            };
            let anchor = stage.ground.object_nav_anchor(entity).unwrap();
            assert_eq!(stage.navigation.ordinary_object_footprint(anchor, None, turned),
                ObjectFootprintProbe::Unsupported, "unverified box pitch is not upright");
            let mut missing = Navigation::default();
            missing.add(stage.navigation.meshes[index].clone());
            assert_eq!(missing.ordinary_object_footprint(anchor, None, reference),
                ObjectFootprintProbe::Unsupported, "missing raw face grid is not a known miss");

            assert!(World::kill(&mut stage, object));
            assert!(!stage.object_navigation.1.retire(lease));
            assert!(!stage.object_navigation.1.set_requested(lease, true));
            assert!(World::spawn(&mut stage, object));
            let new = stage.object_navigation.0[&object].shape.as_ref().unwrap().lease.unwrap();
            assert_ne!(new, lease);
            check(&stage, new, &case.initial, 0.);
            let prior_resident = stage.object_navigation.1.query(resident);
            stage.navigation.clear();
            stage.navigation.add_package(&map, &map.directory)?;
            let replacement = stage.navigation.contact_resident(index).unwrap();
            assert_ne!(replacement, resident);
            assert!(stage.object_navigation.1.build_local_grid(&stage.navigation.meshes[index],
                replacement, case.grid.seed, sample, stage.object_navigation.1.query(replacement)).is_none(),
                "new residency cannot treat an incumbent old shape as empty before the next step");
            assert!(World::request_nav_blocker_shape(&mut stage, object, true));
            stage.sync_prop_activity();
            assert!(read_row(&stage, new).is_none(), "new residency cannot adopt stale body row");
            assert!(stage.object_navigation.1.build_local_grid(&stage.navigation.meshes[index],
                replacement, case.grid.seed, sample, prior_resident).is_none());
            assert!(stage.object_navigation.1.build_local_grid(&stage.navigation.meshes[index],
                replacement, case.grid.seed, sample, stage.object_navigation.1.query(replacement)).is_none(),
                "unproven row is not a complete new census");
            stage.clear_spawners();
            assert!(read_row(&stage, new).is_none());
        }
        Ok(())
    }

}
