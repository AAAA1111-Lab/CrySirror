// SPDX-License-Identifier: MPL-2.0
//! Ordinary single-player contact registrations, not NPC contact tickets.
//! Lives with the actual host Player, independently of any drawable or NAV
//! registration. The player body can outlive a failed resident selector.

use super::ClockSample;
use crate::{adapter::{Player, Stage, sid}, ss::World};
use crate::nav::{Navigation, ObjectFaceProbe, local_contact::ResidentContactMesh};
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MeshBinding {
    Unknown,
    Detached,
    Attached(ResidentContactMesh),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::adapter) enum PlayerShape {
    Unobserved,
    Detached,
    Circle { mesh: ResidentContactMesh, centre: Vec3, radius: f32, faction: u8 },
}

impl MeshBinding {
    fn circle(self, centre: Vec3, radius: f32, faction: u8) -> PlayerShape {
        match self {
            Self::Unknown => PlayerShape::Unobserved,
            Self::Detached => PlayerShape::Detached,
            Self::Attached(mesh) => PlayerShape::Circle { mesh, centre, radius, faction },
        }
    }
}

/// The real secondary policy is independent of the body membership.
/// EC3730+356, EDF300+496 and both original state-type tests belong to
/// the original camera/scene dispatcher. A host follow position alone
/// does not establish any of them.
#[derive(Clone, Copy)]
enum CameraAdmission {
    NotObserved,
    #[cfg(test)]
    Disabled,
    #[cfg(test)]
    Ordinary { eye: Vec3 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lifetime {
    serial: u64,
    spawner: Option<u32>,
    entity: Option<u32>,
    source_generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::adapter) enum PlayerContactCut {
    NotRegistered,
    Registered { serial: u64, primary: PlayerShape, auxiliary: PlayerShape },
}

struct Live {
    owner: Lifetime,
    current_binding: MeshBinding,
    last_epoch: Option<u64>,
    current: Option<(ClockSample, Vec3, PlayerShape, PlayerShape)>,
}

#[derive(Default)]
pub(in crate::adapter) struct PlayerContactRoster {
    last_serial: u64,
    live: Option<Live>,
}

impl PlayerContactRoster {
    pub(in crate::adapter) fn spawn(&mut self, spawner: Option<u32>, entity: Option<u32>, generation: u64) {
        self.last_serial = self.last_serial.checked_add(1).expect("player contact lifetime overflow");
        let owner = Lifetime { serial:self.last_serial, spawner, entity, source_generation:generation };
        self.live = Some(Live { owner, current_binding:MeshBinding::Detached, last_epoch:None, current:None });
    }

    pub(in crate::adapter) fn retire(&mut self) {
        self.live = None;
    }

    fn lose_observation(&mut self) {
        if let Some(live) = &mut self.live {
            live.current = None;
            live.current_binding = MeshBinding::Unknown;
        }
    }

    fn update(&mut self, owner: Lifetime, clock: ClockSample, root: Vec3,
        navigation: &Navigation, ordinary: bool, admission: CameraAdmission) -> bool {
        let Some(live) = self.live.as_mut().filter(|l| l.owner == owner) else { return false; };
        if let Some(previous) = live.last_epoch {
            if previous >= clock.epoch { return false; }
            if previous.checked_add(1) != Some(clock.epoch) {
                live.current_binding = MeshBinding::Unknown;
            }
        }
        live.last_epoch = Some(clock.epoch);
        if !ordinary || !root.is_finite() {
            // An unknown intervening update can replace the old resident.
            // Clear our knowledge, not the original actor's row lease.
            live.current_binding = MeshBinding::Unknown;
            live.current = None;
            return false;
        }
        let binding = match navigation.ordinary_player_nav_face(root) {
            ObjectFaceProbe::Hit(hit) => MeshBinding::Attached(hit.resident),
            ObjectFaceProbe::Miss => match live.current_binding {
                MeshBinding::Attached(resident)
                    if !(0..navigation.meshes.len()).any(|i| navigation.contact_resident(i) == Some(resident))
                    => MeshBinding::Unknown,
                last => last, // 57E500 is skipped on an original null result.
            },
            ObjectFaceProbe::Unsupported => MeshBinding::Unknown,
        };
        let primary = binding.circle(root, 0.3, 1);
        let auxiliary = match (binding, admission) {
            (MeshBinding::Detached, _) => PlayerShape::Detached,
            (_, CameraAdmission::NotObserved) => PlayerShape::Unobserved,
            #[cfg(test)]
            (_, CameraAdmission::Disabled) => PlayerShape::Detached,
            #[cfg(test)]
            (MeshBinding::Attached(mesh), CameraAdmission::Ordinary { eye })
                if eye.is_finite() && navigation.player_camera_identity_reference(mesh) =>
                    PlayerShape::Circle { mesh, centre:eye, radius:0.45, faction:0 },
            #[cfg(test)]
            _ => PlayerShape::Unobserved,
        };
        live.current_binding = binding;
        live.current = Some((clock, root, primary, auxiliary));
        true
    }

    fn observe(&self, clock: Option<ClockSample>, root: Option<Vec3>, valid_owner: Option<Lifetime>,
        navigation: &Navigation) -> PlayerContactCut {
        let Some(live) = &self.live else { return PlayerContactCut::NotRegistered; };
        let sample = live.current.filter(|(stamp, position, _, _)|
            Some(*stamp) == clock && Some(*position) == root && Some(live.owner) == valid_owner);
        let valid = |shape| {
            if let PlayerShape::Circle {mesh,..} = shape
                && !(0..navigation.meshes.len()).any(|i| navigation.contact_resident(i) == Some(mesh))
            { PlayerShape::Unobserved } else { shape }
        };
        let (primary, auxiliary) = sample.map_or((PlayerShape::Unobserved,PlayerShape::Unobserved),
            |(_, _, primary, auxiliary)| (valid(primary), valid(auxiliary)));
        PlayerContactCut::Registered {serial:live.owner.serial, primary, auxiliary}
    }
}

fn current_owner(stage: &Stage) -> Option<Lifetime> {
    let own = stage.player_nav_contact.live.as_ref()?.owner;
    let source = sid("player");
    (own.spawner == stage.primary_spawner && own.source_generation == stage.binding_generation(source))
        .then_some(own)
}

/// Actual post-player-pose cut, independent of NPC navigation and before
/// the Stage consumes this frame's contact evidence. Do not derive the
/// camera object's exclusion mode from the player's locomotion state.
pub(in crate::adapter) fn publish_player_contact(stage: &mut Stage, player: Option<&Player>,
    states:Option<&crate::anim_state::StateTable>, seconds:f32, local_controller: bool) {
    let Some(owner) = current_owner(stage) else { return; };
    let Some(clock) = stage.scripted_ap_clock.sample.filter(|s|s.frame==stage.now && s.seconds==seconds) else {
        // An unsampled positive movement update can have attached on
        // another resident. A paused clock itself causes no movement.
        if seconds > 0. { stage.player_nav_contact.lose_observation(); }
        return;
    };
    let Some(player) = player.filter(|p| p.entity == owner.entity) else { return; };
    let root = Vec3::from_array(player.position);
    let base = sid("player");
    let ordinary = local_controller && player.controls && player.anim.as_ref().zip(states)
        .is_some_and(|(controller, states)| controller.mode(states) == crate::player::Mode::Ground)
        && owner.spawner.is_some()
        && player.platform.is_none() && player.grip.is_none() && player.leap.is_none()
        && player.rope.is_none() && player.wall_rope.is_none() && player.pipe.is_none()
        && player.air_top.is_none() && player.fall == 0.
        && !stage.player_grappled && !stage.animations.contains_key(&base)
        && owner.spawner.is_none_or(|name| {
            stage.spawners.get(&name).is_some_and(|s|s.parent.is_none())
                && !stage.animations.contains_key(&name)
        })
        && stage.player_locator.is_some_and(|(p,_)| p==player.position);
    stage.player_nav_contact.update(owner,clock,root,&stage.navigation,ordinary,CameraAdmission::NotObserved);
}

pub(in crate::adapter) fn observe_player_contact(stage: &Stage) -> PlayerContactCut {
    stage.player_nav_contact.observe(
        stage.scripted_ap_clock.sample.filter(|s|s.frame==stage.now),
        stage.player_locator.map(|(p,_)|p.into()), current_owner(stage), &stage.navigation,
    )
}

#[cfg(all(test,feature="runtime"))]
mod tests {
    use super::*;
    use crate::{adapter::{tests::installed_archive, PACKAGE_LIMIT}, mesh::Loaded};
    use anyhow::{Context,Result};
    use crysirror_core::vfs::VfsProvider;
    use crysirror_resource::read_all;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct NativeShape { mesh:Option<u32>, centre:[f32;4], radius:f32, faction:u8, flags:u8 }
    #[derive(Deserialize)]
    struct Pair { primary:NativeShape, secondary:NativeShape }
    #[derive(Deserialize)]
    struct NativeTick { label:String, root:[f32;4], previous:Option<u32>, selected:Option<u32>,
        camera:[f32;4], enabled:Pair, disabled:Pair }
    #[derive(Deserialize)]
    struct Track { area:String, mark:String, mesh:u32, cases:Vec<NativeTick>, alternate:Pair }

    fn shape(n:&NativeShape, nav:&Navigation) -> PlayerShape {
        let Some(mesh)=n.mesh else { return PlayerShape::Detached; };
        let i=nav.meshes.iter().position(|m|m.id==mesh).unwrap();
        PlayerShape::Circle {mesh:nav.contact_resident(i).unwrap(),
            centre:Vec3::new(n.centre[0],n.centre[1],n.centre[2]),radius:n.radius,faction:n.faction}
    }

    #[test]
    #[ignore = "requires BCAS20097 player spawn, graph, and NAV assets; offline Stage modules"]
    fn installed_drake_player_occupancy_uses_owned_nav_and_independent_camera() -> Result<()> {
        let archive=installed_archive("p591-drake-nav","pak22.psarc")?;
        let dc=installed_archive("p591-anim-player","dc1.psarc")?;
        let bytes=read_all(dc.open("anim-player.bin")?.as_ref(),PACKAGE_LIMIT)?;
        let art=crate::anim_tree::Graph::new(&bytes)?;
        let table=crate::anim_state::parse_loaded(&art.dc)?;
        let tracks:Vec<Track>=serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),"/tests/data/nd-player-contact-census.json")))?;
        assert_eq!(tracks.len(),2);
        for t in tracks {
            let fg=Loaded::read(archive.open(&t.area)?.as_ref(),PACKAGE_LIMIT)?;
            let mut stage=Stage::default();
            stage.navigation.add_package(&fg,&fg.directory)?;
            let before=observe_player_contact(&stage);
            assert_eq!(before,PlayerContactCut::NotRegistered);
            let mut authored=std::collections::HashMap::new();
            for item in fg.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP") {
                for src in crate::scene::spawner_records(&fg,item.payload_offset as usize)? {
                    if t.cases.iter().any(|v| v.label==src.name) {
                        assert_eq!(src.art_group.as_deref(),Some("hero-parka"));
                        assert!(src.parent.is_none());
                        authored.insert(src.name.clone(),src.clone());
                        stage.install_spawner(src);
                    }
                }
            }
            assert_eq!(authored.len(), 2);
            let initial_player = t.cases.iter().find(|c|authored.contains_key(&c.label)).unwrap();
            let player_spawner=&authored[&initial_player.label];
            let object=sid(&player_spawner.name);
            let yaw=crate::adapter::yaw_of(player_spawner.rotation);
            let mut player = Player::continued(Some(591),player_spawner.position,yaw,
                Some(crate::player::Controller::new(&table,yaw)));
            stage.primary_spawner=Some(object);
            let generation = stage.binding_generation(sid("player"));
            stage.player_nav_contact.spawn(Some(object),player.entity,generation);
            let owner=current_owner(&stage).context("bound primary instance")?;
            assert_eq!(observe_player_contact(&stage),PlayerContactCut::Registered{
                serial:owner.serial,primary:PlayerShape::Unobserved,auxiliary:PlayerShape::Unobserved});
            let mut now=0.;
            let sample=|s:&mut Stage,p:&mut Player,now:&mut f64,root:[f32;3]| {
                *now += f64::from(0.016_f32);
                let dt=s.advance_play_time(*now,0.016,1.);
                p.position=root;
                s.player_locator=Some((root,glam::Quat::from_rotation_y(p.yaw).to_array()));
                dt
            };
            for c in &t.cases {
                let root=c.root[..3].try_into()?;
                if let Some(source)=authored.get(&c.label) { assert_eq!(root,source.position); }
                let dt=sample(&mut stage,&mut player,&mut now,root);
                let no_same_frame=observe_player_contact(&stage);
                assert_eq!(no_same_frame,PlayerContactCut::Registered{
                    serial:owner.serial,primary:PlayerShape::Unobserved,auxiliary:PlayerShape::Unobserved});
                let guest_summary=|s:&Stage|super::super::OpenSynchronousContactCut::observe(
                    s,super::super::ActorInstance {object:sid("tenzin"),generation:0},
                    (0..s.navigation.meshes.len()).find_map(|i|
                        s.navigation.contact_resident(i).filter(|m|m.mesh==t.mesh)).unwrap());
                let nav_sel=stage.navigation.ordinary_player_nav_face(root.into());
                assert_eq!(match nav_sel {
                    ObjectFaceProbe::Hit(hit)=>Some(hit.resident.mesh),
                    ObjectFaceProbe::Miss=>None,
                    ObjectFaceProbe::Unsupported=>panic!("{} {} unexpectedly unsupported", t.mark,c.label),
                },c.selected,"{} {}",t.mark,c.label);
                let actual_before=stage.player_nav_contact.live.as_ref().unwrap().current_binding;
                assert_eq!(match actual_before {
                    MeshBinding::Attached(m)=>Some(m.mesh),
                    _=>None,
                },c.previous);
                publish_player_contact(&mut stage,Some(&player),Some(&table),dt,true);
                let primary=shape(&c.enabled.primary,&stage.navigation);
                let detached=matches!(primary,PlayerShape::Detached);
                assert_eq!(observe_player_contact(&stage),PlayerContactCut::Registered{
                    serial:owner.serial,primary,
                    auxiliary:if detached {PlayerShape::Detached} else {PlayerShape::Unobserved},
                },"{} {}",t.mark,c.label);
                assert_eq!(guest_summary(&stage).player_contact,observe_player_contact(&stage));
                assert_eq!(guest_summary(&stage).mixed_pool,super::super::LiveFieldPublication::Unavailable);
                assert_eq!(c.enabled.primary.flags,0xd0);
                assert_eq!(c.enabled.secondary.flags,0xc8);
                // A controlled actual original camera-provider result is
                // distinct from claiming the real Stage publishes its gates.
                for (cap,native) in [
                    (CameraAdmission::Disabled,&c.disabled),
                    (CameraAdmission::Ordinary{eye:Vec3::new(c.camera[0],c.camera[1],c.camera[2])},&c.enabled),
                ] {
                    let _=sample(&mut stage,&mut player,&mut now,root);
                    let clock=stage.scripted_ap_clock.sample.unwrap();
                    assert!(!stage.player_nav_contact.update(Lifetime{serial:owner.serial+1,..owner},
                        clock,root.into(),&stage.navigation,true,cap));
                    assert!(stage.player_nav_contact.update(owner,clock,root.into(),&stage.navigation,true,cap));
                    assert_eq!(observe_player_contact(&stage),PlayerContactCut::Registered{serial:owner.serial,
                        primary:shape(&native.primary,&stage.navigation),
                        auxiliary:shape(&native.secondary,&stage.navigation)});
                    assert!(!stage.player_nav_contact.update(owner,clock,root.into(),&stage.navigation,true,cap),
                        "the same provider frame is not another root update");
                }
            }
            assert_ne!(t.alternate.secondary.flags,0xc8,"alternate native state family is explicitly outside scope");
            let root=player.position;
            let dt=sample(&mut stage,&mut player,&mut now,root);
            player.entity=Some(592);
            publish_player_contact(&mut stage,Some(&player),Some(&table),dt,true);
            assert_eq!(observe_player_contact(&stage),PlayerContactCut::Registered{
                serial:owner.serial,primary:PlayerShape::Unobserved,auxiliary:PlayerShape::Unobserved});
            player.entity=Some(591);
            let dt=sample(&mut stage,&mut player,&mut now,root);
            publish_player_contact(&mut stage,Some(&player),Some(&table),dt,true);
            stage.player_locator=Some(([root[0]+0.1,root[1],root[2]],[0.,0.,0.,1.]));
            assert_eq!(observe_player_contact(&stage),PlayerContactCut::Registered{
                serial:owner.serial,primary:PlayerShape::Unobserved,auxiliary:PlayerShape::Unobserved},
                "a later root write cannot borrow the earlier physics pose");
            World::reset_primary_actor(&mut stage);
            assert_eq!(observe_player_contact(&stage),PlayerContactCut::NotRegistered);
            stage.primary_spawner=Some(object);
            stage.player_nav_contact.spawn(Some(object),player.entity,stage.binding_generation(sid("player")));
            let new=current_owner(&stage).unwrap();
            assert_ne!(new,owner);
            assert!(new.serial > owner.serial);
            let spawn=player_spawner.position;
            let dt=sample(&mut stage,&mut player,&mut now,spawn);
            let current=stage.scripted_ap_clock.sample.unwrap();
            assert!(!stage.player_nav_contact.update(owner,current,spawn.into(),&stage.navigation,true,CameraAdmission::Disabled));
            publish_player_contact(&mut stage,Some(&player),Some(&table),dt,true);
            assert_eq!(observe_player_contact(&stage),PlayerContactCut::Registered{
                serial:new.serial,primary:shape(&initial_player.enabled.primary,&stage.navigation),
                auxiliary:PlayerShape::Unobserved},
                "same numeric spawner selects for its new process; no earlier auxiliary shape may be reused");
            stage.player_nav_contact.lose_observation();
            let outside=t.cases[0].root[..3].try_into()?;
            let dt=sample(&mut stage,&mut player,&mut now,outside);
            publish_player_contact(&mut stage,Some(&player),Some(&table),dt,true);
            assert_eq!(observe_player_contact(&stage),PlayerContactCut::Registered{
                serial:new.serial,primary:PlayerShape::Unobserved,auxiliary:PlayerShape::Unobserved},
                "a fresh miss after an unobserved active interval is not a known detached result");
        }
        Ok(())
    }
}
