// SPDX-License-Identifier: MPL-2.0
//! BCAS25009 barge-local NAV v3. Geometry only: authored jump APs own
//! crossing between these meshes, never a proximity or polygon weld.
use super::{HashMap, NO_AUTO_BIRTH, SpawnerRecord, Stage, World, sid};
use crate::{mesh::Loaded, nav::{NavMesh, Navigation, NAV_MAGIC}};
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Quat, Vec3};
use serde_json::{Value, json};

pub(super) const PACKAGE: &str = "grave-03-docks-barges-ingame";

/// Native Docks is the only mounted scope allowed to bind this bridge's
/// embedded collision. Its real render section is created by the normal
/// actor path; the keyframed body attaches to that same entity.
pub(super) fn bridge_source(origin: &str, record: &SpawnerRecord) -> bool {
    origin == PACKAGE && record.name == "grave-bridge-metal-2x2o5-48"
        && record.art_group.as_deref() == Some("grave-bridge-metal-2x2o5")
        && record.process_type == sid("ProcessWaterDisplacementBridge")
        && record.flags & NO_AUTO_BIRTH == 0 && record.parent.is_none()
}

pub(super) fn ramp_source(origin: &str, record: &SpawnerRecord) -> bool {
    origin == PACKAGE && record.name == "ob-gangplank-ramp-1"
        && record.art_group.as_deref() == Some("docks-gangplank-ramp")
        && record.process_type == sid("NdSimpleObject")
        && record.flags & NO_AUTO_BIRTH == 0
        && record.parent.as_deref() == Some("barge-15x10-winch-1")
}

fn winch_blocker_source(record: &SpawnerRecord) -> bool {
    matches!(record.name.as_str(), "sa-docks-collision-1" | "sa-docks-collision-2")
        && record.art_group.as_deref() == Some("collision-4x4")
        && record.process_type == sid("NdSimpleObject")
        && record.flags == 0
        && record.parent.as_deref() == Some("barge-15x10-winch-1")
}

fn shape_count(record: &SpawnerRecord) -> Option<usize> {
    if record.process_type != sid("ProcessWaterDisplacementObject")
        || record.flags & NO_AUTO_BIRTH != 0 || record.parent.is_some()
    { return None; }
    match (record.name.as_str(), record.art_group.as_deref()) {
        ("barge-30x10-backwall-1", Some("grave-col-barge-30x10-backwall")) => Some(9),
        ("barge-20x10-crane-1", Some("grave-col-barge-20x10-crane")) => Some(11),
        ("barge-15x10-winch-1", Some("grave-col-barge-15x10-winch")) => Some(7),
        ("barge-30x10-cargocon-1", Some("grave-col-barge-30x10-cargocon")) => Some(17),
        ("wharf-cluster-c-1", Some("grave-col-wharf-cluster-c")) => Some(13),
        ("wharf-cluster-b-1", Some("grave-col-wharf-cluster-b")) => Some(9),
        _ => None,
    }
}

impl Stage {
    /// 139DC8 / 88FD84 checks a watched parent before composing the
    /// marker's authored local frame. The original Docks goals have no
    /// 990EB6F7 joint selector; 83BDF4 returns the original actor
    /// root at +70 for this route. Match the same live floor owner used
    /// by the collision/NAV adapter; preserve recursion fallback.
    pub(super) fn uc3_docks_script_locator(&self, child: &SpawnerRecord) ->
        Option<(([f32;3], [f32;4]), Option<u32>)>
    {
        let parent_name = match child.name.as_str() {
            "pos-runner-goal-a-1" | "pos-runner-goal-b-1" => "barge-20x10-crane-1",
            "pos-runner-goal-a-2" | "pos-runner-goal-d-1" => "wharf-cluster-c-1",
            "pos-runner-goal-b-2" | "pos-runner-goal-c-1"
                | "pos-runner-goal-c-2" | "pos-runner-goal-d-2" => "barge-30x10-cargocon-1",
            // Terminal moves, not a third combat-zone request.
            "pos-runner-goal-a-3" | "pos-runner-goal-b-3"
                | "pos-runner-goal-c-3" | "pos-runner-goal-d-3" => "wharf-cluster-b-1",
            _ => return None,
        };
        if child.parent.as_deref() != Some(parent_name) || child.process_type != 0
            || child.art_group.is_some() || child.properties.iter().any(|(tag,_)| *tag == 0x990e_b6f7)
        { return None; }
        let owner = sid(parent_name);
        let floor = self.uc3_docks_floors.0.iter().find(|floor| floor.local.parent == Some(owner))?;
        let live = DocksFloors::root_frame(self, owner, floor)?;
        let parent = self.spawners.get(&owner)?;
        // SpawnerRecord stores authored world transforms, not local data.
        // 21BCC applies the original local pose to the fresh parent root.
        let authored = |s: &SpawnerRecord|
            Mat4::from_rotation_translation(Quat::from_array(s.rotation).normalize(), s.position.into());
        let world = Mat4::from_rotation_translation(live.rotation, live.translation)
            * authored(parent).inverse() * authored(child);
        let (_, q, p) = world.to_scale_rotation_translation();
        Some(((p.to_array(), q.normalize().to_array()), Some(owner)))
    }

