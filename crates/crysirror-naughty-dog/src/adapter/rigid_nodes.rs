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

/// Physical members of the two original Pub office blocker groups:
/// BCAS25009 ss-london +13C34 and +1B680. The latter's four separate
/// nav blockers do not participate in this geometry path.
pub(super) fn london_blocker(origin: &str, s: &SpawnerRecord) -> bool {
    // Actor loads carry the logical manifest ID. package_path resolves
    // it to the numbered physical archive entry before scene decoding.
    origin == "ldn-pub-office-ingame" && s.process_type == sid("NdSimpleObject")
        && s.flags & NO_AUTO_BIRTH != 0 && s.parent.is_none()
        && matches!((s.name.as_str(), s.art_group.as_deref()),
            ("invisible-collision-18"|"invisible-collision-19"|"invisible-collision-20"
                |"invisible-collision-24"|"invisible-collision-25"|"invisible-collision-26"|"invisible-collision-27"
                |"invisible-collision-63"|"invisible-collision-64"|"invisible-collision-65",Some("invisible-blocker-o3x3x2"))
            | ("invisible-collision-21",Some("low-1x1x2")))
}

#[derive(Clone, Copy)]
pub(super) struct LondonBlocker {
    pub(super) entity: u32,
    pub(super) live: bool,
}

impl Stage {
    pub(super) fn mount_london_blockers(
        &mut self, origin: &str, part: &Loaded, spawners: &[SpawnerRecord],
        next: &mut u32, world: &mut Vec<Value>,
    ) -> Result<()> {
        let rig = crate::skeleton::of_package(part)?;
        let bind = |j: usize| rig.as_ref().and_then(|r| r.inverse_bind.get(j))
            .map(|m| Mat4::from_cols_array(m).inverse());
        let body = PropCollision::read_uc3_london_blocker(part, &bind)?;
        for s in spawners.iter().filter(|s| london_blocker(origin, s)) {
            let name = sid(&s.name);
            if self.uc3_london_blockers.contains_key(&name) { continue; }
            let q = Quat::from_array(s.rotation).normalize();
            let m = Mat4::from_rotation_translation(q, Vec3::from_array(s.position));
            anyhow::ensure!(m.is_finite(), "London blocker world frame");
            *next += 1;
            let id = 0x100 + *next;
            self.ground.add_prop_collision(id, &body, m.to_cols_array(), false);
            self.entities.entry(name).or_default().push(id);
            self.rigid_nodes.push(id);
            self.uc3_london_blockers.insert(name, LondonBlocker {entity:id, live:false});
            // Both original groups spawn explicitly and then hide draws
            // in the same Begin track (+20004/+2001C or +20A24/+20A3C).
            world.push(json!({"op":"spawn","entity":{
                "id":id,"name":s.name,"visible":false,
                "transform":{"translation":s.position,"scale":[1.,1.,1.]},
                "geometry":null
            }}));
        }
        Ok(())
    }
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
        if !spawners.iter().any(scripted_root) || !crate::collision::single_foreground(loaded) {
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
                let native_body = self.uc3_london_blockers.get(name).filter(|b| b.entity == *id);
                self.ground.enable_body(*id, native_body.map_or(on, |b| b.live));
                self.ground.enable_features(*id, features);
            }
        }
        self.object_navigation.refresh_shapes(&self.ground, &self.navigation, self.now);
    }
}

#[cfg(all(test, feature = "runtime"))]
mod tests {
    use super::super::{PACKAGE_LIMIT, World, tests::installed_archive};
    use super::*;
    use anyhow::Context;
    use crysirror_core::vfs::VfsProvider;

