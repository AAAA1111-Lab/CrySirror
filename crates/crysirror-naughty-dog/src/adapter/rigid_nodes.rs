// SPDX-License-Identifier: MPL-2.0
//! A scripted SimpleActor can own foreground physics with no draw calls.
//! BCAS20097 47928 → 2EE5C0 registers the part's collision independently;
//! 160F58 → F8568 → 399608 resolves that part before 397C30 creates it.
//! Only unambiguous, explicit, fixed root props are handled here.

use super::{NO_AUTO_BIRTH, SpawnerRecord, Stage, sid};
use crate::{ground::PropCollision, mesh::Loaded};
use anyhow::Result;
use glam::{Mat4, Quat, Vec3};
use serde_json::{Value, json};

fn scripted_root(s: &SpawnerRecord) -> bool {
    s.process_type == sid("SimpleActor")
        && s.flags & NO_AUTO_BIRTH != 0
        && s.parent.is_none()
        && !s.name.is_empty()
}

// In an art package, directory offsets address payloads. The part's +28
// and +30 refer to the 32-byte *headers*, not to independently selected
// render/physics meshes. Do not pool shapes from other art parts.
fn single_foreground(p: &Loaded) -> bool {
    let one = |kind: &str| {
        let mut items = p.directory.items.iter().filter(|i| i.kind == kind);
        let offset = items.next()?.payload_offset as usize;
        items.next().is_none().then_some(offset)
    };
    let Some(group) = one("ARTGROUP_DATA") else {
        return false;
    };
    let owns = |field, kind| {
        p.ptr(group + field).is_ok_and(|header| {
            header
                .checked_add(32)
                .is_some_and(|offset| one(kind) == Some(offset))
        })
    };
    owns(0x28, "FOREGROUND_SECTION") && owns(0x30, "COLLISION_DATA_FOREGROUND")
}

impl Stage {
    /// Called only in a task, after determining there are no render triangles.
    pub(super) fn load_rigid_nodes(
        &mut self,
        art: &str,
        loaded: &Loaded,
        spawners: &[SpawnerRecord],
        next: &mut u32,
        world: &mut Vec<Value>,
    ) -> Result<()> {
        if !spawners.iter().any(scripted_root) || !single_foreground(loaded) {
            return Ok(());
        }
        let rig = crate::skeleton::of_package(loaded)?;
        let bind = |j: usize| {
            rig.as_ref()
                .and_then(|r| r.inverse_bind.get(j))
                .map(|m| Mat4::from_cols_array(m).inverse())
        };
        let body = PropCollision::read(loaded, &bind)?;
        if body.objects.is_empty()
            || body.objects.iter().any(|o| {
                o.motion_type != Some(6)
                    || o.joint.is_some_and(|j| j != 0)
                    || o.triangles.is_empty()
                    || !o.features.edges.is_empty()
            })
        {
            return Ok(());
        }
        for record in spawners.iter().filter(|r| scripted_root(r)) {
            let name = sid(&record.name);
            let q = Quat::from_array(record.rotation).normalize();
            let m = Mat4::from_rotation_translation(q, Vec3::from_array(record.position));
            *next += 1;
            let id = 0x100 + *next;
            self.ground
                .add_prop_collision(id, &body, m.to_cols_array(), false);
            self.entities.entry(name).or_default().push(id);
            self.rigid_nodes.push(id);
            // A transform-only node participates in ordinary spawn/kill and
            // level teardown without uploading or releasing a dummy model.
            let (x, y, z) = q.to_euler(glam::EulerRot::XYZ);
            world.push(json!({"op":"spawn","entity":{
                "id":id,"name":format!("{art}:{}",record.name),"visible":false,
                "transform":{"translation":record.position,"rotation_degrees":[x.to_degrees(),y.to_degrees(),z.to_degrees()],"scale":[1.,1.,1.]},
                "geometry":null
            }}));
        }
        Ok(())
    }

    pub(super) fn sync_prop_activity(&mut self) {
        for (name, ids) in &self.entities {
            let on = self.visible.contains(name) && !self.inert.contains(name);
            let features = !self.featureless.contains(name);
            for id in ids {
                self.ground.enable_body(*id, on);
                self.ground.enable_features(*id, features);
            }
        }
    }
}