    /// Original placed blocker pair. Stock winch +1C1C/+1C34
    /// dispatch ordinary kill-entity; the existing activity sync then
    /// removes their contact. Same art elsewhere is not authorization.
    pub(super) fn mount_uc3_docks_winch_blockers(&mut self, art: &str, part: &Loaded,
        spawners: &[SpawnerRecord], next: &mut u32, world: &mut Vec<Value>,
    ) -> Result<()> {
        if art != "collision-4x4" || !spawners.iter().any(winch_blocker_source) {
            return Ok(());
        }
        let rig = crate::skeleton::of_package(part)?.context("Docks original blockers rig")?;
        let bind = |j: usize| rig.inverse_bind.get(j).map(|m| Mat4::from_cols_array(m).inverse());
        let body = crate::ground::PropCollision::read_uc3_docks_winch_blocker(part, &bind)?;
        for record in spawners.iter().filter(|r| winch_blocker_source(r)) {
            let name = sid(&record.name);
            if self.entities.contains_key(&name) { continue; }
            let q = Quat::from_array(record.rotation).normalize();
            let m = Mat4::from_rotation_translation(q, record.position.into());
            ensure!(m.is_finite(), "Docks blocker authored frame");
            *next += 1;
            let id = 0x100 + *next;
            self.ground.add_prop_collision(id, &body, m.to_cols_array(), true);
            self.entities.insert(name, vec![id]);
            self.rigid_nodes.push(id);
            self.visible.insert(name);
            self.note_game_object_birth(name);
            let (x, y, z) = q.to_euler(glam::EulerRot::XYZ);
            world.push(json!({"op":"spawn","entity":{"id":id, "name":record.name, "visible":true,
                "transform":{"translation":record.position,"rotation_degrees":[x.to_degrees(),y.to_degrees(),z.to_degrees()],
                    "scale":[1.,1.,1.]},"geometry":null}}));
        }
        Ok(())
    }