    #[test]
    #[ignore = "requires installed BCAS25009 Pub scripts, area and actor packs"]
    fn installed_uc3_london_invisible_blockers_outlive_render_visibility_until_stock_kill() -> Result<()> {
        use super::super::tests::installed_archive_at;
        use crate::game::{Game,ModuleSource};
        let base = std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
        let levels = installed_archive_at(&base,"london-stock-blockers-level","pak23.psarc")?;
        let actors = installed_archive_at(&base,"london-stock-blockers-actor","actor33.psarc")?;
        let modules = installed_archive_at(&base,"london-stock-blockers-bin","bin.psarc")?;
        let origin = "ldn-pub-office-ingame";
        let pak=super::super::package_path(&levels,origin).context("logical office package resolver")?;
        assert_eq!(pak,"ldn-pub-office-ingame12.pak");
        let loaded = Loaded::read(levels.open(&pak)?.as_ref(), PACKAGE_LIMIT)?;
        let mut wanted = Vec::new();
        for group in loaded.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP") {
            wanted.extend(crate::scene::spawner_records(&loaded, group.payload_offset as usize)?
                .into_iter().filter(|s|london_blocker(origin,s)
                    && matches!(s.name.as_str(),"invisible-collision-18"|"invisible-collision-19"
                        |"invisible-collision-20"|"invisible-collision-21")));
        }
        wanted.sort_by_key(|s|s.name.clone());
        let names=wanted.iter().map(|s|sid(&s.name)).collect::<Vec<_>>();
        assert_eq!(names,[0xd51c38bd,0xd1dd250a,0x81ff8ad6,0x853e9761]);
        assert!(wanted.iter().all(|s|!london_blocker("ldn-pub-ingame",s) && !london_blocker(&pak,s)));
        let mut stage=Stage::default();
        let mut game=Game::boot(&modules,&mut stage)?;
        game.load(&modules,&mut stage,"script-user-funcs")?;
        let module_name=sid("ss-london");
        let script=ModuleSource::read(&modules,"ss-london")?;
        let dc=game.rt.dc.load(module_name,&script)?.base;
        let mut next=20;
        let mut world=Vec::new();
        for s in &wanted {
            let art=s.art_group.as_deref().context("original blocker art")?;
            let part=Loaded::read(actors.open(&format!("{art}.pak"))?.as_ref(), PACKAGE_LIMIT)?;
            stage.spawners.insert(sid(&s.name),s.clone());
            stage.mount_london_blockers(origin,&part,std::slice::from_ref(s),&mut next,&mut world)?;
        }
        let bodies=names.iter().map(|n|stage.uc3_london_blockers[n].entity).collect::<Vec<_>>();
        assert_eq!(world.len(),4);
        assert!(world.iter().all(|w|w["entity"]["geometry"].is_null() && w["entity"]["visible"]==false));
        stage.ground.prepare();
        let truth=|s: &Stage, active: bool| {
            for (&name,&body) in names.iter().zip(&bodies) {
                assert_eq!(s.ground.uc1_binding_state(body),Some((active,12)));
                assert_eq!(s.object_spawned(name),active);
            }
        };
        let single=bodies[0];
        let [a,b,c]=stage.ground.uc1_test_body_triangle(single,0).context("original cooker triangle")?.map(Vec3::from);
        let m=(a+b+c)/3.; let n=(b-a).cross(c-a).normalize();
        let probe=|s:&Stage|s.ground.raycast_owned((m+n*0.2).to_array(),(m-n*0.2).to_array());
        truth(&stage,false); assert!(probe(&stage).is_none());
        game.rt.run_lambda(&mut stage,dc+0x20004,&[])?; // actual group spawn
        game.rt.run_lambda(&mut stage,dc+0x2001c,&[])?; // actual render hide
        stage.sync_prop_activity();
        assert!(names.iter().all(|id|!stage.visible.contains(id)));
        truth(&stage,true);
        let (id,hit)=probe(&stage).context("invisible native body remains queryable")?;
        assert!(id.is_some_and(|id|bodies.contains(&id)) && hit.t.is_finite());
        game.rt.run_lambda(&mut stage,dc+0x2019c,&[])?; // actual guarded group kill
        stage.sync_prop_activity();
        truth(&stage,false); assert!(probe(&stage).is_none());
        assert!(World::spawn(&mut stage,names[0]));
        assert!(stage.object_spawned(names[0]));
        assert!(names[1..].iter().all(|n|!stage.object_spawned(*n)));
        Ok(())
    }

    #[test]
    #[ignore = "requires installed BCAS25009 dual-thug foyer and actor packages"]
    fn installed_uc3_london_dual_thug_blockers_are_physical_not_nav_templates() -> Result<()> {
        use super::super::tests::installed_archive_at;
        use crate::game::{Game,ModuleSource};
        let base=std::path::PathBuf::from(std::env::var("ND_UC3_MAIN")?);
        let levels=installed_archive_at(&base,"london-dual-blockers-level","pak23.psarc")?;
        let actors=installed_archive_at(&base,"london-dual-blockers-actor","actor33.psarc")?;
        let modules=installed_archive_at(&base,"london-dual-blockers-bin","bin.psarc")?;
        let origin="ldn-pub-office-ingame";
        let pak=super::super::package_path(&levels,origin).context("logical dual fight office")?;
        let loaded=Loaded::read(levels.open(&pak)?.as_ref(),PACKAGE_LIMIT)?;
        let mut stage=Stage::default();
        let mut game=Game::boot(&modules,&mut stage)?;
        let script=ModuleSource::read(&modules,"ss-london")?;
        let dc=game.rt.dc.load(sid("ss-london"),&script)?.base;
        let group=sid("invisible-collision-group-2b");
        let count=game.rt.call_for_test(&mut stage,"group-count",&[group])?;
        assert_eq!(count,11);
        let names=(0..count).map(|i|game.rt.call_for_test(&mut stage,"group-at",&[group,i])).collect::<Result<Vec<_>>>()?;
        assert_eq!(names[..7],[0x92fbfc0a,0x963ae1bd,0x9b79c764,0x9fb8dad3,0xc9988da6,0xd7dfdda3,0xd31ec014]);
        assert_eq!(names[7..],[0x36f98d24,0x3bbaabfd,0x3f7bb64a,0x213ce64f]);
        let mut selected=Vec::new();
        for row in loaded.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP") {
            for sp in crate::scene::spawner_records(&loaded,row.payload_offset as usize)? {
                let name=sid(&sp.name);
                if !names.contains(&name) {continue;}
                assert_eq!(london_blocker(origin,&sp),names[..7].contains(&name));
                stage.spawners.insert(name,sp.clone());
                selected.push(sp);
            }
        }
        assert_eq!(selected.len(),11);
        let art=Loaded::read(actors.open("invisible-blocker-o3x3x2.pak")?.as_ref(),PACKAGE_LIMIT)?;
        let mut next=20;
        stage.mount_london_blockers(origin,&art,&selected,&mut next,&mut Vec::new())?;
        stage.ground.prepare();
        let bodies=names[..7].iter().map(|n|stage.uc3_london_blockers[n].entity).collect::<Vec<_>>();
        assert_eq!(stage.uc3_london_blockers.len(),7);
        assert!(bodies.iter().all(|&body|stage.ground.uc1_binding_state(body)==Some((false,12))));
        game.rt.run_lambda(&mut stage,dc+0x20a24,&[])?; // original spawn group
        game.rt.run_lambda(&mut stage,dc+0x20a3c,&[])?; // original hide group
        stage.sync_prop_activity();
        assert!(names[..7].iter().all(|&id|stage.object_spawned(id) && !stage.visible.contains(&id)));
        assert!(names[7..].iter().all(|id|!stage.uc3_london_blockers.contains_key(id)));
        assert!(bodies.iter().all(|&body|stage.ground.uc1_binding_state(body)==Some((true,12))));
        Ok(())
    }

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
        assert!(crate::collision::single_foreground(&loaded));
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