#[cfg(all(test, feature = "runtime"))]
mod tests {
    use super::super::{PACKAGE_LIMIT, World, tests::installed_archive};
    use super::*;
    use anyhow::Context;
    use crysirror_core::vfs::VfsProvider;

    #[test]
    #[ignore = "requires installed Uncharted 2 disc"]
    fn installed_museum_rigid_node_obeys_spawn_and_kill() -> Result<()> {
        let levels = installed_archive("museum-rigid-level", "pak22.psarc")?;
        let actors = installed_archive("museum-rigid-art", "actor27.psarc")?;
        let level = Loaded::read(
            levels.open("museum-sewer-storage-ingame10.pak")?.as_ref(),
            PACKAGE_LIMIT,
        )?;
        let mut records = vec![];
        for item in level
            .directory
            .items
            .iter()
            .filter(|i| i.kind == "SPAWNER_GROUP")
        {
            records.extend(crate::scene::spawner_records(
                &level,
                item.payload_offset as usize,
            )?);
        }
        let s = records
            .into_iter()
            .find(|s| s.name == "mus-steam-blocker-1")
            .context("storage blocker")?;
        let name = sid(&s.name);
        assert_eq!(name, 0x1204535c);
        assert_eq!(s.process_type, 0x516a073b);
        assert!(scripted_root(&s));
        let art = s.art_group.as_deref().context("blocker art")?;
        assert_eq!(art, "mus-steam-blocker");
        let loaded = Loaded::read(actors.open(&format!("{art}.pak"))?.as_ref(), PACKAGE_LIMIT)?;
        assert!(single_foreground(&loaded));
        let meshes = crate::scene::meshes_of(&loaded, &loaded.directory)?;
        assert!(
            meshes
                .iter()
                .all(|m| m.fragments.iter().all(|f| f.triangles.is_empty()))
        );
        let mut stage = Stage::default();
        stage.spawners.insert(name, s.clone());
        let mut world = vec![];
        let mut next = 22;
        let mut other = s.clone();
        other.flags &= !NO_AUTO_BIRTH;
        stage.load_rigid_nodes(art, &loaded, &[other], &mut next, &mut world)?;
        assert!(world.is_empty() && next == 22);
        stage.load_rigid_nodes(
            art,
            &loaded,
            std::slice::from_ref(&s),
            &mut next,
            &mut world,
        )?;
        assert_eq!(stage.rigid_nodes, [0x100 + 23]);
        let id = stage.rigid_nodes[0];
        assert_eq!(world.len(), 1);
        assert_eq!(world[0]["entity"]["id"], id);
        assert_eq!(world[0]["entity"]["visible"], false);
        assert!(world[0]["entity"]["geometry"].is_null());
        stage.ground.prepare();
        let ray = |st: &Stage| {
            st.ground.raycast_owned(
                [-147.72578, 12.834132, 98.91436],
                [-149.30559, 12.834132, 98.91436],
            )
        };
        assert!(ray(&stage).is_none());
        assert!(World::spawn(&mut stage, name));
        stage.sync_prop_activity();
        let (owner, hit) = ray(&stage).context("spawn must activate the authored shape")?;
        assert_eq!(owner, Some(id));
        assert_eq!(hit.pat, 0x08010001);
        // The spawn is at -148.721603..., not the -148.72 printed
        // in the level summary. Compare with the native +X face.
        assert_eq!(s.position[0].to_bits(), 0xc314_b8bb);
        let face_x = s.position[0] + 0.79422396;
        let hit_x = -147.72578 + (-149.30559 + 147.72578) * hit.t;
        assert!((hit_x - face_x).abs() < 3e-5, "{hit_x} != {face_x}");
        assert!(hit.normal[0] > 0.9999);
        assert!(World::kill(&mut stage, name));
        stage.sync_prop_activity();
        assert!(ray(&stage).is_none());
        assert_eq!(stage.ops[0]["visible"], true);
        assert_eq!(stage.ops[1]["visible"], false);
        Ok(())
    }
}