    /// Mount only the named original collision-only landing owners with
    /// verified external shape sections. No draw proxy or cross-floor
    /// links are introduced; embedded-convex bridges are separate.
    pub(super) fn mount_uc3_docks_external_bodies(&mut self, art: &str, part: &Loaded,
        spawners: &[SpawnerRecord], next: &mut u32, world: &mut Vec<Value>,
    ) -> Result<()> {
        for (record, count) in spawners.iter().filter_map(|r|
            shape_count(r).filter(|_| r.art_group.as_deref() == Some(art)).map(|n| (r, n)))
        {
            let name = sid(&record.name);
            if self.entities.contains_key(&name) { continue; }
            let rig = crate::skeleton::of_package(part)?.context("original Docks body rig")?;
            let bind = |j: usize| rig.inverse_bind.get(j)
                .map(|m| Mat4::from_cols_array(m).inverse());
            let piece = crate::collision::uc3_docks_external_geometry(part, count, &bind)?;
            let t = Vec3::from_array(record.position);
            let q = Quat::from_array(record.rotation);
            ensure!(t.is_finite() && q.is_finite() && q.length_squared() > 1.0e-8,
                "Docks external body frame");
            let q = q.normalize();
            let m = Mat4::from_rotation_translation(q, t);
            ensure!(piece.iter().flat_map(|p| &p.triangles).any(|t|
                t.pat & (crate::collision::PAT_PASS_THRU | crate::collision::PAT_WATER) == 0),
                "no solid original Docks foreground pieces");
            *next += 1;
            let id = 0x100 + *next;
            self.ground.add_art_collision(id, &piece, m.to_cols_array(), true);
            self.entities.insert(name, vec![id]);
            self.rigid_nodes.push(id);
            self.visible.insert(name);
            self.note_game_object_birth(name);
            let (x, y, z) = q.to_euler(glam::EulerRot::XYZ);
            world.push(json!({"op":"spawn","entity":{"id":id, "name":record.name, "visible":true,
                "transform":{"translation":record.position,"rotation_degrees":[x.to_degrees(),y.to_degrees(),z.to_degrees()],
                    "scale":[1.,1.,1.]},"geometry":null}}));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LiveFrame {
    owner: u32,
    generation: u64,
    entity: u32,
    translation: Vec3,
    rotation: Quat,
}

struct Floor {
    index: usize,
    local: NavMesh,
    owner_name: String,
    owner_kind: u32,
    frame: Option<LiveFrame>,
}

#[derive(Default)]
pub(super) struct DocksFloors(Vec<Floor>);

impl DocksFloors {
    pub(super) fn install(&mut self, navigation: &mut Navigation, package: &Loaded,
        spawners: &HashMap<u32, SpawnerRecord>) -> Result<()>
    {
        ensure!(self.0.is_empty(), "duplicate UC3 Docks NAV residence");
        let meshes = package.directory.items.iter().filter(|i| i.kind == "NAV_MESH_1")
            .map(|item| {
                let at = item.payload_offset as usize;
                ensure!(package.u32(at)? == NAV_MAGIC, "unverified UC3 Docks NAV layout");
                let mut mesh = NavMesh::read(package, at)?;
                // A398A4→897CB4→88F534: attach the +18 authored SID
                // to the level object. +14 is overwritten by A397B4.
                let owner = package.u32(at + 0x18)?;
                let source = if owner == 0 { None } else {
                    mesh.parent = Some(owner);
                    let source = spawners.get(&owner)
                        .filter(|s| sid(&s.name) == owner)
                        .ok_or_else(|| anyhow::anyhow!("UC3 Docks NAV parent {owner:08x} not placed"))?;
                    Some((source.name.clone(), source.process_type))
                };
                // All Docks meshes are disconnected baked components.
                // 870CE8 registers the crossing action separately.
                ensure!(mesh.links.is_empty(), "unexpected baked Docks NAV links");
                Ok((mesh, source))
            }).collect::<Result<Vec<_>>>()?;
        for (mesh, source) in meshes {
            if let Some((owner_name, owner_kind)) = source {
                // Reserve the same mesh slot, but don't let ordinary NAV
                // searches see its disconnected local triangles yet.
                let index = navigation.meshes.len();
                navigation.add(NavMesh {
                    name: mesh.name.clone(), id: mesh.id, parent: mesh.parent,
                    origin: Vec3::ZERO, polys: Vec::new(), links: Vec::new(),
                });
                self.0.push(Floor { index, local: mesh, owner_name, owner_kind, frame: None });
            } else {
                navigation.add(mesh);
            }
        }
        Ok(())
    }

    pub(super) fn refresh(stage: &mut Stage) {
        let mut this = std::mem::take(&mut stage.uc3_docks_floors);
        if this.0.is_empty() {
            stage.uc3_docks_floors = this;
            return;
        }
        let mut frames = HashMap::new();
        for floor in &mut this.0 {
            let Some(owner) = floor.local.parent else { continue };
            let frame = *frames.entry(owner).or_insert_with(|| Self::frame(stage, owner, floor));
            let Some(dst) = stage.navigation.meshes.get_mut(floor.index)
                .filter(|mesh| mesh.id == floor.local.id && mesh.parent == Some(owner))
                else { continue };
            if frame == floor.frame { continue; }
            if let Some(frame) = frame {
                let same_residence = floor.frame.is_some_and(|previous|
                    previous.generation == frame.generation && previous.entity == frame.entity);
                if !same_residence || dst.polys.len() != floor.local.polys.len() {
                    dst.polys.clone_from(&floor.local.polys);
                }
                // AC644→AC5F4→197A4, inverse DEE4C: origin and mesh
                // vertices are both rotated, then the live +50 position
                // is added. Do not rotate a previous world projection.
                dst.origin = frame.translation + frame.rotation * floor.local.origin;
                for (p, src) in dst.polys.iter_mut().zip(&floor.local.polys) {
                    p.vertices = src.vertices.map(|local| frame.rotation * local);
                }
            } else {
                dst.polys.clear();
            }
            floor.frame = frame;
        }
        stage.uc3_docks_floors = this;
    }

    fn frame(stage: &Stage, owner: u32, floor: &Floor) -> Option<LiveFrame> {
        let live = Self::root_frame(stage, owner, floor)?;
        // The host A* contains/projects in world XZ. Keep tilted surfaces
        // out of this projection. Unlike A*, the 21BCC script locator
        // consumer is a rigid frame transform and needs all axes.
        (live.rotation * Vec3::Y).abs_diff_eq(Vec3::Y, 1.0e-5).then_some(live)
    }

    fn root_frame(stage: &Stage, owner: u32, floor: &Floor) -> Option<LiveFrame> {
        let source = stage.spawners.get(&owner)?;
        if source.name != floor.owner_name || source.process_type != floor.owner_kind
            || !stage.visible.contains(&owner)
        {
            return None;
        }
        if !bridge_source(PACKAGE, source) { shape_count(source)?; }
        let &[entity] = stage.entities.get(&owner)?.as_slice() else { return None; };
        stage.ground.uc1_binding_state(entity).filter(|&(on, count)| on && count > 0)?;
        let (_, rotation, translation) = stage.ground.body_transform(entity)?.to_scale_rotation_translation();
        if !translation.is_finite() || !rotation.is_finite() || rotation.length_squared() < 1.0e-8 {
            return None;
        }
        let rotation = rotation.normalize();
        Some(LiveFrame { owner, generation: stage.binding_generation(owner),
            entity, translation, rotation })
    }
}
