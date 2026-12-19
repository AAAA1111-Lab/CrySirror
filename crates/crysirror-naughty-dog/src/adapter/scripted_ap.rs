// SPDX-License-Identifier: MPL-2.0
//! Resident scripted action-pack objects. Registration is neither an NPC
//! reservation nor a graph activation: in BCAS20097, 195298 -> 19BDE0
//! constructs the spawner+72 object before 192000 -> 193A90 makes it
//! visible to the navigation reader. Only the package lifetime and
//! authored clip payload belong here.
use crate::{dc::sid, nav::local_contact::ResidentContactMesh, scene::SpawnerRecord, ss::Property};
use std::collections::{HashMap, HashSet};
use anyhow::Result;
use crysirror_core::vfs::VfsProvider;
use glam::{Quat, Vec3};

mod ordinary_support;
pub(super) use ordinary_support::{OrdinarySupportBatch, read_previous_support};
mod player_contact;
pub(super) use player_contact::{PlayerContactRoster, publish_player_contact};

/// Opaque local equivalent of the manager's slot+generation (193300).
/// The logical spawner name is not a valid instance identity on reload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Handle {
    name: u32,
    generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Definition {
    pub mode: u32,
    pub entry: u32,
    pub hold: u32,
    pub exit: u32,
    approach: Option<crate::npc::Motion>,
}

impl Definition {
    fn from_spawner(spawner: &SpawnerRecord) -> Option<Self> {
        // 7EA50 -> 7E80C reads the schema value, not process type or a
        // render entity. Strings are interned into the same SID domain.
        let field = |id, fallback| {
            match spawner.properties.iter().find(|(k, _)| *k == id) {
                Some((_, Property::Sid(sid))) => *sid,
                Some((_, Property::Str(name))) => sid(name),
                _ => fallback,
            }
        };
        if field(sid("action-pack"), 0) != sid("ScriptedActionPack") {
            return None;
        }
        // 195504/19551C reject an explicitly empty mode; 19BDE0
        // supplies the default 0xE6825BFC for an absent property.
        let mode = field(sid("type"), 0xe682_5bfc);
        (mode != 0).then(|| Self {
            mode,
            entry: field(0x88aa_5c45, 0),
            hold: field(0x505a_0e5f, 0),
            exit: field(0xd3e9_84ec, 0),
            // 19B8B0/19B3A8: +232 controls the AP navigation approach.
            // Only the installed sprint cases are connected here.
            approach: (field(0x666c_8bfa, 0) == sid("sprint")).then_some(crate::npc::Motion::Sprint),
        })
    }
}

#[derive(Default)]
pub(super) struct Registry {
    last_generation: u64,
    resident: HashMap<u32, (Handle, Definition)>,
    placements: HashMap<Handle, Placement>,
    entry_reference: HashMap<Handle, EntryReference>,
}

impl Registry {
    /// Called when the stage installs a resident spawner, never for a
    /// mere locator lookup or when a convenience NPC spawn is requested.
    pub(super) fn replace(&mut self, name: u32, spawner: &SpawnerRecord) {
        if let Some(old) = self.current(name) {
            self.retire(old);
        }
        if let Some(definition) = Definition::from_spawner(spawner) {
            self.last_generation += 1;
            let handle = Handle { name, generation: self.last_generation };
            self.resident.insert(name, (handle, definition));
        }
    }

    pub(super) fn current(&self, name: u32) -> Option<Handle> {
        self.resident.get(&name).map(|(handle, _)| *handle)
    }

    pub(super) fn resolve(&self, handle: Handle) -> Option<&Definition> {
        let (resident, data) = self.resident.get(&handle.name)?;
        (*resident == handle).then_some(data)
    }

    fn retire(&mut self, handle: Handle) {
        self.placements.remove(&handle);
        self.entry_reference.remove(&handle);
        if self.resolve(handle).is_some() {
            self.resident.remove(&handle.name);
        }
    }

    pub(super) fn clear(&mut self) {
        // A surviving handle may never bind to the next stage epoch.
        self.placements.clear();
        self.entry_reference.clear();
        self.resident.clear();
    }
}

/// Static wait placement, not occupancy or an actor animation receipt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placement {
    pub clip: u32,
    /// Original 19BB20 query point before projection.
    pub requested: Vec3,
    pub floor: Vec3,
    pub polygon: (u32, usize),
}

impl Definition {
    fn static_wait_clip(self) -> Option<u32> {
        let clip = if self.entry != 0 { self.entry } else { self.hold };
        (self.mode == sid("wait") && clip != 0).then_some(clip)
    }
}

struct EntryReference {
    origin: Vec3,
    rotation: Quat,
    samples: Vec<(Vec3, Quat)>,
    align: Vec<(Vec3, Quat)>,
}

impl Registry {
    /// Prepare the proven static interior branch of 19B990. The registered
    /// instance and the currently resident navigation require independent
    /// evidence. Keep unimplemented boundary sweeps outside this branch.
    #[cfg(test)]
    pub(super) fn prepare(
        &mut self,
        handle: Handle,
        spawner: &SpawnerRecord,
        nav: &crate::nav::Navigation,
        assets: &crate::mesh::Loaded,
        rig: &crate::skeleton::Skeleton,
    ) -> Result<bool> {
        self.placements.remove(&handle);
        self.entry_reference.remove(&handle);
        let Some(clip) = self.resolve(handle).and_then(|d| d.static_wait_clip()) else {
            return Ok(false);
        };
        let Some((_, at)) = crate::anim::items(assets).find(|(name, _)| sid(name) == clip) else {
            return Ok(false);
        };
        self.prepare_selected(handle, spawner, nav, assets, at, rig)
    }

    fn prepare_selected(
        &mut self, handle: Handle, spawner: &SpawnerRecord, nav: &crate::nav::Navigation,
        assets: &crate::mesh::Loaded, at: usize, rig: &crate::skeleton::Skeleton,
    ) -> Result<bool> {
        let Some(clip) = self.resolve(handle).and_then(|d| d.static_wait_clip()) else { return Ok(false); };
        if sid(&spawner.name) != handle.name || spawner.parent.is_some()
            || !crate::anim::controller_clip_binds(assets, at, rig)? {
            return Ok(false);
        }
        let Some(samples) = crate::anim::raw_transforms(assets, at, sid("apReference")) else { return Ok(false); };
        let Some(&(reference, orientation, scale)) = samples.first() else { return Ok(false); };
        if !reference.is_finite() || !orientation.is_normalized()
            || !scale.abs_diff_eq(Vec3::ONE, 1e-5)
        {
            return Ok(false);
        }
        let rotation = Quat::from_array(spawner.rotation);
        if !rotation.is_normalized() {
            return Ok(false);
        }
        // 19BA3C -> 2EBBE4 reads only phase-zero apReference. 1D928
        // inverts it, then 191C80 transforms its translation to world.
        // In particular, non-identity Align on the fallback loop does
        // not participate in the entry query.
        let requested = Vec3::from_array(spawner.position) - rotation * (orientation.conjugate() * reference);
        let unique_face = |point| {
            let mut candidates = nav.meshes.iter().enumerate()
                .filter_map(|(m, mesh)| mesh.find(point).map(|p| (m, p)));
            let first = candidates.next()?;
            candidates.next().is_none().then_some(first)
        };
        let Some((m, p)) = unique_face(requested) else { return Ok(false); };
        let mesh = &nav.meshes[m];
        let polygon = &mesh.polys[p];
        if mesh.parent.is_some() || polygon.flags != 0 {
            return Ok(false);
        }
        // 2B8F9C -> 2B8494 projects an interior point onto the
        // shorter 3-D diagonal's half-quad (ties use 0--2).
        // The ordinary host floor helper always fans from vertex 0.
        let local = requested - mesh.origin;
        let [v0, v1, v2, v3] = polygon.vertices;
        let faces: &[[Vec3; 3]] = match polygon.count {
            3 => &[[v0, v1, v2]],
            4 if v0.distance_squared(v2) > v1.distance_squared(v3) => &[[v0, v1, v3], [v1, v2, v3]],
            4 => &[[v0, v1, v2], [v0, v2, v3]],
            _ => return Ok(false),
        };
        let Some(height) = faces.iter().find_map(|[a, b, c]| {
            let (u, v, q) = (*b - *a, *c - *a, local - *a);
            let det = u.x * v.z - u.z * v.x;
            if det.abs() < 1e-8 { return None; }
            let i = (q.x * v.z - q.z * v.x) / det;
            let k = (u.x * q.z - u.z * q.x) / det;
            (i >= -1e-5 && k >= -1e-5 && i + k <= 1.00001)
                .then_some(mesh.origin.y + a.y + i * u.y + k * v.y)
        }) else { return Ok(false); };
        let floor = Vec3::new(requested.x, height, requested.z);
        // 2BB9B0/2BB9D0 bound signed upstep by query +16 (0.1m).
        // Keep only the near vertical interval inside this interior
        // implementation; broadphase/taller mesh arbitration is not ported.
        if !(-1. ..=0.1).contains(&(floor.y - requested.y)) {
            return Ok(false);
        }
        let x = rotation * Vec3::X;
        let Some(lateral) = Vec3::new(x.x, 0., x.z).try_normalize() else {
            return Ok(false);
        };
        // Both original 2BBBB0 queries keep the same start polygon
        // for these interior fixtures; a changing face is not proven.
        if [-0.25, 0.25].iter().any(|d| unique_face(floor + lateral * *d) != Some((m, p))) {
            return Ok(false);
        }
        self.placements.insert(handle, Placement { clip, requested, floor, polygon: (mesh.id, p) });
        // Phase-zero lookup alone suffices for Nav placement, not entry
        // motion. Retain only the proven unit-scale original channel for
        // this exact resident generation, before its PAK leaves scope.
        let valid = |(p,q,s): &(Vec3, Quat, Vec3)| p.is_finite() && q.is_normalized() && s.abs_diff_eq(Vec3::ONE, 1e-5);
        if samples.len() > 1 && samples.iter().all(valid)
            && let Some(align) = crate::anim::raw_transforms(assets, at, sid("align"))
            && align.len() == samples.len() && align.iter().all(valid)
        {
            self.entry_reference.insert(handle, EntryReference { origin: spawner.position.into(), rotation,
                samples: samples.into_iter().map(|(p,q,_)| (p,q)).collect(),
                align: align.into_iter().map(|(p,q,_)| (p,q)).collect() });
        }
        Ok(true)
    }

    pub(super) fn placement(&self, handle: Handle) -> Option<Placement> {
        self.resolve(handle)?;
        self.placements.get(&handle).copied()
    }

}

/// This task's body-animation libraries are not the session-wide rig
/// cache. Only a currently bound AP can consume an overlay; ordinary
/// actors and later task generations keep their original library.
#[derive(Default)]
pub(super) struct RuntimeBanks {
    scene_packages: HashSet<String>,
    ready: HashMap<String, PreparedRig>,
    // Replacements may still be referenced by a submitted host frame.
    assets: Vec<crysirror_core::path::VfsPath>,
}
struct PreparedRig {
    requests: Vec<Handle>,
    sources: Vec<String>,
    considered: Vec<Handle>,
    nav_instances: Vec<ResidentContactMesh>,
    clips: HashMap<u32, crate::player::ClipInfo>,
    source: String,
}

impl RuntimeBanks {
    pub(super) fn note_package(&mut self, package: &str) {
        self.scene_packages.insert(package.to_owned());
    }

    pub(super) fn reset(&mut self) -> Vec<crysirror_core::path::VfsPath> {
        self.scene_packages.clear();
        self.ready.clear();
        std::mem::take(&mut self.assets)
    }

    fn owns_request(&self, npc: &super::Npc, ap: Handle, mesh: ResidentContactMesh) -> bool {
        self.ready.get(&npc.rig).is_some_and(|ready|
            ready.requests.contains(&ap) && ready.nav_instances.contains(&mesh))
    }

    pub(super) fn presentation<'a>(
        &'a self, stage: &super::Stage, npc: &super::Npc,
    ) -> Option<(&'a HashMap<u32, crate::player::ClipInfo>, &'a String)> {
        let watch = stage.scripted_ap_poses.get(&npc.name)?;
        let ready = self.ready.get(&npc.rig)?;
        let actor = active_rescuer(stage, npc)?;
        (watch.entry.as_ref()?.drawable == npc.entity && ready.requests.contains(&watch.ticket.ap)
            && stage.scripted_ap_routes.live(&stage.scripted_aps, actor, watch.ticket)
            && residence_for_ap(stage, watch.ticket.ap).is_some_and(|res| ready.nav_instances.contains(&res.mesh)))
            .then_some((&ready.clips, &ready.source))
    }
}

fn resident_packages<'a>(
    levels: impl IntoIterator<Item = &'a crate::Level>, installed: &HashSet<String>,
) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for level in levels {
        // At the load-drained hook all this level's actual packages must
        // have finished decode. A planned/missing level is not residency.
        if level.packages.is_empty() || !level.packages.iter().all(|p| installed.contains(p)) {
            continue;
        }
        for name in level.actors.iter().filter(|a| a.starts_with("anim-")) {
            let path = format!("{name}.pak");
            if !result.contains(&path) { result.push(path); }
        }
    }
    result
}

#[derive(Clone, Copy)]
struct BoundAnim<'a> {
    pak: &'a crate::mesh::Loaded,
    name: &'a str,
    at: usize,
}

/// 2EAC18 -> 2E95C8. Different banks are not candidates. Original
/// 2E967C returns empty when the selected resident row has the wrong
/// hierarchy; it does not retry an older provider in the same bank.
/// Only a unique successful bank row is supported by this Stage lane:
/// pak22 describes membership, not native same-SID registration order.
fn resident_anim<'a>(
    id: u32, packages: &[&'a crate::mesh::Loaded], rig: &crate::skeleton::Skeleton,
) -> Result<Option<BoundAnim<'a>>> {
    let mut result = None;
    for &pak in packages.iter().rev() {
        for (name, at) in crate::anim::items(pak).filter(|(n, _)| sid(n) == id) {
            if pak.u32(at+0x14)? != rig.animation_bank { continue; }
            if result.is_some() || crate::anim::hierarchy(pak, at)? != rig.hash {
                return Ok(None);
            }
            result = Some(BoundAnim { pak, name, at });
        }
    }
    Ok(result)
}

type LoadedRig = (crate::skeleton::Skeleton, Vec<crate::anim::Clip>);

fn prepare_pose_sources(
    registry: &mut Registry, spawners: &HashMap<u32, SpawnerRecord>,
    navigation: &crate::nav::Navigation, occupied: &[&crate::mesh::Loaded],
    rig: &LoadedRig, requests: &[Handle], sets: &crate::anim_sets::AnimSets, chain: &[u32],
) -> Result<(Vec<Handle>, Vec<crate::anim::Clip>)> {
    let mut result = Vec::new();
    let mut authored = HashMap::new();
    let mut ids = Vec::new();
    // Base source is the already bound ordinary graph, not an AP-supplied
    // gait or an inferred clip on a different bank.
    let base = rig.1.iter().any(|clip| sid(&clip.name) == sid("res-sprint-no-gun"));
    for &handle in requests {
        registry.placements.remove(&handle);
        registry.entry_reference.remove(&handle);
        let Some(def) = registry.resolve(handle).copied() else { continue };
        let Some(spawner) = spawners.get(&handle.name) else { continue };
        let Some(placement) = def.static_wait_clip() else { continue };
        let resolve = |id| sets.resolve(chain, id);
        let Some(entry) = resident_anim(resolve(placement), occupied, &rig.0)? else { continue };
        if resolve(placement) != placement || !registry.prepare_selected(
            handle, spawner, navigation, entry.pak, entry.at, &rig.0,
        )? {
            continue;
        }
        if !base || def.approach != Some(crate::npc::Motion::Sprint)
            || !registry.entry_reference.contains_key(&handle) {
            continue;
        }
        let mut selected = Vec::new();
        for id in [def.entry, def.hold, def.exit] {
            // Preserve the proved literal-slot branch: logical alias
            // ownership of an AP descriptor is outside this lane.
            if id == 0 || resolve(id) != id || rig.1.iter().any(|clip| sid(&clip.name) == id) { break; }
            let Some(row) = resident_anim(id, occupied, &rig.0)? else { break };
            if !std::ptr::eq(row.pak, entry.pak) { break; }
            selected.push((id, row));
        }
        if let [(entry_id, enter), (hold_id, hold), (exit_id, exit)] = selected[..] {
            for (id, row) in [(entry_id, enter),(hold_id, hold),(exit_id, exit)] {
                if let std::collections::hash_map::Entry::Vacant(slot) = authored.entry(id) {
                    slot.insert(crate::anim::decode(row.pak, row.at, row.name, rig.0.animated)?);
                    ids.push(id);
                }
            }
            result.push(handle);
        }
    }
    if result.is_empty() { return Ok((result, Vec::new())); }
    let mut combined = rig.1.clone();
    combined.extend(ids.into_iter().filter_map(|id| authored.remove(&id)));
    Ok((result, combined))
}

/// The running package loader calls this before level-spawn SSC starts.
/// A matching NAV projection authorizes neither actor motion nor a
/// receipt. It makes the same installed leaves available to the actual
/// base graph *and* its presentation-source path, if it later owns them.
pub(super) fn prepare_stage(
    session: &mut super::Session,
    mut upload: impl FnMut(&mut u32, &[u8]) -> Result<crysirror_core::path::VfsPath>,
) -> Result<()> {
    if session.stage.scripted_aps.resident.is_empty() || session.stage.navigation.meshes.is_empty() {
        session.scripted_ap_banks.ready.clear();
        return Ok(());
    }
    let sources = resident_packages(session.plan.iter().flat_map(|p| &p.levels)
        .filter_map(|level| session.all_levels.get(level)), &session.scripted_ap_banks.scene_packages);
    let rigs: HashMap<_,_> = session.npcs.iter().filter(|npc| {
        session.stage.spawners.get(&npc.name).is_some_and(|spawner|
            spawner.process_type == sid("Rescuer") && spawner.parent.is_none())
    }).map(|npc| (&npc.rig, npc.sets.as_slice())).collect();
    if rigs.is_empty() || sources.is_empty() {
        session.scripted_ap_banks.ready.clear();
        return Ok(());
    }
    let mut requests: Vec<_> = session.stage.scripted_aps.resident.values()
        .filter_map(|(h,d)| d.static_wait_clip().map(|_| *h)).collect();
    requests.sort_by_key(|h| h.generation);
    if requests.is_empty() {
        session.scripted_ap_banks.ready.clear();
        return Ok(());
    }
    // Exactly one actor-rig family here; do not project the same AP
    // from whichever of two different Rescuer rigs happened to load first.
    if rigs.len() != 1 {
        session.scripted_ap_banks.ready.clear();
        return Ok(());
    }
    let (&key, &chain) = rigs.iter().next().expect("single Rescuer rig");
    let Some(rig) = session.npc_rigs.get(key).and_then(Option::as_ref) else {
        session.scripted_ap_banks.ready.clear();
        return Ok(());
    };
    session.scripted_ap_banks.prepare_rig(key, &mut session.stage, rig, requests, sources,
        &session.anim_sets, chain, session.actors.as_ref(), &session.anim_packages,
        |data| upload(&mut session.next_model, data))
}

impl RuntimeBanks {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_rig(
        &mut self, key: &str, stage: &mut super::Stage, rig: &LoadedRig, considered: Vec<Handle>,
        sources: Vec<String>, sets: &crate::anim_sets::AnimSets, chain: &[u32],
        mount: &impl VfsProvider, cache: &HashMap<String, std::sync::Arc<crate::mesh::Loaded>>,
        mut upload: impl FnMut(&[u8]) -> Result<crysirror_core::path::VfsPath>,
    ) -> Result<()> {
        let nav_instances: Vec<_> = (0..stage.navigation.meshes.len())
            .filter_map(|i| stage.navigation.contact_resident(i)).collect();
        if self.ready.get(key).is_some_and(|bank|
            bank.sources == sources && bank.considered == considered && bank.nav_instances == nav_instances
        ) { return Ok(()); }
        self.ready.clear();
        let mut loaded = Vec::new();
        for path in &sources {
            if !mount.exists(path) { continue; }
            loaded.push(if let Some(pack) = cache.get(path) { pack.clone() } else {
                std::sync::Arc::new(crate::mesh::Loaded::read(mount.open(path)?.as_ref(), super::PACKAGE_LIMIT)?)
            });
        }
        let occupied: Vec<_> = loaded.iter().map(std::sync::Arc::as_ref).collect();
        let (requests, decoded) = prepare_pose_sources(&mut stage.scripted_aps, &stage.spawners,
            &stage.navigation, &occupied, rig, &considered, sets, chain)?;
        if requests.is_empty() { return Ok(()); }
        let clips = super::npc_clip_infos(&decoded, sets, chain);
        let glb = crate::scene::animation_library(&crate::scene::Rig { skeleton: &rig.0, clips: &decoded }).to_glb()?;
        let path = upload(&glb)?;
        let source = path.relative().to_owned();
        self.assets.push(path);
        self.ready.insert(key.to_owned(), PreparedRig { requests, sources, considered, nav_instances, clips, source });
        Ok(())
    }
}

/// The live actor instance granted the original mux's optional slot 19.
/// A replacement process of the same logical name is a different receiver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ActorInstance {
    pub object: u32,
    pub generation: u64,
}

/// The already-reached terminal of the authored navigation request, not
/// a locator query or a claim that an NPC may now walk directly to the AP.
/// The module deliberately has no ordinary-route producer for this yet.
#[derive(Clone, Copy, Debug)]
pub(super) struct Arrival {
    pub actor: ActorInstance,
    pub handle: Handle,
    pub polygon: (u32, usize),
    pub point: Vec3,
}

const ENTER: u32 = 0x25cf_9906;
const HOLD: u32 = 0x8eba_66b0;
const EXIT: u32 = 0xd723_6305;
const RESUME_ORDINARY: u32 = 0x5a40_c6c2;

/// BCAS20097 230380's lower animation receiver, after (not during) the
/// arrival check. It cannot complete a VM order or synthesize an exit.
pub(super) struct Slot19 {
    actor: ActorInstance,
    handle: Handle,
    entry: u32,
    hold: u32,
    exit: u32,
    head: Option<u32>,
    observed_phase: f32,
    head_flags: u32,
    order_serial: Option<u64>,
    terminal_root: Vec3,
    owned_lower: Option<(super::npc_nav_controller::Ticket, EntryResidence)>,
}

impl Registry {
    /// Navigation resolves the exact live AP (2C8A64 -> 193320) and tests
    /// the actual terminal (2C8AE8), then selects +76 and calls its +40.
    /// Restrict this receiver to the already-arrived, matching fixture
    /// supported placement and a real granted slot; no distance fallback.
    #[allow(dead_code)]
    pub(super) fn queue_enter(
        &self,
        actor: ActorInstance,
        has_slot19: bool,
        handle: Handle,
        arrival: Option<Arrival>,
    ) -> Option<Slot19> {
        let place = self.placement(handle)?;
        let arrival = arrival?;
        if !arrival.point.abs_diff_eq(place.floor, 2e-5) { return None; }
        self.slot_for_arrival(actor, has_slot19, handle, arrival)
    }

    fn slot_for_arrival(&self, actor: ActorInstance, has_slot19: bool, handle: Handle, arrival: Arrival) -> Option<Slot19> {
        let place = self.placement(handle)?;
        let definition = *self.resolve(handle)?;
        if !has_slot19 || arrival.actor != actor || arrival.handle != handle
            || arrival.polygon != place.polygon
            || !arrival.point.is_finite()
            || definition.entry == 0 || definition.hold == 0
            || definition.entry != place.clip
        {
            return None;
        }
        Some(Slot19 {
            actor, handle,
            entry: definition.entry, hold: definition.hold, exit: definition.exit,
            head: None, observed_phase: 0., head_flags: 2, order_serial: None,
            terminal_root: arrival.point, owned_lower: None,
        })
    }
}

#[allow(dead_code)]
impl Slot19 {
    pub(super) fn queued_state(&self) -> Option<u32> {
        self.head.is_none().then_some(ENTER)
    }

    fn matches(&self, registry: &Registry, actor: ActorInstance) -> bool {
        actor == self.actor && registry.placement(self.handle).is_some()
    }

    fn read(
        &self,
        graph: &mut crate::anim_tree::Graph,
        table: &crate::anim_state::StateTable,
        clips: &HashMap<u32, crate::player::ClipInfo>,
        head: u32,
        phase: f32,
    ) -> Result<Option<Vec<crate::anim_tree::Leaf>>> {
        if graph.module != sid("anim-npc") { return Ok(None); }
        let Some(state) = table.get(head) else { return Ok(None); };
        let expected = if head == ENTER { self.entry } else { self.hold };
        if !clips.contains_key(&expected) {
            return Ok(None);
        }
        // Real leaf lambdas read these raw StringIds out of actor-info.
        // Graph::set_inputs copies the bits verbatim, not float values.
        let mut input = super::npc_inputs();
        input.phase = phase;
        input.info.extend([(356, self.entry), (360, self.hold), (392, self.exit)]
            .map(|(offset, id)| (offset, f32::from_bits(id))));
        let pose = graph.evaluate_bound(state.tree, &input, clips, &|id| id)?;
        Ok(pose.iter().any(|leaf| leaf.clip == expected && leaf.weight > 0.).then_some(pose))
    }


    /// 2E00F8 -> 2DFD50: the shipped automatic road into HOLD has
    /// a single lower phase bound and uses the fade projected at the
    /// original primary clip's normalized rate. Read the original
    /// predicate; an unknown condition must not enable this receiver.
    fn nearing_hold(
        &self,
        graph: &crate::anim_tree::Graph,
        table: &crate::anim_state::StateTable,
        clips: &HashMap<u32, crate::player::ClipInfo>,
    ) -> Result<bool> {
        let Some(state) = table.get(ENTER) else { return Ok(false); };
        let Some(edge) = state.auto().filter(|edge| edge.target == HOLD) else { return Ok(false); };
        let Some(clip) = clips.get(&self.entry).filter(|c| c.phase_period() > 0.) else { return Ok(false); };
        let m = &graph.dc.mem;
        let group = m.u32(state.address + 48)?;
        if group == 0 { return Ok(false); }
        let count = m.u32(group)?;
        if count > 256 { return Ok(false); }
        let first = m.u32(group + 4)?;
        for i in 0..count {
            let row = first + 36 * i;
            if m.u32(row)? != sid("auto") { continue; }
            let predicate = m.u32(row + 8)?;
            if m.u32(row + 4)? != 0x20 || m.u32(row + 12)? != HOLD
                || predicate == 0 || m.u32(predicate + 4)? != 1 || m.u32(predicate + 8)? != 0
            {
                return Ok(false);
            }
            let bound = m.u32(predicate)?;
            if bound == 0 || m.u32(bound)? != 2 { return Ok(false); }
            let low = m.f32(bound + 4)?;
            if !(0. ..=1.).contains(&low) { return Ok(false); }
            let rate = clip.fps * clip.phase_per_frame;
            // 2DFDC8 fmadds; table +24 is the original fade.
            return Ok(edge.fade.mul_add(rate, self.observed_phase).clamp(0., 1.) >= low);
        }
        Ok(false)
    }

    /// Original request dispatch and then original graph's auto edge.
    /// Merely reaching/sampling phase 1 never takes this edge in sample().
    /// A missing clip or wrong current actor/graph cannot own the head.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_graph(
        &mut self,
        registry: &Registry,
        actor: ActorInstance,
        animator: &mut crate::anim_state::Machine,
        graph: &mut crate::anim_tree::Graph,
        table: &crate::anim_state::StateTable,
        clips: &HashMap<u32, crate::player::ClipInfo>,
    ) -> Result<Option<Vec<crate::anim_tree::Leaf>>> {
        if !self.matches(registry, actor) || self.head.is_some_and(|head| animator.state != head) {
            return Ok(None);
        }
        let (head, phase, transition) = match self.head {
            None => (ENTER, 0., Some(0.3)), // 2304E0..230518 normal, explicit entry
            Some(ENTER) => {
                let edge = table.get(ENTER).and_then(|s| s.auto());
                let ready_for_hold = self.nearing_hold(graph, table, clips)?;
                if let Some(edge) = edge.filter(|edge| edge.target == HOLD && ready_for_hold) {
                    (HOLD, edge.entry, Some(edge.fade))
                } else {
                    (ENTER, self.observed_phase, None)
                }
            }
            Some(HOLD) => (HOLD, self.observed_phase, None),
            Some(_) => return Ok(None),
        };
        let Some(pose) = self.read(graph, table, clips, head, phase)? else { return Ok(None); };
        if let Some(fade) = transition {
            let Some(state) = table.get(head) else { return Ok(None); };
            let flags = graph.dc.mem.u32(state.address + 12)?;
            animator.force(head, fade);
            // 2E77F4 consumes the actual currently published head's +12 bit 1.
            self.head_flags = flags;
            self.head = Some(head);
            self.observed_phase = phase;
        }
        Ok(Some(pose))
    }

    /// Observe a sample of the currently owned head. This is intentionally
    /// independent of graph dispatch, just like node +232 vs 2E6C58.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sample(
        &mut self,
        registry: &Registry,
        actor: ActorInstance,
        animator: &crate::anim_state::Machine,
        graph: &mut crate::anim_tree::Graph,
        table: &crate::anim_state::StateTable,
        clips: &HashMap<u32, crate::player::ClipInfo>,
        phase: f32,
    ) -> Result<Option<Vec<crate::anim_tree::Leaf>>> {
        let Some(head) = self.head else { return Ok(None); };
        if !self.matches(registry, actor) || animator.state != head || !(0. ..=1.).contains(&phase) {
            return Ok(None);
        }
        let result = self.read(graph, table, clips, head, phase)?;
        if result.is_some() {
            self.observed_phase = phase;
        }
        Ok(result)
    }
}

/// Native ScriptSkill and NavControl carry the AP instance, not its
/// spawner name. Keep separately issued requests for the same AP distinct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ApproachTicket {
    actor: ActorInstance,
    ap: Handle,
    serial: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ApproachProgress {
    Pending,
    Moving,
    AtTerminal,
    GraphPending,
    GraphSettled,
    Retired,
}

/// Scoped live NavControl observation. +272 and actor-clock+12
/// are taken from the same controller lifetime, not a gameplay timer.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(super) struct Mode4Frame {
    pub(super) ticket: ApproachTicket,
    pub(super) nav_mode: u32,
    pub(super) request_mode: u32,
    pub(super) entered_tick: u32,
    pub(super) actor_tick: u32,
    pub(super) actor_root: Vec3,
    pub(super) target_root: Vec3,
    pub(super) forward: Vec3,
}

impl Mode4Frame {
    /// 2CCACC → 2C89E0, only authored packet +96=2, a resolved AP,
    /// and the 2C8AD4 branch. 1A5CDC/2CBB84 give +432=0 for this
    /// packet, and 2C8DC4 gives the zero lower margin in this lane.
    /// Follows the original signed tick subtraction and VMX order.
    fn in_short_enter_range(self, nav_feedback: f32) -> Option<bool> {
        let age = self.actor_tick.wrapping_sub(self.entered_tick) as i32;
        if self.nav_mode != 4 || self.request_mode != 2 || age > 1500
            || !self.actor_root.is_finite() || !self.target_root.is_finite()
            || !self.forward.is_finite() || self.forward == Vec3::ZERO
            || !nav_feedback.is_finite()
        { return None; }
        let projected = (self.target_root - self.actor_root) * self.forward;
        let forward = (projected.x + projected.y) + projected.z;
        forward.is_finite().then(|| forward <= ((0.0 + nav_feedback) + 0.03) + 0.0)
    }
}

enum ApproachState {
    Queued,
    Path(Vec<[f32; 3]>),
    Terminal(Arrival),
    GraphPending,
    GraphSettled,
}

struct Approach {
    ticket: ApproachTicket,
    place: Placement,
    motion: crate::npc::Motion,
    state: ApproachState,
    contact_feedback: Option<f32>,
    ssc: Option<crate::ss::ScriptedApCompletion>,
    sprint: Option<SprintObservation>,
    mailbox: Option<NavMailbox>,
    active_nav: Option<ActiveNav>,
    nav_prefix: Option<PendingNavPrefix>,
    nav_input: Option<NavPlanningInput>,
    nav_plan: Option<NavPlan>,
    nav_local: Option<LocalNavPath>,
    nav_readiness: Option<NavReadiness>,
    // Separate NavControl/slot0 command boundary. This does not write
    // Actor roots or authorize animation/collision consumers.
    nav_steering: Option<OrdinarySteeringReceipt>,
    nav_graph: Option<OrdinaryGraph>,
    ordinary_align: Option<OrdinaryActorAlign>,
    ordinary_published: Option<OrdinaryPublishedRoot>,
    ordinary_entry: Option<OrdinaryEntryQueue>,
    departure: Option<Departure>,
}

#[derive(Clone, Copy)]
enum Departing {
    Queued,
    Exit { observed: Option<(f64, f32)> },
    Ordinary,
}

/// Separate +188 receiver/lifetime. Replacement changes only the
/// waiter, not the authentic lower graph that already owns the AP.
struct Departure {
    requested: f64,
    phase: Departing,
    receiver: crate::ss::ScriptedApCompletion,
}

#[derive(Clone, Copy)]
struct SprintObservation {
    drawable: u32,
    time: f32,
    frame: f64,
    residence: EntryResidence,
}

/// The selected ScriptSkill publishes NavControl's AP request
/// (kind 4, this resident weak AP handle, mode 2), not a sampled root
/// or an obstacle list. An admitted SSC request alone cannot build a path.
#[derive(Clone, Copy, PartialEq)]
struct NavMailbox {
    ticket: ApproachTicket,
    private_query: super::npc_nav_controller::Ticket,
    owner_frame: ActorPoseFrame,
    residence: EntryResidence,
}

/// Native mode 1 / active packet status 2. This is not route
/// readiness, collision completeness or ownership of the world pose.
#[derive(Clone, Copy)]
struct ActiveNav {
    packet: NavMailbox,
    reference: Vec3,
    phase: LowerOrdinaryPhase,
}

/// Real lower selector lanes supported here. DirectionOnly is *not*
/// an AP graph arrival, route completion, or permission to move the
/// Stage actor. Its observation remains tied to the transition frame.
#[derive(Clone, Copy)]
enum LowerOrdinaryPhase {
    SeekLocal,
    Stand,
    Run,
    DirectionOnly(NavReadiness),
}

/// The resident Rescuer creation lane supplies 1/4/2 under the
/// stock single-player (1,1)=1 relation. These are registration
/// sources, not simulated 64-byte geometry records or inferred slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RescuerContactSource {
    pub(super) actor: ActorInstance,
    pub(super) registration_kinds: [u8; 3],
}

/// A partial producer book. There is deliberately no conversion to
/// ContactOccupancy: the scene's other producers and their live meshes
/// and row shapes are not represented by this NPC constructor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ContactSourceEvidence {
    Absent,
    OpenRescuerRoster {
        requester: RescuerContactSource,
        known_owner_count: usize,
        known_soldier_count: usize,
        revision: u64,
    },
}

/// 202488 -> 1CF7A8 always registers the Soldier's primary and
/// reservation; its +178 vslot is false, so no ordinary secondary row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SoldierContactSource {
    pub(super) actor: ActorInstance,
    pub(super) standard_body: bool,
}

/// The three fields written by 1BBFD0's primary lane. This is not
/// an attached NAV row: mesh +16 is written by the separate private
/// selector, and the radius does not prove any specific face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct NpcPrimaryBody {
    pub(super) centre: [f32; 3],
    pub(super) faction: u8,
    pub(super) radius: f32,
}

#[derive(Clone, Copy)]
struct PrimaryBodyFrame {
    actor: ActorInstance,
    clock: ClockSample,
    body: NpcPrimaryBody,
    unshifted_lead: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PrimaryAttachment {
    mesh: Option<ResidentContactMesh>,
    face_policy: Option<bool>,
}

/// The ordinary registered primary's synchronous circle view.
/// 1BBFD0 owns +0/+24/+28, 2AE598 owns +16 and the separate face bit,
/// and the stock weak lease owns +20. A live no-face row can still
/// participate. This is neither the second body nor the reservation.
#[derive(Clone, Copy, Debug, PartialEq)]
struct OrdinaryPrimaryRow {
    owner: ActorInstance,
    mesh: Option<ResidentContactMesh>,
    face_policy: Option<bool>,
    body: NpcPrimaryBody,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct OrdinaryPrimaryCut {
    // Only Rescuers whose actual primary writer is known. Neither this
    // count nor zero unobserved means the whole native pool is known.
    pub(super) same_resident: usize,
    pub(super) detached: usize,
    pub(super) other_resident: usize,
    pub(super) unobserved: usize,
}

#[derive(Clone, Copy)]
struct SecondaryContactBirth {
    actor: ActorInstance,
    effective_mode: Option<u8>,
    request_revision: u64,
}

/// 1BBFD0 publishes row+0/+16/+24/+28. No private polygon or
/// slot24 field is copied to this weak-owned second registration.
#[derive(Clone, Copy, Debug, PartialEq)]
struct OrdinarySecondaryRow {
    owner: ActorInstance,
    mesh: Option<ResidentContactMesh>,
    centre: [f32; 3],
    faction: u8,
    radius: f32,
}

#[derive(Clone, Copy)]
struct SecondaryContactFrame {
    row: OrdinarySecondaryRow,
    clock: ClockSample,
    task_override: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct OrdinarySecondaryCut {
    pub(super) same_resident: usize,
    pub(super) detached: usize,
    pub(super) other_resident: usize,
    pub(super) unobserved: usize,
    pub(super) not_registered: usize,
}

#[derive(Clone, Copy)]
struct PrimaryAttachmentFrame {
    actor: ActorInstance,
    clock: ClockSample,
    ticket: super::npc_nav_controller::Ticket,
    // Loading a different resident set invalidates even an observed
    // null row as input to a same-frame cut of the new set.
    resident_scope_tail: ResidentContactMesh,
    attachment: PrimaryAttachment,
}

#[derive(Default)]
pub(super) struct NpcContactSources {
    rescuer: HashMap<u32, RescuerContactSource>,
    soldier: HashMap<u32, SoldierContactSource>,
    primary_body: HashMap<u32, PrimaryBodyFrame>,
    primary_attachment: HashMap<u32, PrimaryAttachmentFrame>,
    secondary_birth: HashMap<u32, SecondaryContactBirth>,
    secondary_live: HashMap<u32, SecondaryContactFrame>,
    revision: u64,
}

impl NpcContactSources {
    fn revise(&mut self) {
        self.revision = self.revision.checked_add(1).expect("NPC contact roster revision overflow");
    }

    pub(super) fn register_rescuer(&mut self, actor: ActorInstance, friendly: bool,
        effective_mode: Option<u8>, request_revision: u64) {
        if self.rescuer.get(&actor.object).is_some_and(|source| source.actor.generation >= actor.generation) {
            return;
        }
        self.rescuer.insert(actor.object, RescuerContactSource {
            actor, registration_kinds: [1, 4, if friendly { 2 } else { 0 }],
        });
        if friendly {
            self.secondary_birth.insert(actor.object, SecondaryContactBirth {
                actor, effective_mode, request_revision,
            });
        } else {
            self.secondary_birth.remove(&actor.object);
        }
        self.secondary_live.remove(&actor.object);
        self.primary_body.remove(&actor.object);
        self.primary_attachment.remove(&actor.object);
        self.revise();
    }

    pub(super) fn register_soldier(&mut self, actor: ActorInstance, standard_body: bool) {
        let row = SoldierContactSource { actor, standard_body };
        if self.soldier.get(&actor.object).is_some_and(|old| *old == row || old.actor.generation > actor.generation) {
            return;
        }
        self.soldier.insert(actor.object, row);
        self.primary_body.remove(&actor.object);
        self.primary_attachment.remove(&actor.object);
        self.revise();
    }

    fn ordinary_body_faction(&self, actor: ActorInstance) -> Option<u8> {
        if self.rescuer.get(&actor.object).is_some_and(|r| r.actor == actor) {
            Some(1)
        } else if self.soldier.get(&actor.object).is_some_and(|r| r.actor == actor && r.standard_body) {
            Some(2)
        } else { None }
    }

    fn publish_ordinary_primary(&mut self, actor: ActorInstance, clock: ClockSample,
        agent: &crate::npc::Agent, prior_root: Option<[f32; 3]>) {
        let Some(faction) = self.ordinary_body_faction(actor) else { return; };
        if agent.faction != Some(faction.into()) || !agent.position.iter().all(|v| v.is_finite()) {
            return;
        }
        // Rescuer inherits the zero fallback in 1B7854; verified
        // light/medium Soldier already supplies this in 202488.
        // 1BBFD0 suppresses it only in a separate, not yet hosted,
        // timed NAV state. Do not substitute drawn/capsule radius.
        let body = NpcPrimaryBody { centre: agent.position, faction, radius: 0.375 };
        // 1AEC80's 1AF390..1AF42C tail stores freshly sampled
        // physical velocity X/Z at row+32/+36; speed==0 alone is
        // not proof. Only this owned stationary case has zero lead.
        let unshifted_lead = prior_root.is_some_and(|prior|
            prior[0] == body.centre[0] && prior[2] == body.centre[2]);
        self.primary_body.insert(actor.object, PrimaryBodyFrame { actor, clock, body, unshifted_lead });
    }

    /// The actual primary registration receives +16 without adopting
    /// any face pointer. Native 2AE598 preserves the separate bit41
    /// when no +4 face exists, including a detached row.
    fn publish_primary_attachment(&mut self, actor: ActorInstance, clock: ClockSample,
        ticket: super::npc_nav_controller::Ticket, resident_scope_tail: ResidentContactMesh,
        selected: crate::nav::OrdinaryNpcAttachment) {
        if self.ordinary_body_faction(actor).is_none() { return; }
        let old = self.primary_attachment.get(&actor.object).filter(|p| p.actor == actor);
        let attachment = PrimaryAttachment { mesh: selected.resident,
            face_policy: selected.face_policy.or_else(|| old.and_then(|p| p.attachment.face_policy)) };
        self.primary_attachment.insert(actor.object, PrimaryAttachmentFrame {
            actor, clock, ticket, resident_scope_tail, attachment,
        });
    }

    #[cfg(test)]
    pub(super) fn soldier_source(&self, actor: ActorInstance) -> Option<SoldierContactSource> {
        self.soldier.get(&actor.object).copied().filter(|row| row.actor == actor)
    }

    pub(super) fn retire(&mut self, actor: ActorInstance) {
        let rescuer = self.rescuer.get(&actor.object).is_some_and(|source| source.actor == actor);
        let soldier = self.soldier.get(&actor.object).is_some_and(|source| source.actor == actor);
        if rescuer {
            self.rescuer.remove(&actor.object);
            self.secondary_birth.remove(&actor.object);
            self.secondary_live.remove(&actor.object);
        }
        if soldier { self.soldier.remove(&actor.object); }
        if self.primary_body.get(&actor.object).is_some_and(|r| r.actor == actor) {
            self.primary_body.remove(&actor.object);
        }
        if self.primary_attachment.get(&actor.object).is_some_and(|r| r.actor == actor) {
            self.primary_attachment.remove(&actor.object);
        }
        if rescuer || soldier { self.revise(); }
    }

    pub(super) fn clear(&mut self) {
        if !self.rescuer.is_empty() || !self.soldier.is_empty() {
            self.rescuer.clear();
            self.soldier.clear();
            self.primary_body.clear();
            self.primary_attachment.clear();
            self.secondary_birth.clear();
            self.secondary_live.clear();
            self.revise();
        }
    }

    pub(super) fn for_query(&self, actor: ActorInstance) -> ContactSourceEvidence {
        match self.rescuer.get(&actor.object).copied().filter(|s| s.actor == actor) {
            Some(requester) => ContactSourceEvidence::OpenRescuerRoster {
                requester, known_owner_count: self.rescuer.len(), known_soldier_count: self.soldier.len(), revision: self.revision,
            },
            None => ContactSourceEvidence::Absent,
        }
    }
}

/// Hosted observations at the actual lower NAV intake. In contrast to
/// an independent native module witness this open cut cannot mint a
/// CompleteActorNavCensus: it sees the hosted relation snapshot, not
/// proof of retail override dispatch, per-frame NPC rows or a mixed pool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct OpenSynchronousContactCut {
    pub(super) objects: super::nav_object::ObjectContactCut,
    pub(super) actor_bindings: ContactSourceEvidence,
    pub(super) unclassified_actors: usize,
    pub(super) actor_row_publication: LiveFieldPublication,
    pub(super) published_primary_bodies: usize,
    /// Positively attached primary rows for this resident only; this is
    /// explicitly not a complete same-mesh actor or mixed-contact cut.
    pub(super) published_primary_attachments: usize,
    pub(super) ordinary_primary: OrdinaryPrimaryCut,
    pub(super) ordinary_secondary: OrdinarySecondaryCut,
    pub(super) player_contact: player_contact::PlayerContactCut,
    pub(super) relation_header: Option<crate::nav::local_contact::ActorNavRelations>,
    pub(super) mixed_pool: LiveFieldPublication,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LiveFieldPublication {
    Unavailable,
}

impl OpenSynchronousContactCut {
    pub(super) fn observe(stage: &super::Stage, actor: ActorInstance, mesh: ResidentContactMesh) -> Self {
        let source = &stage.scripted_ap_contact_sources;
        let unclassified_actors = stage.npc_declarations.iter().filter(|&&name| {
            if crate::ss::World::npc(stage, name).is_none() { return false; }
            let actor = ActorInstance { object: name,
                generation: crate::ss::World::binding_generation(stage, name) };
            !source.rescuer.get(&name).is_some_and(|row| row.actor == actor)
                && !source.soldier.get(&name).is_some_and(|row| row.actor == actor && row.standard_body)
        }).count();
        let ordinary_primary = visit_ordinary_primaries(stage, mesh, |_| {});
        Self {
            objects: stage.object_navigation.contact_cut(
                &stage.spawners, &stage.ground, &stage.navigation, mesh, stage.now,
            ),
            actor_bindings: source.for_query(actor), unclassified_actors,
            actor_row_publication: LiveFieldPublication::Unavailable,
            published_primary_bodies: source.primary_body.values()
                .filter(|row| observed_primary_body(stage, row.actor).is_some()).count(),
            published_primary_attachments: source.primary_attachment.values()
                .filter(|row| observed_primary_attachment(stage, row.actor).is_some_and(|a| a.mesh == Some(mesh)))
                .count(),
            ordinary_primary,
            ordinary_secondary: visit_ordinary_secondaries(stage, mesh, |_| {}),
            player_contact: player_contact::observe_player_contact(stage),
            relation_header: stage.nav_contact_relations.observed_header(stage.now),
            mixed_pool: LiveFieldPublication::Unavailable,
        }
    }

    /// Admission of supplied independent fixture evidence only. It
    /// must not substitute a foreign registry or an implicit empty
    /// list for a real Stage-owned row, even if all NPC counts match.
    fn matches_structural_observation(
        self,
        stage: &super::Stage,
        plan: NavPlan,
        supplied: Option<(&crate::nav::local_contact::RectangularContacts,
            crate::nav::local_contact::RectangleQuery)>,
    ) -> bool {
        let now = Self::observe(stage, plan.intake.current.actor, plan.intake.mesh);
        self == now && stage.scripted_ap_clock.sample == Some(plan.intake.current.clock)
            && stage.now == plan.intake.current.clock.frame
            && self.objects.unresolved == 0 && self.objects.external_producers == 0
            && self.objects.anchor_not_published == 0 && self.unclassified_actors == 0
            && (self.objects.registered == 0 || supplied.is_some_and(|(table, ticket)| {
                ticket == self.objects.query && table.query(plan.intake.mesh) == ticket
            }))
    }
}

/// A row from an independently completed 2AC870-style pool scan.
/// Ownership means the bound actor incarnation (+20/+108), not
/// position, actor name alone, or merely the weak pointer address.
#[allow(dead_code)] // the live Stage cannot yet attest all slots
#[derive(Clone, Copy)]
pub(super) enum ActorNavSlot {
    Vacant,
    RescuerRow { owner: ActorInstance, kind: u8, owner_mesh: Option<ResidentContactMesh>,
        centre: Vec3, radius: f32, lead: f32 },
    SoldierBody { owner: ActorInstance, mesh: Option<ResidentContactMesh>, centre: Vec3, radius: f32, lead: f32 },
    /// Exact inputs independently imposed in the earlier original
    /// circle/solver harness; never a live controller publication.
    #[cfg(test)]
    SolverIndependentSoldier { owner: ActorInstance, mesh: Option<ResidentContactMesh>, centre: Vec3, radius: f32, lead: f32 },
    SoldierIdleReservation { owner: ActorInstance },
    /// The actual live same-owner type-4 lease. Foreign active rows
    /// still require a verified shape producer and are unsupported.
    OwnedActiveReservation { owner: ActorInstance, mesh: ResidentContactMesh },
    StructuralRectangle(crate::nav::local_contact::RectangleTicket),
    Unsupported,
}

/// An authoritative slot dump has a request/mesh/frame provenance.
/// In addition to the scanned slots the publisher must know that
/// the PPU request uses preset faction filters and zero clearance.
#[allow(dead_code)] // the live all-producer census is not available
pub(super) struct CompleteActorNavCensus<'a> {
    pub(super) plan: NavPlan,
    pub(super) slots: &'a [ActorNavSlot; 256],
    pub(super) ordinary_zero_clearance: bool,
    pub(super) relations: crate::nav::local_contact::ActorNavRelations,
    pub(super) rectangles: Option<(&'a crate::nav::local_contact::RectangularContacts,
        crate::nav::local_contact::RectangleQuery)>,
}

/// Consume the verified actor-circle subset in the same lower NAV
/// receiver that previously accepted only an effectively empty view.
/// This is not a completeness claim for the live scene census.
#[allow(dead_code)]
pub(super) fn resolve_own_contact_nav_path(
    stage: &mut super::Stage, npc: &super::Npc, plan: NavPlan,
    census: Option<CompleteActorNavCensus<'_>>,
) -> bool {
    if census.as_ref().is_some_and(|view| view.plan != plan) {
        return false; // an older completion cannot replace a newer one
    }
    resolve_nav_path(stage, npc, plan, |stage| {
        owner_contact_raster(stage, plan, census?)?.adjacent_path(plan.nodes)
    })
}

#[allow(dead_code)]
fn owner_contact_raster(
    stage: &super::Stage, plan: NavPlan, view: CompleteActorNavCensus<'_>,
) -> Option<crate::nav::local_contact::ActorContactRaster> {
    use crate::nav::local_contact::{ActorCircle, ActorContactRaster};
    if view.plan != plan || !view.ordinary_zero_clearance
        || !plan.intake.contact_cut.matches_structural_observation(stage, plan, view.rectangles)
    { return None; }
    let actor = plan.intake.current.actor;
    let source = &stage.scripted_ap_contact_sources;
    if source.for_query(actor) != plan.intake.contact_sources || !source.rescuer.contains_key(&actor.object) {
        return None;
    }
    let owner_mesh = plan.intake.mesh;
    let mut rows = HashMap::<u32, (u8, Option<ResidentContactMesh>)>::new();
    let mut soldier_rows = HashMap::<u32, u8>::new();
    let mut circles = Vec::new();
    let mut current_primary = HashMap::new();
    let _ = visit_ordinary_primaries(stage, owner_mesh, |row| {
        current_primary.insert(row.owner.object, row);
    });
    let mut current_secondary = HashMap::new();
    let _ = visit_ordinary_secondaries(stage, owner_mesh, |row| {
        current_secondary.insert(row.owner.object, row);
    });
    let mut rectangle_tickets = Vec::new();
    let live_body = |owner: ActorInstance, mesh, centre: Vec3, faction| {
        let Some(agent) = stage.agents.get(owner.object) else { return false; };
        if !centre.is_finite() || agent.faction != Some(faction) || !narrow_nav_owner(agent)
            || agent.position != centre.to_array() || stage.agent_platform_frames.contains_key(&owner.object)
            || crate::ss::World::binding_generation(stage, owner.object) != owner.generation
        { return false; }
        let mut found = stage.navigation.meshes.iter().enumerate()
            .filter_map(|(i, nav)| nav.find(centre).map(|_| i));
        found.next().and_then(|i| stage.navigation.contact_resident(i)) == Some(mesh)
            && found.next().is_none()
    };
    for slot in view.slots {
        let (owner, kind, mesh, centre, radius, lead) = match *slot {
            ActorNavSlot::Vacant => continue,
            ActorNavSlot::RescuerRow { owner, kind, owner_mesh, centre, radius, lead } =>
                (owner, kind, owner_mesh, centre, radius, lead),
            ActorNavSlot::SoldierBody { owner, mesh, centre, radius, lead } => {
                let row = current_primary.get(&owner.object).copied()?;
                if !row.matches_soldier_body(owner, mesh, centre, radius, lead) { return None; }
                let bits = soldier_rows.entry(owner.object).or_default();
                if *bits & 1 != 0 { return None; }
                *bits |= 1;
                if row.mesh == Some(owner_mesh) && view.relations.permits_rescuer_candidate(row.body.faction.into())? {
                    circles.push(ActorCircle::DefaultSoldier(row.body.centre.into()));
                }
                continue;
            }
            #[cfg(test)]
            ActorNavSlot::SolverIndependentSoldier { owner, mesh, centre, radius, lead } => {
                // Prior recorded original solver controls directly supplied
                // the native row. Keep that control separate from Stage.
                if plan.intake.phase != NavCutPhase::IndependentFixture
                    || source.ordinary_body_faction(owner) != Some(2)
                    || ordinary_unbound_actor(stage, owner.object) != Some(owner)
                    || !centre.is_finite() || radius != 0.375 || lead != 0.
                    || stage.agents.get(owner.object).is_none_or(|agent|
                        !ordinary_root_source(stage, owner.object, agent) || !narrow_nav_owner(agent)
                            || agent.faction != Some(2) || agent.position != centre.to_array())
                    || mesh.is_none_or(|mesh|
                        !(0..stage.navigation.meshes.len()).any(|i| stage.navigation.contact_resident(i) == Some(mesh)))
                { return None; }
                let bits = soldier_rows.entry(owner.object).or_default();
                if *bits & 1 != 0 { return None; }
                *bits |= 1;
                if mesh == Some(owner_mesh) && view.relations.permits_rescuer_candidate(2)? {
                    circles.push(ActorCircle::DefaultSoldier(centre));
                }
                continue;
            }
            ActorNavSlot::SoldierIdleReservation { owner } => {
                if source.soldier.get(&owner.object).is_none_or(|r| r.actor != owner || !r.standard_body) {
                    return None;
                }
                let bits = soldier_rows.entry(owner.object).or_default();
                if *bits & 2 != 0 { return None; }
                *bits |= 2;
                continue;
            }
            ActorNavSlot::OwnedActiveReservation { owner, mesh } => {
                // Row+20 matches the actual requester +108. Even
                // when attached and properly shaped, type 4 has no
                // +26/0x40 reference bit for 2AB818 (2B45D0–45F0).
                if owner != actor || mesh != owner_mesh
                    || source.rescuer.get(&owner.object).is_none_or(|row| row.actor != owner)
                { return None; }
                let bits = &mut rows.entry(owner.object).or_default().0;
                if *bits & 0b010 != 0 { return None; }
                *bits |= 0b010;
                continue;
            }
            ActorNavSlot::StructuralRectangle(ticket) => {
                rectangle_tickets.push(ticket);
                continue;
            }
            ActorNavSlot::Unsupported => return None,
        };
        if source.rescuer.get(&owner.object).is_none_or(|row| row.actor != owner) || lead != 0. {
            return None; // stale/recycled identity, or shifted reference branch is unproved
        }
        let entry = rows.entry(owner.object).or_default();
        let bit = match (kind, mesh, radius) {
            (4, None, 0.) if centre == Vec3::ZERO => 0b010, // idle but registered
            (1, Some(mesh), radius) => {
                let bound = current_primary.get(&owner.object).copied();
                if let Some(row) = bound {
                    if row.owner != owner || row.mesh != Some(mesh)
                        || row.body.centre != centre.to_array() || row.body.radius != radius
                    { return None; }
                } else if (observed_primary_body(stage, owner).is_some()
                    && observed_primary_attachment(stage, owner).is_some())
                    || radius != 0.5 || !live_body(owner, mesh, centre, 1)
                {
                    // The older independent, explicit .5m geometry
                    // controls are not a substitute for a live writer.
                    return None;
                }
                if entry.1.is_some_and(|prior| prior != mesh)
                    || (owner == actor && (mesh != owner_mesh || centre != plan.intake.origin))
                { return None; }
                entry.1 = Some(mesh);
                if let Some(row) = bound {
                    if let Some(circle) = row.foreign_circle(actor, owner_mesh, view.relations)? {
                        circles.push(circle);
                    }
                } else if mesh == owner_mesh && owner != actor && view.relations.permits_rescuer_candidate(1)? {
                    circles.push(ActorCircle::Primary { centre, radius });
                }
                0b001
            }
            (2, mesh, radius) => {
                if source.rescuer.get(&owner.object)?.registration_kinds[2] != 2 { return None; }
                if let Some(row) = current_secondary.get(&owner.object).copied() {
                    if row.owner != owner || row.mesh != mesh || row.centre != centre.to_array()
                        || row.radius != radius
                    { return None; }
                    if let Some(circle) = row.foreign_circle(actor, owner_mesh, view.relations)? {
                        circles.push(circle);
                    }
                } else {
                    // Older stand-alone tuned geometry is explicitly
                    // independent; never backfill the Stage's missing
                    // secondary via a present-day NAV nearest point.
                    #[cfg(not(test))]
                    return None;
                    #[cfg(test)]
                    {
                        let mesh = mesh?;
                        if plan.intake.phase != NavCutPhase::IndependentFixture
                            || radius != 1.5 || !live_body(owner, mesh, centre, 1)
                        { return None; }
                        if mesh == owner_mesh && owner != actor && view.relations.permits_rescuer_candidate(1)? {
                            circles.push(ActorCircle::Separation { centre, radius });
                        }
                    }
                }
                0b100
            }
            _ => return None, // active reserve, modified radii, detached or unknown shape
        };
        if entry.0 & bit != 0 { return None; }
        entry.0 |= bit;
    }
    if rows.len() != source.rescuer.len() || rows.iter().any(|(id, (k, _))| {
            let second = source.rescuer.get(id).is_some_and(|r| r.registration_kinds[2] == 2);
            *k != if second { 0b111 } else { 0b011 }
        })
        || soldier_rows.len() != source.soldier.len() || soldier_rows.values().any(|&k| k != 3)
    {
        return None; // a 256-slot view with an unaccounted owner is not complete
    }
    let footprints = match view.rectangles {
        Some((table, query)) => table.actor_ordinary_footprints(
            &stage.navigation, query, owner_mesh, &rectangle_tickets, view.relations,
        )?,
        None if rectangle_tickets.is_empty() => Vec::new(),
        None => return None,
    };
    ActorContactRaster::build(&stage.navigation, owner_mesh, plan.intake.polygon, plan.nodes, &circles, &footprints)
}

/// In a bounded CPU fixture only, enumerate the known registrations
/// produced by real actor births. The fixture supplies an idle-aim
/// state for each focus NPC, and no other producer is instantiated.
/// The live Stage cannot use this to certify its global table.
#[cfg(test)]
pub(super) fn controlled_idle_actor_rows(stage: &super::Stage) -> Option<Vec<ActorNavSlot>> {
    let source = &stage.scripted_ap_contact_sources;
    let body = |actor: ActorInstance| {
        let centre = Vec3::from_array(stage.agents.get(actor.object)?.position);
        let (index, _) = stage.navigation.find(centre)?;
        Some((stage.navigation.contact_resident(index)?, centre))
    };
    let mut rows = Vec::new();
    for row in source.rescuer.values() {
        let owner = row.actor;
        let (mesh, centre) = body(owner)?;
        let radius = observed_ordinary_primary(stage, owner).map_or(0.5, |actual| actual.body.radius);
        rows.push(ActorNavSlot::RescuerRow { owner, kind: 1, owner_mesh: Some(mesh), centre, radius, lead: 0. });
        rows.push(ActorNavSlot::RescuerRow { owner, kind: 4, owner_mesh: None, centre: Vec3::ZERO, radius: 0., lead: 0. });
        if row.registration_kinds[2] == 2 {
            let (owner_mesh, centre, radius) = observed_ordinary_secondary(stage, owner)
                .map_or((Some(mesh), centre, 1.5), |r| (r.mesh, r.centre.into(), r.radius));
            rows.push(ActorNavSlot::RescuerRow { owner, kind: 2, owner_mesh, centre, radius, lead: 0. });
        }
    }
    for row in source.soldier.values() {
        let owner = row.actor;
        if !row.standard_body { return None; }
        // This helper only reproduces the independently forced row in
        // the old original solver controls (not a real Stage writer).
        let (mesh, centre) = body(owner)?;
        rows.push(ActorNavSlot::SolverIndependentSoldier { owner, mesh: Some(mesh),
            centre, radius: 0.375, lead: 0. });
        rows.push(ActorNavSlot::SoldierIdleReservation { owner });
    }
    Some(rows)
}

#[cfg(test)]
pub(super) fn actor_contact_native_hashes(
    stage: &super::Stage, view: CompleteActorNavCensus<'_>,
) -> Option<([u64; 3], Option<[u64; 2]>)> {
    let root = view.plan.intake.origin;
    Some(owner_contact_raster(stage, view.plan, view)?.native_hashes(root))
}

#[cfg(test)]
pub(super) fn has_local_nav_path_for_test(stage: &super::Stage, actor: ActorInstance) -> bool {
    stage.scripted_ap_routes.orders.get(&actor.object).and_then(|o| o.nav_local)
        .is_some_and(|path| path.plan.intake.current.actor == actor)
}

/// Owned post-Actor planner geometry; deliberately excludes +88.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct NavGeometry {
    pub(super) origin: Vec3,
    pub(super) private_reference_point: Vec3,
    pub(super) reference: Vec3,
    pub(super) polygon: usize,
    pub(super) mesh: ResidentContactMesh,
    pub(super) contact_sources: ContactSourceEvidence,
    private_query: super::npc_nav_controller::Ticket,
    ticket: ApproachTicket,
    current: ActorPoseFrame,
}

#[derive(Clone, Copy)]
struct PendingNavPrefix {
    geometry: NavGeometry,
    nodes: Option<[Vec3; 2]>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavCutPhase {
    ActualPostProp,
    #[cfg(test)]
    IndependentFixture,
}

/// The following synchronous observation is scoped separately from
/// the earlier ordinary root and pre-search two-node result.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct NavPlanningInput {
    geometry: NavGeometry,
    phase: NavCutPhase,
    pub(super) contact_cut: OpenSynchronousContactCut,
}

impl std::ops::Deref for NavPlanningInput {
    type Target = NavGeometry;
    fn deref(&self) -> &Self::Target {
        &self.geometry
    }
}

/// Native 2C6BC4's publication (+672). This is NOT the actor local
/// grid product, and does not have authority to command a transform.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct NavPlan {
    pub(super) nodes: [Vec3; 2],
    intake: NavPlanningInput,
}

/// Native local path output read by 2ACD48, after the exact same
/// request, resident NAV and completed (not pending) occupancy build.
#[derive(Clone, Copy)]
struct LocalNavPath {
    plan: NavPlan,
    resolved: crate::nav::local_contact::AdjacentPath,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct NavReadiness {
    pub(super) direction: Vec3,
    pub(super) distance: f32,
    local: crate::nav::local_contact::AdjacentPath,
    ticket: ApproachTicket,
    current: ActorPoseFrame,
    roster: ContactSourceEvidence,
    origin: Vec3,
}

/// Actual NavControl mode-1 to slot0 handoff, not graph receipt or
/// world movement. Only the witnessed ordinary approach inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct OrdinarySteeringIntent {
    pub(super) world_heading: Option<Vec3>,
    pub(super) reference_heading: Option<Vec3>,
    pub(super) requested_motion: u32,
    pub(super) enabled: bool,
    pub(super) pending: bool,
    pub(super) nav_mode: u8,
    pub(super) active_status: u8,
}

#[derive(Clone, Copy, PartialEq)]
struct OrdinarySteeringReceipt {
    intent: OrdinarySteeringIntent,
    read: NavReadiness,
    source: NavPlan,
}

#[derive(Clone)]
pub(super) struct OrdinaryGraphRequest {
    steer: OrdinarySteeringReceipt,
    private: super::npc_nav_controller::Ticket,
    from: u32,
    edge: crate::anim_state::Transition,
    source_clip: u32,
    source_phase: f32,
}

enum OrdinaryGraph {
    Queued(OrdinaryGraphRequest),
    Bound(OrdinaryGraphRequest),
}

#[derive(Clone, Copy)]
struct EntryOffer {
    actor: ActorInstance,
    handle: Handle,
    origin: [f32; 3],
    sprint: SprintObservation,
}

/// Narrow, resident static-wait AP approach. The host nav corridor and
/// lower motion sampler are separate; the supplied travel budget does
/// not represent an AP timer. No +164 completion or +188 is generated here.
#[derive(Default)]
pub(super) struct Approaches {
    next: u64,
    orders: HashMap<u32, Approach>,
    offers: HashMap<u32, EntryOffer>,
    // +436 belongs to the NavControl lifetime, not its last AP ticket.
    // A new command on the same binding sees the previous write; a
    // replacement controller starts with the original zero value.
    nav_contact: HashMap<u32, (ActorInstance, f32)>,
}

#[allow(dead_code)]
impl Approaches {
    /// 299994 retains an accepted request's generation; validity is
    /// tested again in 29BB6C before it is sent to NavControl.
    pub(super) fn issue(
        &mut self,
        registry: &Registry,
        actor: ActorInstance,
        has_slot19: bool,
        handle: Handle,
    ) -> Option<ApproachTicket> {
        let place = registry.placement(handle)?;
        let definition = registry.resolve(handle)?;
        if !has_slot19 || definition.entry == 0 || definition.hold == 0 {
            return None;
        }
        let motion = definition.approach?;
        self.next = self.next.checked_add(1).expect("scripted AP request overflow");
        let ticket = ApproachTicket { actor, ap: handle, serial: self.next };
        let nav = self.nav_contact.entry(actor.object).or_insert((actor, 0.));
        if nav.0 != actor { *nav = (actor, 0.); }
        self.orders.insert(actor.object, Approach { ticket, place, motion, state: ApproachState::Queued, contact_feedback: None, ssc: None, sprint: None, mailbox: None, active_nav: None, nav_prefix: None, nav_input: None, nav_plan: None, nav_local: None, nav_readiness: None, nav_steering: None, nav_graph: None, ordinary_align: None, ordinary_published: None, ordinary_entry: None, departure: None });
        Some(ticket)
    }

    fn live(&self, registry: &Registry, actor: ActorInstance, ticket: ApproachTicket) -> bool {
        ticket.actor == actor && self.orders.get(&actor.object).is_some_and(|order|
            order.ticket == ticket && registry.placement(ticket.ap) == Some(order.place))
    }

    fn remove_if_current(&mut self, ticket: ApproachTicket) {
        if self.orders.get(&ticket.actor.object).is_some_and(|order| order.ticket == ticket) {
            self.orders.remove(&ticket.actor.object);
        }
    }

    pub(super) fn requested_motion(&self, ticket: ApproachTicket) -> Option<crate::npc::Motion> {
        self.orders.get(&ticket.actor.object).filter(|order| order.ticket == ticket).map(|order| order.motion)
    }

    /// Lower navigation consumes the issued AP command. This isolated
    /// receiver supports a known interior corridor on the same
    /// resident nav mesh. Do not invent a link or project an off-mesh
    /// actor onto the destination.
    pub(super) fn dispatch(
        &mut self,
        registry: &Registry,
        nav: &crate::nav::Navigation,
        actor: ActorInstance,
        ticket: ApproachTicket,
        from: Vec3,
    ) -> ApproachProgress {
        if ticket.actor != actor {
            return ApproachProgress::Retired;
        }
        if !self.live(registry, actor, ticket) {
            self.remove_if_current(ticket);
            return ApproachProgress::Retired;
        }
        let order = self.orders.get_mut(&actor.object).expect("live scripted AP");
        if !matches!(order.state, ApproachState::Queued) {
            return Self::progress(order);
        }
        let goal = order.place.floor;
        let points = nav.find(from).zip(nav.find(goal)).and_then(|((a, _), (b, q))| {
            if a != b || (nav.meshes[b].id, q) != order.place.polygon || nav.meshes[b].parent.is_some() {
                return None;
            }
            nav.path(from, goal)
        });
        let Some(path) = points.filter(|p| p.last() == Some(&goal)
            && p.iter().all(|point| nav.find(*point).is_some_and(|(m, _)| nav.meshes[m].id == order.place.polygon.0)))
        else {
            self.remove_if_current(ticket);
            return ApproachProgress::Retired;
        };
        order.state = ApproachState::Path(path.into_iter().map(|p| p.to_array()).collect());
        ApproachProgress::Moving
    }

    fn progress(order: &Approach) -> ApproachProgress {
        match order.state {
            ApproachState::Queued => ApproachProgress::Pending,
            ApproachState::Path(_) => ApproachProgress::Moving,
            ApproachState::Terminal(_) => ApproachProgress::AtTerminal,
            ApproachState::GraphPending => ApproachProgress::GraphPending,
            ApproachState::GraphSettled => ApproachProgress::GraphSettled,
        }
    }

    /// Advance through existing nav waypoints with the caller's measured
    /// locomotion budget. An AP cannot invent motion or accept the actor's
    /// position alone as a receipt: its own corridor must reach its goal.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn advance(
        &mut self,
        registry: &Registry,
        nav: &crate::nav::Navigation,
        actor: ActorInstance,
        ticket: ApproachTicket,
        position: &mut [f32; 3],
        yaw: &mut f32,
        distance: f32,
    ) -> ApproachProgress {
        if ticket.actor != actor {
            return ApproachProgress::Retired;
        }
        if !self.live(registry, actor, ticket) {
            self.remove_if_current(ticket);
            return ApproachProgress::Retired;
        }
        let order = self.orders.get_mut(&actor.object).expect("live scripted AP");
        let ApproachState::Path(path) = &mut order.state else { return Self::progress(order); };
        if !distance.is_finite() || distance <= 0. {
            return ApproachProgress::Moving;
        }
        let supported = |p| nav.find(p).is_some_and(|(m, _)| nav.meshes[m].id == order.place.polygon.0);
        if !supported(Vec3::from_array(*position)) || !path.iter().all(|p| supported(Vec3::from_array(*p))) {
            self.remove_if_current(ticket);
            return ApproachProgress::Retired;
        }
        let (mut next_pos, mut next_yaw) = (*position, *yaw);
        let arrived = crate::npc::follow_with_radius(&mut next_pos, &mut next_yaw, path, distance, 0.);
        let point = Vec3::from_array(next_pos);
        if !supported(point) || (arrived && point != order.place.floor) {
            self.remove_if_current(ticket);
            return ApproachProgress::Retired;
        }
        *position = next_pos;
        *yaw = next_yaw;
        if arrived {
            order.state = ApproachState::Terminal(Arrival { actor, handle: ticket.ap, polygon: order.place.polygon, point });
            ApproachProgress::AtTerminal
        } else {
            ApproachProgress::Moving
        }
    }

    /// Transfer exactly once from this lower order to P532. Neither a
    /// submitted packet nor a geometric arrival releases the script.
    pub(super) fn take_graph(
        &mut self,
        registry: &Registry,
        actor: ActorInstance,
        ticket: ApproachTicket,
        has_slot19: bool,
        mode4: Mode4Frame,
    ) -> Option<Slot19> {
        if ticket.actor != actor {
            return None;
        }
        if !self.live(registry, actor, ticket) {
            self.remove_if_current(ticket);
            return None;
        }
        let order = self.orders.get_mut(&actor.object)?;
        let ApproachState::Terminal(arrival) = order.state else { return None; };
        // Preserve the host's already-proven corridor/terminal prerequisite.
        // The original range gate is necessary, never an arrival, and a
        // later ENTER frame cannot be sent backwards to this request.
        let (nav_actor, nav_feedback) = *self.nav_contact.get(&actor.object)?;
        if mode4.ticket != ticket || nav_actor != actor || mode4.actor_root != arrival.point
            || mode4.target_root != order.place.floor
            || mode4.in_short_enter_range(nav_feedback) != Some(true)
        { return None; }
        let mut slot = registry.queue_enter(actor, has_slot19, ticket.ap, Some(arrival))?;
        slot.order_serial = Some(ticket.serial);
        order.state = ApproachState::GraphPending;
        Some(slot)
    }

    /// 22FA64 and 2C9488 observe a published graph head before
    /// 29C8E8 consumes a matching arrival. A pose packet from another
    /// order, even for the same actor and resident AP, is not a receipt.
    /// Keep the HOLD owner alive after one-shot notification.
    pub(super) fn poll_released(
        &mut self,
        registry: &Registry,
        actor: ActorInstance,
        ticket: ApproachTicket,
        slot: &Slot19,
        animator: &crate::anim_state::Machine,
    ) -> Option<ApproachTicket> {
        if ticket.actor != actor || !self.live(registry, actor, ticket) {
            return None;
        }
        let order = self.orders.get_mut(&actor.object)?;
        if matches!(order.state, ApproachState::GraphPending)
            && slot.order_serial == Some(ticket.serial)
            && slot.handle == ticket.ap
            && slot.actor == actor
            && slot.head == Some(HOLD)
            && slot.head_flags & 2 == 0
            && animator.state == HOLD
        {
            order.state = ApproachState::GraphSettled;
            // Native 29940C releases its exact +164 only after
            // the installed HOLD bind and matching +268 completion.
            drop(order.ssc.take());
            Some(ticket)
        } else {
            None
        }
    }
}

/// A matching lower controller in the Stage's real actor presentation.
/// ENTER can produce a local root proposal; HOLD has its own pose
/// receipt. Neither grants authority to alter physical position or SSC.
pub(super) struct PoseOwner {
    ticket: ApproachTicket,
    slot: Slot19,
    entry: Option<EntryPose>,
}

impl Approaches {
    fn owns_bound_hold(
        &self,
        registry: &Registry,
        actor: ActorInstance,
        ticket: ApproachTicket,
        slot: &Slot19,
        animator: &crate::anim_state::Machine,
    ) -> bool {
        self.owns_bound_head(registry, actor, ticket, slot, animator, HOLD) && slot.head_flags & 2 == 0
    }

    fn owns_bound_head(
        &self,
        registry: &Registry,
        actor: ActorInstance,
        ticket: ApproachTicket,
        slot: &Slot19,
        animator: &crate::anim_state::Machine,
        head: u32,
    ) -> bool {
        self.live(registry, actor, ticket)
            && self.orders.get(&actor.object).is_some_and(|order| {
                matches!(order.state, ApproachState::GraphPending)
                    || (head == HOLD && matches!(order.state, ApproachState::GraphSettled))
            })
            && slot.actor == actor && slot.handle == ticket.ap && slot.order_serial == Some(ticket.serial)
            && slot.head == Some(head) && animator.state == head
    }

    pub(super) fn retire_actor(&mut self, actor: u32) {
        self.orders.remove(&actor);
        self.offers.remove(&actor);
        self.nav_contact.remove(&actor);
    }

    pub(super) fn reset(&mut self) {
        self.orders.clear();
        self.offers.clear();
        self.nav_contact.clear();
    }
}

/// Only the in-range part of original 93448 -> 46A98 clock 1.
///
/// The original boot frame profiles expose 30/50 Hz; take the common
/// unclamped interval for this lane, not a made-up new clock limit.
/// On gaps, pause, non-default rate/fixed-step policy, or mismatched
/// sample clocks keep all ordinary processing unchanged and don't
/// publish an AP witness. No position, NAV contact, or SSC is stored.
const COMMON_UNCLAMPED_SECONDS: f32 = 1.0 / 50.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct ClockSample {
    epoch: u64,
    frame: f64,
    seconds: f32,
}

#[derive(Default)]
pub(super) struct FrameClock {
    epoch: u64,
    sample: Option<ClockSample>,
}

impl FrameClock {
    pub(super) fn clear(&mut self) { self.sample = None; }

    pub(super) fn open(&mut self, start: f64, frame: f64, wall: f64,
        input: f32, graph: f32, rate: f32,
    ) {
        self.clear();
        if !(input > 0. && input <= COMMON_UNCLAMPED_SECONDS) || rate != 1. || graph != input
            || !start.is_finite() || !frame.is_finite() || !(frame > start)
            // The independent wall-sample subtraction is f64. A rounded
            // f32 tick must reflect that same interval, not a stale 16ms,
            // the host's 100ms cap, or a skipped loader/pause frame.
            || wall as f32 != input || ((frame-start) as f32 - graph).abs() > 1e-7
        { return; }
        self.epoch = self.epoch.checked_add(1).expect("NPC clock frame serial overflow");
        self.sample = Some(ClockSample { epoch:self.epoch, frame, seconds:graph });
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct ActorPoseFrame {
    clock: ClockSample,
    actor: ActorInstance,
    drawable: u32,
}

/// Actual hosted external writers; this is only a clock/pose-admission
/// guard. A missing hosted attachment is not an original 3E188 decision,
/// unfilled dynamic-collision census, or EC3730 +220 root authority.
pub(super) fn observed_stage_frame(
    stage: &super::Stage, npc: &super::Npc, graph_seconds: f32,
) -> Option<ActorPoseFrame> {
    let clock = stage.scripted_ap_clock.sample?;
    let actor = active_rescuer(stage, npc)?;
    let agent = stage.agents.get(actor.object)?;
    if clock.frame != stage.now || clock.seconds != graph_seconds
        || !ordinary_root_source(stage, actor.object, agent)
    { return None; }
    Some(ActorPoseFrame { clock, actor, drawable:npc.entity })
}

fn ordinary_root_source(stage: &super::Stage, object: u32, agent: &crate::npc::Agent) -> bool {
    stage.spawners.get(&object).is_some_and(|source| source.parent.is_none())
        && agent.cine_walk.is_none() && agent.config.cine_ap == 0
        && !stage.agent_platform_frames.contains_key(&object) && !stage.agent_boarded.contains_key(&object)
        && !stage.passenger_fall.contains_key(&object) && !stage.held_frames.contains_key(&object)
        && !stage.frozen_nonphysical_bindings.contains(&object) && !stage.predicted_bindings.contains(&object)
}

fn active_rescuer(stage: &super::Stage, npc: &super::Npc) -> Option<ActorInstance> {
    (!npc.guardian && stage.entities.get(&npc.name).is_some_and(|entities| entities.contains(&npc.entity)))
        .then(|| ordinary_rescuer(stage, npc.name)).flatten()
}

fn ordinary_rescuer(stage: &super::Stage, object: u32) -> Option<ActorInstance> {
    if !stage.spawners.get(&object).is_some_and(|s| s.process_type == sid("Rescuer")) { return None; }
    ordinary_unbound_actor(stage, object)
}

fn ordinary_unbound_actor(stage: &super::Stage, object: u32) -> Option<ActorInstance> {
    let generation = stage.binding_generations.get(&object).copied().unwrap_or_default();
    let npc_live = super::World::npc(stage, object) == Some(false) && stage.visible.contains(&object);
    let ordinary = stage.agents.get(object).is_some_and(|a| !a.defunct && !a.grappled
        && a.order.is_none() && a.bound.is_none());
    let no_override = !stage.animations.contains_key(&object)
        && !stage.npc_script_navigation_held(ActorInstance { object, generation })
        && !stage.buddy_traversals.contains_key(&object)
        && !stage.rear_terminal.contains_key(&object)
        && !stage.scripted_deaths.contains_key(&object);
    (npc_live && ordinary && no_override).then_some(ActorInstance { object, generation })
}

fn stock_primary_scope(stage: &super::Stage, actor: ActorInstance, agent: &crate::npc::Agent) -> bool {
    // Restrict to hosted stock idle. The original 1A408C/2C3C6C
    // timed NAV suppression has no proven producer in Stage.
    agent.speed == 0. && !agent.in_combat() && agent.patrol.is_none() && agent.entry_patrol.is_none()
        && !stage.scripted_ap_routes.orders.contains_key(&actor.object)
        && stage.spawners.get(&actor.object).is_some_and(|s| !s.properties.iter().any(|(k,_)| *k==0x7e8c_1423))
        && stage.scripted_ap_contact_sources.ordinary_body_faction(actor)
            .is_some_and(|faction| agent.faction == Some(u32::from(faction)))
}

/// Current ordinary body publication is independent of the private
/// selection revision and does not stand in for a complete contact row.
pub(super) fn observed_primary_body(stage: &super::Stage, actor: ActorInstance) -> Option<NpcPrimaryBody> {
    let clock = stage.scripted_ap_clock.sample.filter(|s| s.frame == stage.now)?;
    let observation = stage.scripted_ap_contact_sources.primary_body.get(&actor.object)?;
    let agent = stage.agents.get(actor.object)?;
    (observation.actor == actor && observation.clock == clock
        && ordinary_unbound_actor(stage, actor.object) == Some(actor)
        && narrow_nav_owner(agent) && ordinary_root_source(stage, actor.object, agent)
        && stock_primary_scope(stage, actor, agent) && observation.body.centre == agent.position
        && agent.faction == Some(observation.body.faction.into())).then_some(observation.body)
}

/// The synchronous reader checks the live private owner and registration
/// again. No old frame, reselection, alias or reloaded mesh may lend +16.
fn observed_primary_attachment(stage: &super::Stage, actor: ActorInstance) -> Option<PrimaryAttachment> {
    let clock = stage.scripted_ap_clock.sample.filter(|s| s.frame == stage.now)?;
    let row = stage.scripted_ap_contact_sources.primary_attachment.get(&actor.object)?;
    let body = observed_primary_body(stage, actor)?;
    let selected = stage.npc_nav_controllers.observed_selection(row.ticket, clock.epoch, body.centre)?;
    if row.actor != actor || row.clock != clock || selected.resident != row.attachment.mesh
        || stage.navigation.contact_resident(stage.navigation.meshes.len().checked_sub(1)?)
            != Some(row.resident_scope_tail)
        || row.attachment.mesh.is_some_and(|resident|
            !(0..stage.navigation.meshes.len()).any(|i| stage.navigation.contact_resident(i) == Some(resident)))
    { return None; }
    Some(row.attachment)
}

fn observed_ordinary_primary(stage: &super::Stage, actor: ActorInstance) -> Option<OrdinaryPrimaryRow> {
    // Lease certifies the ordinary type, but not this frame's lead.
    let roster = &stage.scripted_ap_contact_sources;
    if roster.ordinary_body_faction(actor).is_none()
        || !roster.primary_body.get(&actor.object)?.unshifted_lead
    { return None; }
    let attachment = observed_primary_attachment(stage, actor)?;
    let body = observed_primary_body(stage, actor)?;
    Some(OrdinaryPrimaryRow { owner: actor, mesh: attachment.mesh,
        face_policy: attachment.face_policy, body })
}

impl OrdinaryPrimaryRow {
    fn matches_soldier_body(self, owner: ActorInstance, mesh: Option<ResidentContactMesh>,
        centre: Vec3, radius: f32, lead: f32) -> bool {
        self.owner == owner && self.body.faction == 2 && self.mesh == mesh
            && self.body.centre == centre.to_array() && self.body.radius == radius && lead == 0.
    }

    fn foreign_circle(self, requester: ActorInstance, mesh: ResidentContactMesh,
        relations: crate::nav::local_contact::ActorNavRelations)
        -> Option<Option<crate::nav::local_contact::ActorCircle>>
    {
        if self.owner == requester || self.mesh != Some(mesh) { return Some(None); }
        if !relations.permits_rescuer_candidate(self.body.faction.into())? { return Some(None); }
        // Same-mesh only. +26/02 alternate resident mode is deliberately
        // not a consumer of this unlinked same-face subset.
        Some(Some(crate::nav::local_contact::ActorCircle::Primary {
            centre: self.body.centre.into(), radius: self.body.radius,
        }))
    }
}

/// The actual lower intake enumerates owned publications, not actors
/// whose positions happen to project onto the requested NAV. Missing or
/// stale producers remain unobserved, not evidence of a detached row.
fn visit_ordinary_primaries(stage: &super::Stage, mesh: ResidentContactMesh,
    mut seen: impl FnMut(OrdinaryPrimaryRow)) -> OrdinaryPrimaryCut {
    let mut cut = OrdinaryPrimaryCut::default();
    let roster = &stage.scripted_ap_contact_sources;
    let registered = roster.rescuer.values().map(|source| source.actor)
        .chain(roster.soldier.values().map(|source| source.actor));
    for actor in registered {
        let Some(row) = observed_ordinary_primary(stage, actor) else {
            cut.unobserved += 1;
            continue;
        };
        match row.mesh {
            None => cut.detached += 1,
            Some(attached) if attached == mesh => cut.same_resident += 1,
            Some(_) => cut.other_resident += 1,
        }
        seen(row);
    }
    cut
}

pub(super) fn rescuer_secondary_birth_mode(spawn: &super::SpawnerRecord) -> Option<u8> {
    let mode = match spawn.properties.iter().find(|(k,_)| *k == 0x1d91_f3e7) {
        None => return Some(0), // Rescuer +1CC returns 0.
        Some((_, crate::ss::Property::Str(s))) => sid(s),
        Some((_, crate::ss::Property::Sid(s))) => *s,
        _ => return None,
    };
    match mode { 0x3a73_d108 => Some(0), 0xba0e_8f3d => Some(1),
        0x4651_23bf => Some(2), _ => None }
}

pub(super) fn secondary_task_override(rt: &crate::ss::Runtime) -> Option<bool> {
    rt.inner.task?; // only the current registered story graph is an authority
    rt.inner.tasks.named_subnode_open(&rt.dc, sid("shambhala-sham-courtyard-combat")).ok()
}

fn stock_secondary_scope(agent: &crate::npc::Agent) -> bool {
    // The ordinary no-selected-skill lane. The PS3 1CE474 selector
    // can populate +26D0; do not infer absent for active arbitration.
    agent.combat_behavior == 0 && agent.contacts.is_empty()
        && agent.knowledge == crate::npc::KNOWLEDGE_UNAWARE && agent.prefer_target.is_none()
}

fn current_secondary_radius(birth: SecondaryContactBirth, agent: &crate::npc::Agent,
    task_override: Option<bool>) -> Option<f32> {
    if birth.request_revision != agent.contact_demeanor_revision() || agent.anim_gunout.is_some() {
        return None; // ordinary slot0 animation commit is not hosted
    }
    match birth.effective_mode? {
        0 | 1 => Some(1.5), // the named override cannot change this value
        2 => Some(if task_override? { 1.5 } else { 5. }),
        _ => None,
    }
}

fn observed_ordinary_secondary(stage: &super::Stage, actor: ActorInstance) -> Option<OrdinarySecondaryRow> {
    let roster = &stage.scripted_ap_contact_sources;
    let sample = roster.secondary_live.get(&actor.object)?;
    let birth = *roster.secondary_birth.get(&actor.object)?;
    let agent = stage.agents.get(actor.object)?;
    let body = observed_primary_body(stage, actor)?;
    let now = stage.scripted_ap_clock.sample?;
    if sample.row.owner != actor || birth.actor != actor || sample.clock != now
        || body.centre != sample.row.centre || body.faction != sample.row.faction
        || sample.task_override != stage.npc_contact_secondary_override
        || !stock_secondary_scope(agent)
        || current_secondary_radius(birth, agent, sample.task_override) != Some(sample.row.radius)
        || observed_primary_attachment(stage, actor)?.mesh != sample.row.mesh
    { return None; }
    Some(sample.row)
}

impl OrdinarySecondaryRow {
    fn foreign_circle(self, requester: ActorInstance, mesh: ResidentContactMesh,
        relations: crate::nav::local_contact::ActorNavRelations)
        -> Option<Option<crate::nav::local_contact::ActorCircle>>
    {
        if self.owner == requester || self.mesh != Some(mesh)
            || !relations.permits_rescuer_candidate(self.faction.into())?
        { return Some(None); }
        Some(Some(crate::nav::local_contact::ActorCircle::Separation {
            centre: self.centre.into(), radius: self.radius,
        }))
    }
}

fn visit_ordinary_secondaries(stage: &super::Stage, mesh: ResidentContactMesh,
    mut seen: impl FnMut(OrdinarySecondaryRow)) -> OrdinarySecondaryCut {
    let mut cut = OrdinarySecondaryCut::default();
    for source in stage.scripted_ap_contact_sources.rescuer.values() {
        if source.registration_kinds[2] != 2 { cut.not_registered += 1; continue; }
        let Some(row) = observed_ordinary_secondary(stage, source.actor) else {
            cut.unobserved += 1;
            continue;
        };
        match row.mesh {
            None => cut.detached += 1,
            Some(attached) if attached == mesh => cut.same_resident += 1,
            Some(_) => cut.other_resident += 1,
        }
        seen(row);
    }
    cut
}

/// Publish only after the ordinary Actor/Agent update. Native 1B0150
/// sees the current actor+192 after the positive 46938/physics phase;
/// a clock sample or a plausible live position by itself is not that
/// producer. The approved Stage lane deliberately refuses outside
/// root owners rather than mapping their world physics to this update.
pub(super) fn finish_agent_steps(stage: &mut super::Stage, seconds: f32,
    stepped: impl Iterator<Item=(u32, Option<[f32; 3]>)>) {
    let Some(clock) = stage.scripted_ap_clock.sample
        .filter(|s| s.frame == stage.now && s.seconds == seconds) else { return; };
    for (object, prior_root) in stepped {
        let Some(actor) = ordinary_unbound_actor(stage, object) else { continue; };
        let Some(agent) = stage.agents.get(object)
            .filter(|a| narrow_nav_owner(a) && ordinary_root_source(stage, object, a)) else { continue; };
        let stock_idle = stock_primary_scope(stage, actor, agent);
        let mut stable_attachment = None;
        let stock_soldier = stock_idle
            && stage.scripted_ap_contact_sources.ordinary_body_faction(actor) == Some(2);
        if (stock_soldier || stage.spawners.get(&object).is_some_and(|s| s.process_type == sid("Rescuer")))
            && let Some(ticket) = stage.npc_nav_controllers.ticket(actor) {
            stage.npc_nav_controllers.finish_agent_step(ticket, clock.epoch, agent.position);
            // 1B0614 2AE400 writes +16 before 1B0624 2C6BC4.
            // The verified ordinary idle consumer has no queued path;
            // this does not produce an AP result or creature motion.
            if stock_idle && (stock_soldier || agent.archetype == super::sid("rescuer"))
                && let Some(last) = stage.navigation.meshes.len().checked_sub(1)
                    .and_then(|i| stage.navigation.contact_resident(i))
                && let Some(selected) = stage.npc_nav_controllers.select_after_agent_step(
                    ticket, clock.epoch, agent.position, &stage.navigation)
            {
                let roster = &mut stage.scripted_ap_contact_sources;
                // 1BBFD0 samples the last primary publication, not
                // the pending private face query. These are separate
                // PS3 callbacks. Only where either relative order is
                // equivalent do we model them at this shared boundary.
                let previous = match roster.primary_attachment.get(&object) {
                    None => Some(None), // native primary allocation starts null
                    Some(old) if old.actor == actor && old.clock.epoch < clock.epoch
                        && old.resident_scope_tail == last => Some(old.attachment.mesh),
                    _ => None,
                };
                if previous == Some(selected.resident) { stable_attachment = previous; }
                roster.publish_primary_attachment(actor, clock, ticket, last, selected);
            }
        }
        if stock_idle {
            let roster = &mut stage.scripted_ap_contact_sources;
            roster.publish_ordinary_primary(actor, clock, agent, prior_root);
            // Effective birth slot0 only, and no admitted skill or
            // script/pose that might own the native +26D0 overlay.
            roster.secondary_live.remove(&object);
            if let Some(mesh) = stable_attachment
                && stock_secondary_scope(agent) && agent.position.iter().all(|x| x.is_finite())
                && prior_root == Some(agent.position)
                && let Some(&birth) = roster.secondary_birth.get(&object)
                    .filter(|birth| birth.actor == actor)
                && let Some(radius) = current_secondary_radius(birth, agent, stage.npc_contact_secondary_override)
            {
                roster.secondary_live.insert(object, SecondaryContactFrame { clock,
                    task_override: stage.npc_contact_secondary_override,
                    row: OrdinarySecondaryRow { owner: actor, mesh, centre: agent.position, faction: 1, radius },
                });
            }
        }
    }
}

#[cfg(test)]
pub(super) fn private_selection_input_for_test(stage: &super::Stage, actor: ActorInstance,
    seconds:f32, root:[f32;3]) -> Option<super::npc_nav_controller::SelectionInput> {
    let sample=stage.scripted_ap_clock.sample.filter(|s|s.frame==stage.now && s.seconds==seconds)?;
    stage.npc_nav_controllers.post_agent_selection_input(stage.npc_nav_controllers.ticket(actor)?,sample.epoch,root)
}

#[cfg(test)]
pub(super) fn controlled_private_selection_refuses_parent(stage: &mut super::Stage, actor:ActorInstance,
    seconds:f32, root:[f32;3]) -> bool {
    let sample=stage.scripted_ap_clock.sample.filter(|s|s.frame==stage.now && s.seconds==seconds).unwrap();
    let ticket=stage.npc_nav_controllers.ticket(actor).unwrap();
    stage.npc_nav_controllers.finish_agent_step(ticket,sample.epoch,root);
    stage.npc_nav_controllers.post_agent_selection_input(ticket,sample.epoch,root).is_none()
}

/// Initial navigation arrival and independent HOLD-pose admission.
/// An unrelated root movement retires this static witness.
fn still_at_terminal(stage: &super::Stage, actor: ActorInstance, slot: &Slot19) -> bool {
    slot.matches(&stage.scripted_aps, actor) && still_owns_lower_scope(stage, actor, slot)
        && stage.agents.get(actor.object).is_some_and(|agent|
            slot.terminal_root.abs_diff_eq(Vec3::from_array(agent.position), 2e-5))
}

fn still_owns_lower_scope(stage: &super::Stage, actor: ActorInstance, slot: &Slot19) -> bool {
    slot.owned_lower.is_none_or(|(private, residence)| {
        stage.npc_nav_controllers.ticket(actor) == Some(private)
            && residence_for_ap(stage, slot.handle) == Some(residence)
    })
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct EntryResidence {
    index: usize,
    mesh: ResidentContactMesh,
}

fn entry_residence(stage: &super::Stage, slot: &Slot19) -> Option<EntryResidence> {
    residence_for_ap(stage, slot.handle)
}

fn residence_for_ap(stage: &super::Stage, handle: Handle) -> Option<EntryResidence> {
    let place = stage.scripted_aps.placement(handle)?;
    let (index, face) = stage.navigation.find(place.floor)?;
    let mesh = stage.navigation.contact_resident(index)?;
    ((mesh.mesh, face) == place.polygon).then_some(EntryResidence { index, mesh })
}

#[derive(Clone, Copy)]
struct PublishedRoot {
    frame: f64,
    phase: f32,
    residence: EntryResidence,
    position: Vec3,
    yaw: f32,
}

/// ENTER can advance only its own previously published transform.
/// An outside move, NAV re-login, or new model cannot inherit it.
fn owns_entry_transform(stage: &super::Stage, actor: ActorInstance, watch: &PoseOwner, drawable: u32) -> bool {
    let Some(entry) = watch.entry.as_ref().filter(|entry| entry.drawable == drawable) else { return false; };
    let Some(last) = entry.published else { return still_at_terminal(stage, actor, &watch.slot); };
    still_owns_lower_scope(stage, actor, &watch.slot)
        && entry_residence(stage, &watch.slot) == Some(last.residence)
        && stage.agents.get(actor.object).is_some_and(|agent| {
            Vec3::from_array(agent.position) == last.position && agent.yaw == last.yaw
        })
}

/// Explicit lower-module admission. No live session calls this
/// until it can witness the same ordinary locomotion/controller
/// scope. Placed data alone does not offer an SSC waiter.
#[allow(dead_code)]
pub(super) fn offer_script_entry(
    stage: &mut super::Stage, npc: &super::Npc, handle: Handle,
    graph: &crate::anim_tree::Graph, clips: &HashMap<u32, crate::player::ClipInfo>,
    occupancy: ContactObstacleState<'_>,
) -> bool {
    if !matches!(occupancy, ContactObstacleState::ObservedRecords(0)) { return false; }
    let Some(actor) = active_rescuer(stage, npc) else { return false; };
    let Some(residence) = residence_for_ap(stage, handle) else { return false; };
    let Some(ap) = stage.scripted_aps.resolve(handle) else { return false; };
    let Some(time) = npc.animator.scripted_ap_sprint_sample() else { return false; };
    let Some(agent) = stage.agents.get(actor.object) else { return false; };
    if graph.module != sid("anim-npc") || ap.approach != Some(crate::npc::Motion::Sprint)
        || agent.config.skills & 4 == 0 || stage.agent_boarded.contains_key(&actor.object)
        || !stage.spawners.get(&actor.object).is_some_and(|s| s.parent.is_none())
        || !stage.navigation.find(agent.position.into()).is_some_and(|(m, _)| m == residence.index)
        || ![ap.entry, ap.hold, sid("res-sprint-no-gun")].into_iter().all(|id| clips.contains_key(&id))
        || !stage.now.is_finite()
    { return false; }
    stage.scripted_ap_routes.offers.insert(actor.object, EntryOffer { actor, handle, origin: agent.position,
        sprint: SprintObservation { drawable: npc.entity, time, frame: stage.now, residence } });
    true
}

pub(super) fn begin_script_entry(
    stage: &mut super::Stage, who: u32, ap: u32, ssc: Option<crate::ss::ScriptedApCompletion>,
) -> Option<ApproachTicket> {
    let object = stage.party_actor(who);
    let offer = *stage.scripted_ap_routes.offers.get(&object)?;
    let agent = stage.agents.get(object)?;
    if agent.defunct || agent.grappled || agent.order.is_some() || agent.bound.is_some()
        || stage.binding_generations.get(&object).copied().unwrap_or_default() != offer.actor.generation
        || stage.now != offer.sprint.frame || agent.position != offer.origin
        || stage.scripted_aps.current(ap)? != offer.handle
        || residence_for_ap(stage, offer.handle)? != offer.sprint.residence
        || !stage.visible.contains(&object)
        || !stage.entities.get(&object).is_some_and(|ids| ids.contains(&offer.sprint.drawable))
        || stage.animations.contains_key(&object) || stage.agent_boarded.contains_key(&object)
        || stage.buddy_traversals.contains_key(&object) || stage.rear_terminal.contains_key(&object)
        || stage.scripted_deaths.contains_key(&object)
    { return None; }
    stage.scripted_ap_routes.offers.remove(&object);
    let ticket = stage.scripted_ap_routes.issue(&stage.scripted_aps, offer.actor, true, offer.handle)?;
    let order = stage.scripted_ap_routes.orders.get_mut(&object)?;
    order.ssc = ssc;
    order.sprint = Some(offer.sprint);
    stage.scripted_ap_poses.remove(&object);
    Some(ticket)
}

/// 1B3030 -> ScriptSkill::29D030 -> 29D898/29BB6C publishes the
/// lower mailbox during NPC dispatch, after SSC has installed its
/// pending operation. This deliberately does not advance the clock,
/// choose a corridor, move the actor or finish an SSC receiver.
pub(super) fn dispatch_stage_requests(
    stage: &mut super::Stage, npcs: &[super::Npc], banks: &RuntimeBanks,
    scheduled: &[u32], seconds: f32, drake_dead: bool,
) {
    if drake_dead || stage.scripted_ap_routes.orders.is_empty() { return; }
    for name in scheduled {
        let Some(order) = stage.scripted_ap_routes.orders.get(name) else { continue; };
        if !matches!(order.state, ApproachState::Queued)
            || order.mailbox.is_some() || order.active_nav.is_some()
        { continue; }
        let Some(sprint) = order.sprint else { continue; };
        let ticket = order.ticket;
        let Some(npc) = npcs.iter().find(|n| n.name == *name && n.entity == sprint.drawable) else { continue; };
        let Some(owner_frame) = observed_stage_frame(stage, npc, seconds) else { continue; };
        let Some(agent) = stage.agents.get(*name) else { continue; };
        let Some((definition, _, _)) = stage.combat.as_ref().and_then(|c| c.npc_weapon(agent.archetype))
        else { continue; };
        // 1CAB78 searches in slot order. These resident Rescuer rows
        // have ScriptSkill at slot 2 and neither preceding skill. The
        // higher-numbered mask is not the binding-only Ice Cave mask.
        if owner_frame.actor != ticket.actor || owner_frame.clock.frame < sprint.frame
            || definition.granted_skills & 7 != 4 || agent.config.skills & 7 != 4
            || agent.hit_points <= 0. || agent.ap.is_some() || agent.ordinary_ap.is_some()
            || agent.buddy.is_some() || agent.movement_skill().is_some()
        { continue; }
        if !stage.scripted_ap_routes.live(&stage.scripted_aps, owner_frame.actor, ticket) {
            // 29BB6C's rejected weak AP retires the incumbent receiver,
            // but leaves the lower controller and any newer command alone.
            stage.scripted_ap_routes.remove_if_current(ticket);
            continue;
        }
        if residence_for_ap(stage, ticket.ap) != Some(sprint.residence)
            || !banks.owns_request(npc, ticket.ap, sprint.residence.mesh)
        { continue; }
        let Some(private_query) = stage.npc_nav_controllers.ticket(owner_frame.actor) else { continue; };
        stage.scripted_ap_routes.orders.get_mut(name).expect("current lower request").mailbox =
            Some(NavMailbox { ticket, private_query, owner_frame, residence: sprint.residence });
    }
}

/// 1AB490 -> 2CC708 -> 2CC628 -> 2CBAB0: the lower component's
/// separate evaluation retires the pending mailbox and takes active
/// ownership. It does not run the PPU search, pick a precomputed route,
/// or start foot motion. A new frame is required because the host
/// manager emits the mailbox after this phase of each Step.
pub(super) fn dequeue_stage_navigation(
    stage: &mut super::Stage, npcs: &[super::Npc], banks: &RuntimeBanks, seconds: f32,
) {
    if stage.scripted_ap_routes.orders.is_empty() { return; }
    for npc in npcs {
        let Some(order) = stage.scripted_ap_routes.orders.get(&npc.name) else { continue; };
        let Some(packet) = order.mailbox else {
            if let Some(active) = order.active_nav {
                let sample = match active.phase {
                    // DirectionOnly's entry receipt is never a fresh
                    // phase-2 Body. Its downstream controller isn't
                    // implemented, so neither issue nor read it again.
                    LowerOrdinaryPhase::DirectionOnly(_) if !has_current_direction_mode(stage, npc, seconds) => None,
                    _ => read_nav_sample(stage, npc, order.nav_plan, order.nav_local, seconds),
                };
                let (intent, next_phase) = if banks.owns_request(npc, active.packet.ticket.ap, active.packet.residence.mesh) {
                    (
                        sample.and_then(|s| prepare_ordinary_steering(stage, order, s)),
                        sample.and_then(|s| accept_ordinary_direction_mode(stage, npc, order, active, s)),
                    )
                } else { (None, None) };
                let order = stage.scripted_ap_routes.orders.get_mut(&npc.name).expect("active lower request");
                if let Some(live) = order.active_nav.as_mut().filter(|v| v.packet.ticket == active.packet.ticket) {
                    order.nav_readiness = sample.filter(|out| out.direction != Vec3::ZERO);
                    if let Some(receipt) = intent {
                        // 2CB570 publishes the one request before a later
                        // controller may consume a mode-2 local result.
                        live.phase = if receipt.intent.enabled { LowerOrdinaryPhase::Run } else { LowerOrdinaryPhase::Stand };
                        order.nav_steering = Some(receipt);
                    } else if let Some(phase) = next_phase {
                        live.phase = phase;
                    }
                }
            }
            continue;
        };
        if packet.owner_frame.drawable != npc.entity || !matches!(order.state, ApproachState::Queued) { continue; }
        let Some(current) = observed_stage_frame(stage, npc, seconds) else { continue; };
        if current.actor != packet.ticket.actor || current.clock.epoch <= packet.owner_frame.clock.epoch
            || stage.npc_nav_controllers.ticket(current.actor) != Some(packet.private_query)
            || !stage.agents.get(npc.name).is_some_and(narrow_nav_owner)
        { continue; }
        if !stage.scripted_ap_routes.live(&stage.scripted_aps, current.actor, packet.ticket) {
            stage.scripted_ap_routes.remove_if_current(packet.ticket);
            continue;
        }
        if residence_for_ap(stage, packet.ticket.ap) != Some(packet.residence)
            || !banks.owns_request(npc, packet.ticket.ap, packet.residence.mesh)
        { continue; }
        let order = stage.scripted_ap_routes.orders.get_mut(&npc.name).expect("current queued AP");
        order.mailbox = None;
        order.active_nav = Some(ActiveNav { packet, reference: order.place.requested, phase: LowerOrdinaryPhase::SeekLocal });
    }
}

/// 1B0150 runs after its root update; 2AE400 takes actor+192 and
/// 2C6BC4 supplies that live position to the path prefix. Observe the
/// host's actual post-step Agent root at the analogous boundary. Only
/// the proven same-resident/same-interior-face intake is supported.
fn narrow_nav_owner(agent: &crate::npc::Agent) -> bool {
    agent.ap.is_none() && agent.ordinary_ap.is_none() && agent.buddy.is_none()
        && agent.movement_skill().is_none() && agent.hit_points > 0.
}

fn observe_nav_geometry(stage: &super::Stage, npc: &super::Npc, active: ActiveNav, seconds: f32) -> Option<NavGeometry> {
    let current = observed_stage_frame(stage, npc, seconds)?;
    let ticket = active.packet.ticket;
    let residence = active.packet.residence;
    if current.actor != ticket.actor || current.drawable != active.packet.owner_frame.drawable
        || stage.npc_nav_controllers.ticket(current.actor) != Some(active.packet.private_query)
        || !stage.scripted_ap_routes.live(&stage.scripted_aps, current.actor, ticket)
        || residence_for_ap(stage, ticket.ap)? != residence
    { return None; }
    let agent = stage.agents.get(ticket.actor.object).filter(|a| narrow_nav_owner(a))?;
    let selection = stage.npc_nav_controllers.post_agent_selection_input(
        active.packet.private_query, current.clock.epoch, agent.position)?;
    let origin = Vec3::from_array(selection.physical);
    let private_reference_point = Vec3::from_array(selection.reference);
    if !active.reference.is_finite() { return None; }
    let face = stage.scripted_aps.placement(ticket.ap)?.polygon.1;
    let interior = |at| {
        let mut found = stage.navigation.meshes.iter().enumerate()
            .filter_map(|(i, mesh)| mesh.find(at).map(|p| (i, p)));
        found.next() == Some((residence.index, face)) && found.next().is_none()
    };
    if !interior(origin) || !interior(private_reference_point) || !interior(active.reference) { return None; }
    Some(NavGeometry { origin, private_reference_point, reference: active.reference, mesh: residence.mesh,
        polygon: face, contact_sources: stage.scripted_ap_contact_sources.for_query(current.actor),
        private_query: active.packet.private_query, ticket, current })
}

fn local_planner_nodes(stage: &super::Stage, input: NavGeometry) -> Option<[Vec3; 2]> {
    // 1CF7A8 may set a distinct clearance from the concrete spawn.
    let spawner = stage.spawners.get(&input.ticket.actor.object)?;
    if spawner.process_type != sid("Rescuer") || spawner.properties.iter().any(|(k, _)| *k == 0x7e8c_1423) {
        return None;
    }
    let nodes = [input.origin, input.reference];
    crate::nav::local_contact::same_ordinary_face(&stage.navigation, input.mesh, input.polygon, nodes)?;
    Some(nodes)
}

fn sample_nav_cut(stage: &super::Stage, geometry: NavGeometry, phase: NavCutPhase) -> Option<NavPlanningInput> {
    let contact_cut = OpenSynchronousContactCut::observe(stage, geometry.current.actor, geometry.mesh);
    if phase == NavCutPhase::ActualPostProp && (!contact_cut.objects.after_pose_pass
        || contact_cut.objects.pending_known_refreshes != 0 || contact_cut.objects.anchor_not_published != 0
        || contact_cut.relation_header.is_none())
    { return None; }
    Some(NavPlanningInput { geometry, phase, contact_cut })
}

fn observe_nav_input(stage: &super::Stage, npc: &super::Npc, active: ActiveNav, seconds: f32,
    phase: NavCutPhase) -> Option<NavPlanningInput> {
    sample_nav_cut(stage, observe_nav_geometry(stage, npc, active, seconds)?, phase)
}

fn observe_nav_prefix(stage: &super::Stage, npc: &super::Npc, seconds: f32) -> Option<PendingNavPrefix> {
    let order = stage.scripted_ap_routes.orders.get(&npc.name)?;
    let active = order.active_nav?;
    if active.packet.owner_frame.drawable != npc.entity || !matches!(order.state, ApproachState::Queued) {
        return None;
    }
    let geometry = observe_nav_geometry(stage, npc, active, seconds)?;
    Some(PendingNavPrefix { geometry, nodes: local_planner_nodes(stage, geometry) })
}

/// Ordinary root and 2C6BC4 plan still belong to the early post-Agent
/// phase. Never read the earlier object store or publish a local result here.
pub(super) fn capture_stage_navigation_prefix(stage: &mut super::Stage, npcs: &[super::Npc], seconds: f32) {
    if stage.scripted_ap_routes.orders.is_empty() { return; }
    // Clear before sampling, including previous bindings/drawables.
    for order in stage.scripted_ap_routes.orders.values_mut() {
        order.nav_prefix = None;
        if order.active_nav.is_some() && matches!(order.state, ApproachState::Queued) {
            order.nav_input = None;
            order.nav_plan = None;
            order.nav_local = None;
        }
    }
    for npc in npcs {
        if let Some(prefix) = observe_nav_prefix(stage, npc, seconds) {
            stage.scripted_ap_routes.orders.get_mut(&npc.name)
                .expect("observed AP prefix").nav_prefix = Some(prefix);
        }
    }
}

/// Do not move the prop pass before scripts, animation or physics. At
/// its actual existing publication point, revalidate the one-shot early
/// prefix and only now read the same-frame known subset of the table.
pub(super) fn finish_stage_navigation_after_props(stage: &mut super::Stage, npcs: &[super::Npc], seconds: f32) {
    stage.sync_prop_activity();
    ordinary_support::queue_support_after_props(stage, npcs, seconds);
    if stage.scripted_ap_routes.orders.is_empty() { return; }
    for npc in npcs {
        let Some(order) = stage.scripted_ap_routes.orders.get_mut(&npc.name) else { continue; };
        if order.nav_prefix.is_none_or(|prefix| prefix.geometry.current.drawable != npc.entity) { continue; }
        let Some(prefix) = order.nav_prefix.take() else { continue; };
        let Some(live) = observe_nav_prefix(stage, npc, seconds) else { continue; };
        if live.geometry != prefix.geometry || live.nodes != prefix.nodes { continue; }
        let Some(input) = sample_nav_cut(stage, prefix.geometry, NavCutPhase::ActualPostProp) else { continue; };
        let order = stage.scripted_ap_routes.orders.get_mut(&npc.name).expect("current owned AP");
        order.nav_input = Some(input);
        order.nav_plan = prefix.nodes.map(|nodes| NavPlan { nodes, intake: input });
    }
    // No delayed consumption for a drawable that vanished mid-frame.
    for order in stage.scripted_ap_routes.orders.values_mut() { order.nav_prefix = None; }
}

/// Older calibrated isolated witnesses explicitly own their own table.
/// They cannot be selected by either real Stage phase.
#[cfg(test)]
pub(super) fn observe_stage_navigation(stage: &mut super::Stage, npcs: &[super::Npc], seconds: f32) {
    for npc in npcs {
        let Some(order) = stage.scripted_ap_routes.orders.get(&npc.name) else { continue; };
        let Some(active) = order.active_nav else { continue; };
        if active.packet.owner_frame.drawable != npc.entity || !matches!(order.state, ApproachState::Queued) {
            continue;
        }
        let received = observe_nav_prefix(stage, npc, seconds).and_then(|prefix|
            sample_nav_cut(stage, prefix.geometry, NavCutPhase::IndependentFixture)
                .map(|input| (input, prefix.nodes.map(|nodes| NavPlan { nodes, intake: input }))));
        let Some(order) = stage.scripted_ap_routes.orders.get_mut(&npc.name) else { continue; };
        order.nav_input = received.map(|(input, _)| input);
        let plan = received.and_then(|(_, plan)| plan);
        if order.nav_plan != plan { order.nav_local = None; }
        order.nav_plan = plan;
    }
}

#[cfg(test)]
pub(super) fn actual_nav_publication_is_current_for_test(stage: &super::Stage, npc: &super::Npc) -> bool {
    let Some(order) = stage.scripted_ap_routes.orders.get(&npc.name) else { return false; };
    let Some(input) = order.nav_input.filter(|p| p.phase == NavCutPhase::ActualPostProp) else { return false; };
    order.active_nav.is_some_and(|active|
        observe_nav_input(stage, npc, active, input.current.clock.seconds, input.phase) == Some(input))
}

/// Accept an independently complete empty result ONLY for this exact
/// same-frame input. The real Stage presently has a partially registered
/// Rescuer roster and cannot invoke this admission. Keep it unavailable
/// rather than constructing an empty raster from unloaded processes.
#[allow(dead_code)]
pub(super) fn resolve_static_nav_path(
    stage: &mut super::Stage, npc: &super::Npc, plan: NavPlan, census: ContactObstacleState<'_>,
) -> bool {
    resolve_nav_path(stage, npc, plan, |stage| {
        let cut = plan.intake.contact_cut;
        if cut.objects.registered != 0 || !cut.matches_structural_observation(stage, plan, None) {
            return None;
        }
        crate::nav::local_contact::adjacent_static_path(
            &stage.navigation, plan.intake.mesh, plan.intake.polygon, plan.nodes, census)
    })
}

fn resolve_nav_path(
    stage: &mut super::Stage, npc: &super::Npc, plan: NavPlan,
    solve: impl FnOnce(&super::Stage) -> Option<crate::nav::local_contact::AdjacentPath>,
) -> bool {
    let Some(order) = stage.scripted_ap_routes.orders.get(&npc.name) else { return false; };
    let Some(active) = order.active_nav else { return false; };
    if order.nav_plan != Some(plan) || order.nav_input != Some(plan.intake)
        || observe_nav_input(stage, npc, active, plan.intake.current.clock.seconds, plan.intake.phase) != Some(plan.intake)
    { return false; }
    let result = solve(stage).map(|resolved| LocalNavPath { plan, resolved });
    stage.scripted_ap_routes.orders.get_mut(&npc.name).expect("current lower AP").nav_local = result;
    result.is_some()
}

/// 1A68F8 consumes the earlier local result and subtracts the *now*
/// current actor position. The next-frame proof is a host freshness
/// boundary, not a new retail time constant. Only two-node results:
/// no look-ahead, blocked recovery, hidden plan reuse or mux command.
fn read_nav_sample(
    stage: &super::Stage, npc: &super::Npc,
    plan: Option<NavPlan>, local: Option<LocalNavPath>, seconds: f32,
) -> Option<NavReadiness> {
    let local = local?;
    let plan = plan.filter(|plan| *plan == local.plan)?;
    let current = observed_stage_frame(stage, npc, seconds)?;
    let intake = plan.intake;
    if current.actor != intake.current.actor || current.drawable != intake.current.drawable
        || current.clock.epoch.checked_sub(intake.current.clock.epoch) != Some(1)
        || stage.npc_nav_controllers.ticket(current.actor) != Some(intake.private_query)
        || !stage.scripted_ap_routes.live(&stage.scripted_aps, current.actor, intake.ticket)
        || residence_for_ap(stage, intake.ticket.ap)?.mesh != intake.mesh
        || stage.scripted_ap_contact_sources.for_query(current.actor) != intake.contact_sources
    { return None; }
    let agent = stage.agents.get(current.actor.object).filter(|a| narrow_nav_owner(a))?;
    let root = Vec3::from_array(agent.position);
    let target = local.resolved.terminal;
    crate::nav::local_contact::same_ordinary_face(&stage.navigation, intake.mesh, intake.polygon, [root, target])?;
    let delta = Vec3::new(target.x-root.x, 0., target.z-root.z);
    let length_squared = delta.x.mul_add(delta.x, delta.z*delta.z);
    if !length_squared.is_finite() { return None; }
    let direction = if delta == Vec3::ZERO {
        Vec3::ZERO // a checked directionless result is not a missing product
    } else if length_squared > f32::MIN_POSITIVE {
        delta / length_squared.sqrt()
    } else { return None; };
    Some(NavReadiness { direction, distance: local.resolved.distance, local: local.resolved, ticket: intake.ticket, current,
        roster: intake.contact_sources, origin: root })
}

/// 2CB570 -> 2C49B4 -> real ordinary slot0 +9C/+48, then
/// 2C6708. A certified route with exact zero direction instead
/// reaches 2CA60C -> +4C. Neither callback writes Actor+192/208.
/// Unknown, stale or rejected products do not proxy a native stop.
fn prepare_ordinary_steering(stage: &super::Stage, order: &Approach, sample: NavReadiness)
    -> Option<OrdinarySteeringReceipt> {
    let active = order.active_nav?;
    let source = order.nav_plan?;
    if !matches!(active.phase, LowerOrdinaryPhase::SeekLocal) || order.nav_steering.is_some()
        || !matches!(order.state, ApproachState::Queued)
        || active.packet.ticket != sample.ticket || source.intake.ticket != sample.ticket
        || order.motion != crate::npc::Motion::Sprint
        || !stage.npc_nav_controllers.has_world_reference(active.packet.private_query)
    { return None; }
    let heading = (sample.direction != Vec3::ZERO).then_some(sample.direction);
    let intent = OrdinarySteeringIntent {
        world_heading: heading, reference_heading: heading, // proved identity reference, not Agent yaw
        requested_motion: if heading.is_some() { order.motion as u32 } else { 0 },
        enabled: heading.is_some(), pending: true,
        nav_mode: if heading.is_some() { 2 } else { 0 },
        active_status: if heading.is_some() { 2 } else { 4 },
    };
    Some(OrdinarySteeringReceipt { intent, read: sample, source })
}

/// 2CC708 case 2 -> 2CAD00, ordinary unparented Rescuer's exact
/// loaded-bank route. The owned mode-1 publication and real slot0
/// graph are separate from this later local read. Other submodes,
/// lookahead/recovered paths and dynamic authority are not inferred.
fn accept_ordinary_direction_mode(stage: &super::Stage, npc: &super::Npc, order: &Approach,
    active: ActiveNav, sample: NavReadiness) -> Option<LowerOrdinaryPhase> {
    let Some(OrdinaryGraph::Bound(graph)) = &order.nav_graph else { return None; };
    // PPU slot0 D68878+54 -> 219BE0 returns .25 for the proven
    // ordinary binding. Not its visual capsule, not Agent yaw/speed,
    // and not the unrelated radius in the dynamic NPC roster.
    let ordinary_slot0_allowance = 0.25;
    if !matches!(active.phase, LowerOrdinaryPhase::Run)
        || !matches!(order.state, ApproachState::Queued)
        || active.packet.ticket != sample.ticket
        || graph.steer.read.ticket != sample.ticket
        || graph.private != active.packet.private_query
        || graph.steer.read.current.drawable != sample.current.drawable
        || sample.current.clock.epoch <= graph.steer.read.current.clock.epoch
        || sample.direction == Vec3::ZERO
        || !npc.animator.owns_ordinary_slot_graph(graph.from, &graph.edge)
        || !ordinary_graph_owner(stage, npc, graph.steer, graph.private)
    { return None; }
    sample.local.allows_direction_mode(active.reference, ordinary_slot0_allowance)
        .then_some(LowerOrdinaryPhase::DirectionOnly(sample))
}

/// 21C3C0 / 2CF4C0 accepts a selector into the actor's real queue
/// only with a supported current base graph and no incumbent owner.
/// Verify the authored alias through the loaded AnimSets/ordinary bank.
pub(super) fn queue_ordinary_graph(
    stage: &mut super::Stage, npc: &super::Npc, table: &crate::anim_state::StateTable,
    clips: &HashMap<u32, crate::player::ClipInfo>, map: impl Fn(u32) -> u32, seconds: f32,
) -> Option<OrdinaryGraphRequest> {
    let order = stage.scripted_ap_routes.orders.get(&npc.name)?;
    let active = order.active_nav?;
    let steer = order.nav_steering?;
    if order.nav_graph.is_some() || steer.intent.requested_motion != 5 || !steer.intent.enabled
        || !steer.intent.pending || steer.intent.nav_mode != 2
        || order.nav_plan != Some(steer.source)
        || read_nav_sample(stage, npc, order.nav_plan, order.nav_local, seconds) != Some(steer.read)
        || !matches!(active.phase, LowerOrdinaryPhase::Run)
        || !ordinary_graph_owner(stage, npc, steer, active.packet.private_query)
    { return None; }
    let from = npc.animator.machine.state;
    // Stage owns the first idle selector, not the previous +0 and
    // +32/+48 of an independently active ordinary controller.
    // No fallback assumed angle for the already-sprinting branch.
    let crate::anim_state::OrdinarySprintEdge::Bind { edge, inherit_phase:false } =
        table.ordinary_sprint(from, None)? else { return None; };
    let source = table.get(from)?;
    let source_clip = map(source.animation);
    let target = table.get(edge.target)?;
    let sprint = sid("res-sprint-no-gun");
    if source_clip != sid("idle") || map(target.animation) != sprint || !clips.contains_key(&sprint) {
        return None;
    }
    let source_phase=npc.animator.ordinary_slot_sample(source_clip, clips.get(&source_clip)?)?;
    let request = OrdinaryGraphRequest { steer, private: active.packet.private_query, from, edge, source_clip,source_phase };
    stage.scripted_ap_routes.orders.get_mut(&npc.name)?.nav_graph = Some(OrdinaryGraph::Queued(request.clone()));
    Some(request)
}

/// 2E6C58 / 2E6B20: publish the transition only after the actor-owned
/// queued request still matches the live binding. No arrival receipt,
/// physical delta or change to Agent's animation velocity is made here.
pub(super) fn bind_ordinary_graph(
    stage: &mut super::Stage, npc: &mut super::Npc, request: OrdinaryGraphRequest,
    clips: &HashMap<u32, crate::player::ClipInfo>,
) -> bool {
    let Some(order) = stage.scripted_ap_routes.orders.get(&npc.name) else { return false; };
    let Some(OrdinaryGraph::Queued(found)) = &order.nav_graph else { return false; };
    if found.steer != request.steer || found.from != request.from || found.edge != request.edge
        || found.private != request.private || found.source_clip != request.source_clip
        || found.source_phase != request.source_phase
        || stage.scripted_ap_clock.sample != Some(request.steer.read.current.clock)
        || npc.animator.machine.state != request.from
        || !ordinary_graph_owner(stage, npc, request.steer, request.private)
    { return false; }
    let Some(clip)=clips.get(&request.source_clip) else { return false; };
    let selection=crate::anim_state::OrdinarySprintEdge::Bind {edge:request.edge.clone(),inherit_phase:false};
    if !npc.animator.dispatch_ordinary_slot_graph(request.from,&selection,
        request.source_clip,clip,request.source_phase) { return false; }
    stage.scripted_ap_routes.orders.get_mut(&npc.name).expect("same owned request").nav_graph =
        Some(OrdinaryGraph::Bound(request));
    true
}

fn ordinary_graph_owner(stage: &super::Stage, npc: &super::Npc,
    steer: OrdinarySteeringReceipt, private: super::npc_nav_controller::Ticket) -> bool {
    let actor = steer.read.current.actor;
    active_rescuer(stage, npc) == Some(actor) && npc.entity == steer.read.current.drawable
        && stage.npc_nav_controllers.has_world_reference(private)
        && stage.scripted_ap_routes.live(&stage.scripted_aps, actor, steer.read.ticket)
        && !stage.scripted_ap_poses.contains_key(&actor.object)
        && stage.agents.get(actor.object).is_some_and(|a|
            narrow_nav_owner(a) && a.order.is_none() && a.anim_gunout != Some(true)
                && !a.guard_stop_command && ordinary_root_source(stage, actor.object, a))
}

/// Only this still-current graph may displace the visual speed guess.
/// It is not permission to calculate or commit native root translation.
pub(super) fn ordinary_graph_owns_pose(stage: &super::Stage, npc: &super::Npc) -> bool {
    let Some(order) = stage.scripted_ap_routes.orders.get(&npc.name) else { return false; };
    let Some(OrdinaryGraph::Bound(bound)) = &order.nav_graph else { return false; };
    npc.animator.owns_ordinary_slot_graph(bound.from, &bound.edge)
        && ordinary_graph_owner(stage, npc, bound.steer, bound.private)
}

/// Current-frame observation only; an old DirectionOnly cannot
/// authorize a corrected-motion consumer after its route expires.
pub(super) fn has_current_direction_mode(stage: &super::Stage, npc: &super::Npc, seconds: f32) -> bool {
    let Some(order) = stage.scripted_ap_routes.orders.get(&npc.name) else { return false; };
    let Some(active) = order.active_nav else { return false; };
    let LowerOrdinaryPhase::DirectionOnly(sample) = active.phase else { return false; };
    ordinary_graph_owns_pose(stage, npc)
        && read_nav_sample(stage, npc, order.nav_plan, order.nav_local, seconds) == Some(sample)
}

/// The actual Animator read and already-published actor rigid
/// transform in one Stage owner/frame, not Agent's yaw guess.
#[derive(Clone, Copy)]
struct OrdinaryActorAlign {
    owner: ActorPoseFrame,
    ticket: ApproachTicket,
    private: super::npc_nav_controller::Ticket,
    body: glam::Mat4,
    source: crate::player::OrdinaryAlignStep,
}

pub(super) fn observe_ordinary_actor_align(stage: &mut super::Stage, npc: &super::Npc, seconds: f32) {
    let Some(owner) = observed_stage_frame(stage, npc, seconds) else { return; };
    if !ordinary_graph_owns_pose(stage, npc) { return; }
    let Some(source) = npc.animator.observed_ordinary_align().filter(|s| s.seconds == seconds) else { return; };
    let Some(&body) = stage.poses.get(&npc.name) else { return; };
    let Some(agent) = stage.agents.get(npc.name) else { return; };
    if body.w_axis.truncate().to_array() != agent.position { return; }
    let Some(order) = stage.scripted_ap_routes.orders.get_mut(&npc.name) else { return; };
    let Some(active) = order.active_nav else { return; };
    if order.ordinary_align.is_some_and(|sample| sample.owner == owner) { return; }
    order.ordinary_align = Some(OrdinaryActorAlign {
        owner, ticket: active.packet.ticket, private: active.packet.private_query, body, source,
    });
}

/// Same-frame, read-only composition for a *complete* occupancy view.
/// Mode4 was authorized before this Actor contact cut; its original
/// readiness survives workspace replacement only for the same exact
/// actor, root, drawer, controller, AP and clock. Neither source
/// asserts that a general live roster is currently available.
#[allow(dead_code)] // complete live world census and world-state producer not yet connected
pub(super) fn propose_ordinary_direction_contact(
    stage: &super::Stage, npc: &super::Npc, seconds: f32, view: Option<CompleteActorNavCensus<'_>>,
) -> Option<crate::nav::local_contact::OrdinaryContactProposal> {
    use crate::nav::local_contact::OrdinaryContactMode;
    let view = view?;
    let owner = observed_stage_frame(stage, npc, seconds)?;
    let order = stage.scripted_ap_routes.orders.get(&npc.name)?;
    let active = order.active_nav?;
    let LowerOrdinaryPhase::DirectionOnly(mode) = active.phase else { return None; };
    let pose = order.ordinary_align?;
    let plan = view.plan;
    if !matches!(order.state, ApproachState::Queued)
        || order.nav_plan != Some(plan) || mode.current != owner || pose.owner != owner
        || mode.ticket != order.ticket || pose.ticket != order.ticket
        || plan.intake.current != owner || plan.intake.ticket != order.ticket
        || plan.intake.mesh != active.packet.residence.mesh
        || pose.private != active.packet.private_query || plan.intake.private_query != pose.private
        || plan.intake.origin != mode.origin || plan.intake.contact_sources != mode.roster
        || observe_nav_input(stage, npc, active, seconds, plan.intake.phase) != Some(plan.intake)
        || stage.poses.get(&npc.name) != Some(&pose.body)
        || npc.animator.observed_ordinary_align() != Some(pose.source)
        || !ordinary_graph_owns_pose(stage, npc)
    { return None; }
    let (scale, rotation, start) = pose.body.to_scale_rotation_translation();
    if !scale.abs_diff_eq(Vec3::ONE,1e-5) || !rotation.is_normalized() || start != mode.origin { return None; }
    owner_contact_raster(stage, plan, view)?.ordinary_contact_proposal(
        start, rotation, pose.source.local, OrdinaryContactMode::Direction(mode.direction))
}

/// World/Actor inputs supplied by the *owning* contact phase. An
/// unavailable producer must pass None, not an "empty" world. None of
/// these fields is derived from a NAV selection/ground projection.
///
/// This type does not model active support or falling; those branches
/// require their real 1B9418 / Actor+440 producers and are not folded
/// into the proven ordinary no-correction lane.
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(super) struct OrdinaryWorldPolicy {
    pub(super) context_claims_actor: bool, // 3E188 at 1B01C8
    pub(super) nav_flags: u8,              // Nav+584 tested at 1B0560
    pub(super) alternate_world_slot: bool, // mux+32 at 1AF1A8
    pub(super) forced_correction: bool,    // Actor+5876
    pub(super) support_tag: u32,           // Actor+464 (not a weak pointer)
    pub(super) airborne: bool,            // Actor+440
    pub(super) reconcile_support: bool,   // Actor+441
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(super) struct OrdinaryWorldCut {
    owner: ActorPoseFrame,
    ticket: ApproachTicket,
    private: super::npc_nav_controller::Ticket,
    policy: OrdinaryWorldPolicy,
    queued_geometry: Option<crate::ground::NpcSupportRay>,
    previous_support: Option<ordinary_support::ReturnedStaticRay>,
}

/// Read the ray queued from the current upright, world-owned Actor pose,
/// not from an AP/NAV floor target. Geometry here is *independent* of
/// the previous native 112-byte sensor record and its completion bit.
fn ordinary_queued_support_geometry(
    stage: &super::Stage, npc: &super::Npc,
) -> Option<crate::ground::NpcSupportRay> {
    let (_, root) = ordinary_support_source(stage, npc)?;
    let ray = stage.ground.npc_support_ray(root, Vec3::Y);
    (ray.static_prepared || ray.hit.is_some()).then_some(ray)
}

fn ordinary_support_source(stage: &super::Stage, npc: &super::Npc)
    -> Option<(ordinary_support::Owner, Vec3)>
{
    let actor = active_rescuer(stage, npc)?;
    let agent = stage.agents.get(actor.object)?;
    let control = stage.npc_nav_controllers.ticket(actor)?;
    if !stage.npc_nav_controllers.has_world_reference(control) { return None; }
    let root = ordinary_support_root(stage, actor.object, agent)?;
    Some((ordinary_support::Owner { actor, drawable: npc.entity, control }, root))
}

/// The still-running ordinary Rescuer sensor also runs while slot 24
/// holds the lower controller (1B94DC is before the 1A13A0 gate). This
/// admits only the already verified same-owner world-reference profile;
/// no NAV face or movement authorization is issued for these results.
fn ordinary_support_sensor_root(stage: &super::Stage, npc: &super::Npc, actor: ActorInstance)
    -> Option<Vec3>
{
    let agent = stage.agents.get(actor.object)?;
    if actor.object != npc.name || agent.archetype != sid("rescuer") || agent.defunct
        || !stage.visible.contains(&actor.object) || super::World::npc(stage, actor.object) != Some(false)
        || !stage.npc_script_navigation_held(actor)
        || !stage.npc_nav_controllers.ticket(actor)
            .is_some_and(|ticket| stage.npc_nav_controllers.has_world_reference(ticket))
    { return None; }
    ordinary_support_root(stage, actor.object, agent)
}

fn ordinary_support_root(stage: &super::Stage, object: u32, agent: &crate::npc::Agent) -> Option<Vec3> {
    if !ordinary_root_source(stage, object, agent) { return None; }
    let pose = stage.poses.get(&object)?;
    let root = Vec3::from_array(agent.position);
    (root.is_finite() && pose.w_axis.truncate() == root).then_some(root)
}

impl OrdinaryWorldCut {
    /// Bind independently observed contact-phase facts before any
    /// write. This is not a live contact-state producer. Ordinary
    /// Stage absence of a hosted carrier cannot manufacture policy.
    #[allow(dead_code)]
    pub(super) fn capture(
        stage: &super::Stage, npc: &super::Npc, seconds: f32, policy: OrdinaryWorldPolicy,
    ) -> Option<Self> {
        let owner = observed_stage_frame(stage, npc, seconds)?;
        let order = stage.scripted_ap_routes.orders.get(&npc.name)?;
        let active = order.active_nav?;
        let queued_geometry = ordinary_queued_support_geometry(stage, npc);
        Some(Self { owner, ticket: active.packet.ticket, private: active.packet.private_query,
            policy, queued_geometry,
            previous_support: ordinary_support::observed_previous_support(stage, npc, seconds) })
    }

    fn geometry_is_current(&self, stage: &super::Stage, npc: &super::Npc) -> bool {
        self.queued_geometry == ordinary_queued_support_geometry(stage, npc)
            && self.previous_support == ordinary_support::observed_previous_support(stage, npc, self.owner.clock.seconds)
    }

    fn unmodified(self) -> bool {
        let p = self.policy;
        !p.context_claims_actor && p.nav_flags & 0x10 == 0 && !p.alternate_world_slot
            && !p.forced_correction && p.support_tag == 0 && !p.airborne && !p.reconcile_support
            // This private lane formerly treated an absent external tag
            // as permission to proceed even when an already returned
            // host receipt proves nonzero static support.
            && self.previous_support.is_none_or(|r| r.resolved_static_support.is_none())
    }
}

#[derive(Clone, Copy)]
struct OrdinaryPublishedRoot {
    owner: ActorPoseFrame,
    position: Vec3,
}

/// The already-published ordinary Actor root, not a route terminal,
/// NPC arrival, AP graph transition or +164 / +188 SSC receipt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct OrdinaryRootWrite {
    pub(super) actor: ActorInstance,
    pub(super) position: Vec3,
    pub(super) orientation: Quat,
}

/// 1B0578 -> 1AEC80 -> 1AF510 -> 1AA760 -> 1AF278/F4B04 ->
/// 1AF294/1A67A0 -> 1AF2E4/F4AD8 -> 1B057C. Only the settled,
/// unparented mode-4 lane whose separately observed world/support
/// resolver retains the local position. 1AF278 is a mutation of
/// Actor+192/+208; proposed coordinates are not an acknowledgement.
///
/// An explicit complete same-frame contact census and separately
/// observed Actor world-state are mandatory. Not scheduled by live
/// Stage, and no AP, path-arrival or SSC authority is obtained.
#[allow(dead_code)]
pub(super) fn publish_ordinary_direction_root(
    stage: &mut super::Stage, npc: &super::Npc, seconds: f32,
    view: Option<CompleteActorNavCensus<'_>>, world: Option<OrdinaryWorldCut>,
) -> Option<OrdinaryRootWrite> {
    let world = world?;
    let owner = observed_stage_frame(stage, npc, seconds)?;
    let order = stage.scripted_ap_routes.orders.get(&npc.name)?;
    let active = order.active_nav?;
    let align = order.ordinary_align?;
    if world.owner != owner || world.ticket != active.packet.ticket
        || world.private != active.packet.private_query || !world.unmodified()
        || !world.geometry_is_current(stage, npc)
        || order.ordinary_published.is_some_and(|root| root.owner == owner)
    { return None; }
    let local = propose_ordinary_direction_contact(stage, npc, seconds, view)?;
    let (_, physical, start) = align.body.to_scale_rotation_translation();
    // The ordinary original preserves heading (the graph does not
    // own pitch/roll); scoped hosted root storage is yaw-only. Do
    // not reinterpret a tilted rigid body as this contact branch.
    if physical.x.abs().max(physical.z.abs()) > 1e-5
        || local.position.y != start.y || !local.position.is_finite()
    { return None; }
    let orientation = Quat::from_xyzw(0., physical.y, 0., physical.w).normalize();
    if !orientation.is_finite() { return None; }
    let forward = orientation * Vec3::Z;
    let yaw = forward.x.atan2(forward.z);

    // Stage maps the same native Actor generation to the locator
    // and all of its bound drawables. A borrowed or shared drawable
    // cannot publish to another owner.
    let drawables = stage.entities.get(&npc.name)?;
    if stage.entities.iter().any(|(other, ids)| *other != npc.name
        && ids.iter().any(|id| drawables.contains(id)))
    { return None; }
    let agent = stage.agents.get_mut(npc.name)?;
    if Vec3::from_array(agent.position) != start || !agent.yaw.is_finite()
        || Quat::from_rotation_y(agent.yaw).dot(orientation).abs() < 1. - 1e-6
    { return None; }
    agent.position = local.position.to_array();
    agent.yaw = yaw;
    stage.publish_agent_root(npc.name);
    stage.scripted_ap_routes.orders.get_mut(&npc.name).expect("same synchronous actor order")
        .ordinary_published = Some(OrdinaryPublishedRoot { owner, position: local.position });
    Some(OrdinaryRootWrite { actor: owner.actor, position: local.position, orientation })
}

/// Native mode 4's age operands, separately observed on the same
/// lower controller. The stock +272 comes from 708AA0 at 2C67A0;
/// the current operand comes from actor+80/Clock+12 at 2C8AC4.
/// Seconds or a hosted epoch do not stand in for either native tick.
#[derive(Clone, Copy)]
pub(super) struct OriginalEnterAge {
    pub(super) entered_tick: u32,
    pub(super) actor_tick: u32,
}

struct OrdinaryEntryQueue {
    owner: ActorPoseFrame,
    slot: Slot19,
}

/// The first owned 2C89E0 read *after* F4B04 is the only trigger
/// supported here: actual root against native Nav+416, on the same
/// resident face with the same +944 and original short-age gate.
/// Raw locomotion world publication, a NAV floor locator, or an
/// unrelated already-playing ENTER never acknowledges the script.
///
/// Ordinary world and occupancy inputs remain available only to
/// controlled Stage callers; this does not enable live AP dispatch.
#[allow(dead_code)]
pub(super) fn queue_entry_after_ordinary_commit(
    stage: &mut super::Stage, npc: &super::Npc, banks: &RuntimeBanks,
    seconds: f32, world: Option<OrdinaryWorldCut>, age: Option<OriginalEnterAge>,
) -> Option<ApproachTicket> {
    let world = world?;
    let age = age?;
    let owner = observed_stage_frame(stage, npc, seconds)?;
    let order = stage.scripted_ap_routes.orders.get(&npc.name)?;
    let active = order.active_nav?;
    let LowerOrdinaryPhase::DirectionOnly(direction) = active.phase else { return None; };
    let published = order.ordinary_published?;
    let ticket = order.ticket;
    let residence = active.packet.residence;
    if world.owner != owner || world.ticket != ticket || !world.unmodified()
        || !world.geometry_is_current(stage, npc)
        || world.private != active.packet.private_query
        || !matches!(order.state, ApproachState::Queued) || order.ordinary_entry.is_some()
        || direction.ticket != ticket || published.owner != direction.current
        || direction.current.actor != owner.actor || direction.current.drawable != owner.drawable
        || direction.current.clock.epoch.checked_add(1) != Some(owner.clock.epoch)
        || !ordinary_graph_owns_pose(stage, npc)
        || stage.npc_nav_controllers.ticket(owner.actor) != Some(world.private)
        || residence_for_ap(stage, ticket.ap) != Some(residence)
        || !banks.owns_request(npc, ticket.ap, residence.mesh)
    { return None; }
    let current = Vec3::from_array(stage.agents.get(npc.name)?.position);
    if current != published.position { return None; }
    let (mesh, face) = stage.navigation.find(current)?;
    if mesh != residence.index || (residence.mesh.mesh, face) != order.place.polygon { return None; }
    let &(nav_owner, feedback) = stage.scripted_ap_routes.nav_contact.get(&npc.name)?;
    // Only the witnessed native retained-zero lane is accepted here.
    // Other actually authored Nav+436 values use the general
    // low-level predicate but still lack the full path authority.
    if nav_owner != owner.actor || feedback != 0. { return None; }
    let gate = Mode4Frame {
        ticket, nav_mode: 4, request_mode: 2, entered_tick: age.entered_tick, actor_tick: age.actor_tick,
        actor_root: current, target_root: active.reference, forward: direction.direction,
    };
    if gate.in_short_enter_range(feedback) != Some(true) { return None; }
    let arrival = Arrival { actor: owner.actor, handle: ticket.ap, polygon: order.place.polygon, point: current };
    let mut slot = stage.scripted_aps.slot_for_arrival(owner.actor, true, ticket.ap, arrival)?;
    slot.order_serial = Some(ticket.serial);
    slot.owned_lower = Some((world.private, residence));
    let order = stage.scripted_ap_routes.orders.get_mut(&npc.name).expect("one admitted lower owner");
    order.state = ApproachState::GraphPending; // stock mode5, not +268=3
    order.ordinary_entry = Some(OrdinaryEntryQueue { owner, slot });
    Some(ticket)
}

/// The original 230380 only queues ENTER. Later graph evaluation
/// (2E6C58) in this scheduler cut must bind the actual installed
/// state and actor. Do not use the old motion receipt as a pose.
#[allow(dead_code)]
pub(super) fn bind_queued_ordinary_entry(
    stage: &mut super::Stage, npc: &mut super::Npc, banks: &RuntimeBanks, seconds: f32,
    graph: &mut crate::anim_tree::Graph, table: &crate::anim_state::StateTable,
) -> Result<Option<(ApproachTicket, u32)>> {
    let Some(owner) = observed_stage_frame(stage, npc, seconds) else { return Ok(None); };
    let Some(order) = stage.scripted_ap_routes.orders.get(&npc.name) else { return Ok(None); };
    let Some(pending) = &order.ordinary_entry else { return Ok(None); };
    let ticket = order.ticket;
    let invalid_lifetime = !stage.scripted_ap_routes.live(&stage.scripted_aps, ticket.actor, ticket)
        || ticket.actor != owner.actor;
    if invalid_lifetime && pending.owner.drawable == npc.entity {
        // Original invalid owner releases the exact held request;
        // no Stage HOLD publication is emitted on retirement.
        stage.scripted_ap_routes.remove_if_current(ticket);
        return Ok(None);
    }
    let Some((private, residence)) = pending.slot.owned_lower else { return Ok(None); };
    if pending.owner != owner || !matches!(order.state, ApproachState::GraphPending)
        || stage.npc_nav_controllers.ticket(owner.actor) != Some(private)
        || residence_for_ap(stage, ticket.ap) != Some(residence)
        || !banks.owns_request(npc, ticket.ap, residence.mesh)
        || !ordinary_graph_owns_pose(stage, npc)
        || !still_at_terminal(stage, owner.actor, &pending.slot)
    { return Ok(None); }
    let Some(prepared) = banks.ready.get(&npc.rig) else { return Ok(None); };
    let order = stage.scripted_ap_routes.orders.get_mut(&npc.name).expect("same queued actor");
    let Some(mut pending) = order.ordinary_entry.take() else { return Ok(None); };
    let original_head = npc.animator.machine.clone();
    let before = original_head.state;
    let result = pending.slot.update_graph(&stage.scripted_aps, owner.actor,
        &mut npc.animator.machine, graph, table, &prepared.clips);
    match result {
        Ok(Some(_)) => {
            if offer_bound_entry(stage, npc, ticket, pending.slot) {
                Ok(Some((ticket, before)))
            } else {
                // Refused ownership cannot strand the original head.
                npc.animator.machine = original_head;
                stage.scripted_ap_routes.remove_if_current(ticket);
                Ok(None)
            }
        }
        Ok(None) => {
            stage.scripted_ap_routes.orders.get_mut(&npc.name).expect("same still-pending owner")
                .ordinary_entry = Some(pending);
            Ok(None)
        }
        Err(err) => {
            stage.scripted_ap_routes.orders.get_mut(&npc.name).expect("same still-pending owner")
                .ordinary_entry = Some(pending);
            Err(err)
        }
    }
}

#[cfg(test)]
pub(super) fn ordinary_graph_fixture_request(r: &OrdinaryGraphRequest) -> (u32,u32,f32,f32) {
    (r.edge.request,r.edge.target,r.edge.fade,r.edge.entry)
}

#[cfg(test)]
pub(super) fn script_ordinary_steering_for_test(stage: &super::Stage, npc: &super::Npc)
    -> Option<OrdinarySteeringIntent> {
    let order = stage.scripted_ap_routes.orders.get(&npc.name)?;
    let receipt = order.nav_steering?;
    let active = order.active_nav?;
    let sample = read_nav_sample(stage, npc, order.nav_plan, order.nav_local, receipt.read.current.clock.seconds)?;
    (sample == receipt.read && order.nav_plan == Some(receipt.source)
        && stage.npc_nav_controllers.has_world_reference(active.packet.private_query))
        .then_some(receipt.intent)
}

#[cfg(test)]
pub(super) fn preview_ordinary_steering_for_test(stage: &super::Stage, npc: &super::Npc, seconds: f32)
    -> Option<OrdinarySteeringIntent> {
    let order = stage.scripted_ap_routes.orders.get(&npc.name)?;
    prepare_ordinary_steering(stage, order, read_nav_sample(stage, npc, order.nav_plan, order.nav_local, seconds)?)
        .map(|r| r.intent)
}

#[cfg(test)]
pub(super) fn script_nav_plan(stage: &super::Stage, actor: ActorInstance) -> Option<NavPlan> {
    stage.scripted_ap_routes.orders.get(&actor.object)?.nav_plan
        .filter(|plan| plan.intake.ticket.actor == actor)
}

#[cfg(test)]
pub(super) fn script_nav_readiness(stage: &super::Stage, actor: ActorInstance) -> Option<NavReadiness> {
    stage.scripted_ap_routes.orders.get(&actor.object)?.nav_readiness
        .filter(|ready| ready.ticket.actor == actor && Some(ready.current.clock) == stage.scripted_ap_clock.sample
            && ready.roster == stage.scripted_ap_contact_sources.for_query(actor))
}

#[cfg(test)]
pub(super) fn preview_nav_readiness_for_test(
    stage: &super::Stage, npc: &super::Npc, seconds: f32,
) -> Option<NavReadiness> {
    let order = stage.scripted_ap_routes.orders.get(&npc.name)?;
    read_nav_sample(stage, npc, order.nav_plan, order.nav_local, seconds)
        .filter(|out| out.direction != Vec3::ZERO)
}

#[cfg(test)]
pub(super) fn script_nav_input(stage: &super::Stage, actor: ActorInstance) -> Option<NavPlanningInput> {
    stage.scripted_ap_routes.orders.get(&actor.object)?.nav_input
        .filter(|input| input.ticket.actor == actor)
}

#[cfg(test)]
pub(super) fn has_script_nav_mailbox(stage: &super::Stage, actor: ActorInstance) -> bool {
    stage.scripted_ap_routes.orders.get(&actor.object).and_then(|order| order.mailbox)
        .is_some_and(|packet| packet.ticket.actor == actor)
}

/// Measured ordinary root budget from this bound sprint leaf's
/// actual next Align interval (2E4318 → 2D5F04). The existing NAV
/// corridor consumes it; no generic Sprint::speed or guessed frame/
/// snapshot is accepted. Never extrapolate across phase wrap.
#[cfg(test)]
pub(super) fn step_script_entry_approach(
    stage: &mut super::Stage, npc: &super::Npc,
    clips: &HashMap<u32, crate::player::ClipInfo>, occupancy: ContactObstacleState<'_>,
) -> Option<(ApproachTicket, ApproachProgress)> {
    if !matches!(occupancy, ContactObstacleState::ObservedRecords(0)) { return None; }
    let actor = active_rescuer(stage, npc)?;
    let order = stage.scripted_ap_routes.orders.get(&actor.object)?;
    let ticket = order.ticket;
    let sprint = order.sprint?;
    if !stage.scripted_ap_routes.live(&stage.scripted_aps, actor, ticket)
        || residence_for_ap(stage, ticket.ap) != Some(sprint.residence)
    {
        stage.scripted_ap_routes.remove_if_current(ticket);
        return None;
    }
    if sprint.drawable != npc.entity { return None; }
    let must_receive = matches!(order.state, ApproachState::Queued);
    if must_receive {
        let input = order.nav_input?;
        if observe_nav_input(stage, npc, order.active_nav?, input.current.clock.seconds, input.phase) != Some(input) {
            return None;
        }
    } else if !matches!(order.state, ApproachState::Path(_)) {
        return None;
    }
    let time = npc.animator.scripted_ap_sprint_sample()?;
    let clip = clips.get(&sid("res-sprint-no-gun"))?;
    let delta_time = stage.now - sprint.frame;
    let span = time - sprint.time;
    if !(0. ..=clip.phase_period()).contains(&time) || span <= 0. || delta_time <= 0.
        || (delta_time-f64::from(span)).abs() > 2e-5 || clip.align.len() < 2
    { return None; }
    let (start, qa) = clip.align_at(sprint.time);
    let (end, qb) = clip.align_at(time);
    if qa.dot(qb).abs() < 1. - 1e-6 { return None; }
    let displacement = end-start;
    let distance = glam::Vec2::new(displacement.x, displacement.z).length();
    if !distance.is_finite() || distance <= 0. { return None; }
    if must_receive {
        // This is the historical isolated corridor fixture, *not* the
        // native search or a fallback callable from a Stage frame. It
        // needs the independent empty control and a fresh intake sample.
        let from = stage.scripted_ap_routes.orders.get(&actor.object)?.nav_input?.origin;
        if stage.scripted_ap_routes.dispatch(&stage.scripted_aps, &stage.navigation, actor, ticket, from)
            != ApproachProgress::Moving
        { return None; }
    }
    let agent = stage.agents.get_mut(actor.object)?;
    let progress = stage.scripted_ap_routes.advance(&stage.scripted_aps, &stage.navigation, actor, ticket,
        &mut agent.position, &mut agent.yaw, distance);
    if matches!(progress, ApproachProgress::Moving | ApproachProgress::AtTerminal) {
        let order = stage.scripted_ap_routes.orders.get_mut(&actor.object)?;
        order.sprint = Some(SprintObservation { time, frame: stage.now, ..sprint });
        stage.publish_agent_root(actor.object);
    }
    Some((ticket, progress))
}

/// Sampled ENTER is not enough: only the last owned root/clock accepted
/// by the positional consumer can transfer its phase to this graph,
/// including when the original movement selector retains the root.
/// 2E00F8 → 2DFD50 predicts the authored HOLD transition.
#[allow(dead_code)]
pub(super) fn prepare_owned_hold(
    stage: &mut super::Stage, npc: &mut super::Npc,
    graph: &mut crate::anim_tree::Graph, table: &crate::anim_state::StateTable,
    clips: &HashMap<u32, crate::player::ClipInfo>,
) -> Result<Option<u32>> {
    let Some(actor) = active_rescuer(stage, npc) else { return Ok(None); };
    let Some(watch) = stage.scripted_ap_poses.get(&actor.object) else { return Ok(None); };
    let Some(last) = watch.entry.as_ref().and_then(|entry| entry.published) else { return Ok(None); };
    if !stage.now.is_finite() || stage.now <= last.frame
        || !owns_entry_transform(stage, actor, watch, npc.entity)
        || !stage.scripted_ap_routes.owns_bound_head(
            &stage.scripted_aps, actor, watch.ticket, &watch.slot, &npc.animator.machine, ENTER,
        )
    { return Ok(None); }
    let watch = stage.scripted_ap_poses.get_mut(&actor.object).expect("live AP pose owner");
    watch.slot.observed_phase = last.phase;
    if !watch.slot.nearing_hold(graph, table, clips)? { return Ok(None); }
    let before = npc.animator.machine.state;
    if watch.slot.update_graph(&stage.scripted_aps, actor, &mut npc.animator.machine, graph, table, clips)?.is_none()
        || watch.slot.head != Some(HOLD)
    { return Ok(None); }
    Ok(Some(before))
}

/// 22ABA0 -> 29BA40 gives the exit its own +188. Do not touch
/// the lower graph in the script dispatch; it owns the dual request.
pub(super) fn begin_script_exit(
    stage: &mut super::Stage, who: u32, receiver: crate::ss::ScriptedApCompletion,
) -> crate::ss::ScriptedApExitAdmission {
    use crate::ss::ScriptedApExitAdmission::*;
    let name = stage.party_actor(who);
    let Some(agent) = stage.agents.get(name) else { return Refused; };
    let Some(order) = stage.scripted_ap_routes.orders.get(&name) else {
        // The verified inactive case sends the new receipt immediately
        // and still yields in the VM. Leave the older locator adapter and
        // unverified competing motion/other actor types unchanged.
        if agent.order.is_some() || agent.ap.is_some() || agent.bound.is_some()
            || stage.scripted_ap_poses.contains_key(&name)
            || super::World::npc(stage, name) != Some(false) || !stage.visible.contains(&name)
            || !stage.spawners.get(&name).is_some_and(|s| s.parent.is_none() && s.process_type == sid("Rescuer"))
        { return Legacy; }
        stage.agents.get_mut(name).expect("existing inactive actor").leave_scripted_ap();
        drop(receiver);
        return Receipt;
    };
    let ticket = order.ticket;
    let Some(watch) = stage.scripted_ap_poses.get(&name) else { return Refused; };
    let Some(drawable) = watch.entry.as_ref().map(|e| e.drawable) else { return Refused; };
    if agent.defunct || agent.grappled || agent.order.is_some() || agent.bound.is_some()
        || !matches!(order.state, ApproachState::GraphSettled) || order.sprint.is_none()
        || (order.departure.is_none() && watch.slot.head != Some(HOLD))
        || !departure_scope(stage, ticket.actor, drawable, watch) { return Refused; }
    let order = stage.scripted_ap_routes.orders.get_mut(&name).expect("existing AP");
    drop(order.ssc.take());
    let phase = order.departure.as_ref().map_or(Departing::Queued, |old| old.phase);
    // 29BA40 hands off the old +188 first. No message is sent to the
    // replacement until the independent real return/release.
    if let Some(old) = order.departure.take() { drop(old.receiver); }
    order.departure = Some(Departure { requested: stage.now, phase, receiver });
    Receipt
}

fn departure_scope(stage: &super::Stage, actor: ActorInstance, drawable: u32, watch: &PoseOwner) -> bool {
    watch.ticket.actor == actor && watch.slot.actor == actor
        && watch.slot.order_serial == Some(watch.ticket.serial)
        && watch.entry.as_ref().is_some_and(|e| e.published.is_some())
        && stage.now.is_finite()
        && stage.scripted_ap_routes.live(&stage.scripted_aps, actor, watch.ticket)
        && !stage.agent_boarded.contains_key(&actor.object)
        && stage.spawners.get(&actor.object).is_some_and(|s| s.parent.is_none() && s.process_type == sid("Rescuer"))
        && stage.entities.get(&actor.object).is_some_and(|es| es.contains(&drawable))
        && stage.visible.contains(&actor.object)
        && stage.binding_generations.get(&actor.object).copied().unwrap_or_default() == actor.generation
        && owns_entry_transform(stage, actor, watch, drawable)
}

fn owns_departure_head(stage: &super::Stage, actor: ActorInstance, npc: &super::Npc, watch: &PoseOwner) -> bool {
    !npc.gunout && departure_scope(stage, actor, npc.entity, watch)
        && stage.scripted_ap_routes.orders.get(&actor.object).and_then(|a| a.departure.as_ref())
            .is_some_and(|x| {
                let state = match x.phase {
                    Departing::Queued => HOLD,
                    Departing::Exit { .. } => EXIT,
                    Departing::Ordinary => RESUME_ORDINARY,
                };
                watch.slot.head == Some(state) && npc.animator.machine.state == state
            })
}

/// Original 2300A8 orders exit then ordinary through 2CF4C0. In
/// 2E6C58 the second ticket's predicate projects the last observed
/// EXIT clock by the authored fade, but cannot accept a new graph
/// without actually evaluating the intended installed lower state.
pub(super) fn prepare_owned_exit(
    stage: &mut super::Stage, npc: &mut super::Npc,
    graph: &mut crate::anim_tree::Graph, table: &crate::anim_state::StateTable,
    clips: &HashMap<u32, crate::player::ClipInfo>, sets: &crate::anim_sets::AnimSets,
) -> Result<Option<u32>> {
    let Some(watch) = stage.scripted_ap_poses.get(&npc.name) else { return Ok(None); };
    let Some(departure) = stage.scripted_ap_routes.orders.get(&npc.name).and_then(|a| a.departure.as_ref())
    else { return Ok(None); };
    if watch.entry.as_ref().is_none_or(|e| e.drawable != npc.entity) { return Ok(None); }
    if !departure_scope(stage, watch.ticket.actor, npc.entity, watch) {
        let ticket = watch.ticket;
        stage.scripted_ap_routes.remove_if_current(ticket);
        stage.scripted_ap_poses.remove(&npc.name);
        return Ok(None);
    }
    let Some(actor) = active_rescuer(stage, npc) else { return Ok(None); };
    if graph.module != sid("anim-npc") || !owns_departure_head(stage, actor, npc, watch)
        || stage.now <= departure.requested
    { return Ok(None); }
    let Some((to_exit, to_ordinary)) = &table.scripted_ap_exit else { return Ok(None); };
    let Some(clip) = clips.get(&watch.slot.exit).filter(|c| c.phase_period() > 0.) else { return Ok(None); };
    let (edge, expected, next) = match departure.phase {
        Departing::Queued => (to_exit, watch.slot.exit, Departing::Exit { observed: None }),
        Departing::Exit { observed: Some((at, phase)) } if at < stage.now &&
            to_ordinary.phase_start().is_some_and(|low|
                to_ordinary.fade.mul_add(clip.fps * clip.phase_per_frame, phase).clamp(0., 1.) >= low) =>
            (to_ordinary, sid("res-sprint-no-gun"), Departing::Ordinary),
        _ => return Ok(None),
    };
    let Some(state) = table.get(edge.target) else { return Ok(None); };
    let mut inputs = super::npc_inputs();
    inputs.info.extend([(356, watch.slot.entry), (360, watch.slot.hold), (392, watch.slot.exit)]
        .map(|(offset, id)| (offset, f32::from_bits(id))));
    let map = |id| sets.resolve(&npc.sets, id);
    let leaves = graph.evaluate_bound(state.tree, &inputs, clips, &map)?;
    if !leaves.iter().any(|l| !l.additive && !l.partial && l.weight > 0. && map(l.clip) == expected) {
        return Ok(None);
    }
    let flags = graph.dc.mem.u32(state.address + 12)?;
    if (edge.target == EXIT && flags != 0x40036) || (edge.target == RESUME_ORDINARY && flags != 0x50000) {
        return Ok(None);
    }
    let before = npc.animator.machine.state;
    npc.animator.machine.force(edge.target, edge.fade);
    let watch = stage.scripted_ap_poses.get_mut(&npc.name).expect("current AP watch");
    watch.slot.head = Some(edge.target);
    watch.slot.head_flags = flags;
    stage.scripted_ap_routes.orders.get_mut(&npc.name).expect("current AP")
        .departure.as_mut().expect("current exit ticket").phase = next;
    Ok(Some(before))
}

/// Caller has the actual same-library base submission. Lower exit
/// clock updates, the AP return bind, and independent ordinary lower
/// stop are not interchangeable. Neither writes a world transform.
pub(super) fn observe_departure_pose(
    stage: &mut super::Stage, npc: &super::Npc, pose: &[crate::player::Layer],
    clips: &HashMap<u32, crate::player::ClipInfo>,
) {
    let Some(watch) = stage.scripted_ap_poses.get(&npc.name) else { return; };
    let Some(actor) = active_rescuer(stage, npc) else { return; };
    let Some(departure) = stage.scripted_ap_routes.orders.get(&npc.name).and_then(|a| a.departure.as_ref())
    else { return; };
    if !owns_departure_head(stage, actor, npc, watch) || stage.now <= departure.requested { return; }
    let observed = |id, wanted: Option<f32>| pose.iter().any(|l| !l.additive && !l.partial
        && l.weight.is_finite() && l.weight > 0. && sid(&l.clip) == id
        && l.time.is_finite() && wanted.is_none_or(|time| (l.time-time).abs() <= 2e-5));
    match departure.phase {
        Departing::Exit { .. } => {
            let Some(clip) = clips.get(&watch.slot.exit) else { return; };
            let Some(phase) = npc.animator.scripted_ap_exit_phase(watch.slot.exit, clip) else { return; };
            if !observed(watch.slot.exit, Some(phase * clip.phase_period())) { return; }
            stage.scripted_ap_routes.orders.get_mut(&npc.name).expect("current AP")
                .departure.as_mut().expect("current exit ticket").phase =
                    Departing::Exit { observed: Some((stage.now, phase)) };
        }
        Departing::Ordinary => {
            // Native 299058 requires the separate slot-5 ordinary read
            // to release too. This lane only accepts a settled ordinary
            // controller; competing movement already fails active_rescuer.
            let Some(sample_time) = npc.animator.scripted_ap_return_sample() else { return; };
            if watch.slot.head_flags & 2 != 0
                || !observed(sid("res-sprint-no-gun"), Some(sample_time))
                || !stage.agents.get(npc.name).is_some_and(|a| !a.guard_stop_command && a.stop_ticket().is_none())
            { return; }
            let ticket = watch.ticket;
            stage.scripted_ap_poses.remove(&npc.name);
            stage.scripted_ap_routes.remove_if_current(ticket); // consumes this exact +188 once
        }
        Departing::Queued => {}
    }
}

/// Admit only the actor's existing real HOLD. A locator, navigation
/// target, state ID, or mesh with no matching slot order is insufficient.
#[allow(dead_code)]
pub(super) fn offer_bound_pose(
    stage: &mut super::Stage,
    npc: &super::Npc,
    ticket: ApproachTicket,
    slot: Slot19,
) -> bool {
    let Some(actor) = active_rescuer(stage, npc) else { return false; };
    if !still_at_terminal(stage, actor, &slot) || !stage.scripted_ap_routes.owns_bound_hold(
        &stage.scripted_aps, actor, ticket, &slot, &npc.animator.machine,
    ) {
        return false;
    }
    stage.scripted_ap_poses.insert(npc.name, PoseOwner { ticket, slot, entry: None });
    true
}

/// Ordinary locomotion must not take the HEAD from a matching AP owner
/// before the presentation evaluates its installed graph data.
pub(super) fn pose_inputs(
    stage: &mut super::Stage,
    npc: &super::Npc,
    inputs: &mut crate::anim_tree::Inputs,
) -> bool {
    let Some(watch) = stage.scripted_ap_poses.get(&npc.name) else { return false; };
    if watch.entry.as_ref().is_some_and(|entry| entry.drawable != npc.entity) {
        return false; // an additional presentation model does not retire the owner
    }
    let departing = stage.scripted_ap_routes.orders.get(&npc.name).is_some_and(|a| a.departure.is_some());
    if !active_rescuer(stage, npc).is_some_and(|actor| {
        if departing {
            owns_departure_head(stage, actor, npc, watch)
        } else if watch.entry.is_some() {
            owns_entry_transform(stage, actor, watch, npc.entity) && match watch.slot.head {
                Some(HOLD) => stage.scripted_ap_routes.owns_bound_hold(
                    &stage.scripted_aps, actor, watch.ticket, &watch.slot, &npc.animator.machine,
                ),
                Some(ENTER) => stage.scripted_ap_routes.owns_bound_head(
                    &stage.scripted_aps, actor, watch.ticket, &watch.slot, &npc.animator.machine, ENTER,
                ),
                _ => false,
            }
        } else {
            still_at_terminal(stage, actor, &watch.slot) && stage.scripted_ap_routes.owns_bound_hold(
                &stage.scripted_aps, actor, watch.ticket, &watch.slot, &npc.animator.machine,
            )
        }
    }) {
        if !departing { stage.scripted_ap_poses.remove(&npc.name); }
        return false;
    }
    inputs.info.extend([(356, watch.slot.entry), (360, watch.slot.hold), (392, watch.slot.exit)]
        .map(|(offset, id)| (offset, f32::from_bits(id))));
    if let Some(entry) = stage.scripted_ap_poses.get_mut(&npc.name).and_then(|w| w.entry.as_mut()) {
        entry.output = None; // scoped to the immediately sampled pose
        entry.contact = None;
    }
    true
}

/// Called after the real model receives its owned AP pose. This is
/// a Stage-side receipt, not yet an SSC message. Do not change root
/// ownership or infer that the pose transition has reached full weight.
pub(super) fn observe_model_pose(
    stage: &mut super::Stage,
    npc: &super::Npc,
    layers: &[crate::player::Layer],
) -> Option<ApproachTicket> {
    let actor = active_rescuer(stage, npc)?;
    let watch = stage.scripted_ap_poses.get(&actor.object)?;
    let current = if watch.entry.is_some() { owns_entry_transform(stage, actor, watch, npc.entity) }
        else { still_at_terminal(stage, actor, &watch.slot) };
    if !current || !stage.scripted_ap_routes.owns_bound_hold(
        &stage.scripted_aps, actor, watch.ticket, &watch.slot, &npc.animator.machine,
    ) || !layers.iter().any(|layer| !layer.additive && !layer.partial && layer.weight.is_finite()
        && layer.weight >= 0. && sid(&layer.clip) == watch.slot.hold)
    {
        return None;
    }
    stage.scripted_ap_routes.poll_released(
        &stage.scripted_aps, actor, watch.ticket, &watch.slot, &npc.animator.machine,
    )
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)] // the original motion consumer is independently gated
pub(super) struct EntryRoot {
    ticket: ApproachTicket,
    pub(super) local_translation: Vec3,
    pub(super) local_rotation: Quat,
    motion_weight: f32,
    phase: f32,
}

struct EntryPose {
    drawable: u32,
    previous_time: f32,
    elapsed: Option<f32>,
    output: Option<EntryRoot>,
    produced_at: Option<f64>,
    published: Option<PublishedRoot>,
    // Outer None = not yet supplied this frame. Inner None means
    // consumed; a second publisher cannot replace it.
    contact: Option<(ContactRequest, Option<ContactFrame>)>,
}

#[allow(dead_code)] // The script/navigation issuer does not use this Stage seam yet.
pub(super) fn offer_bound_entry(
    stage: &mut super::Stage,
    npc: &super::Npc,
    ticket: ApproachTicket,
    slot: Slot19,
) -> bool {
    let Some(actor) = active_rescuer(stage, npc) else { return false; };
    let Some(old) = npc.animator.scripted_ap_outgoing() else { return false; };
    if slot.head_flags & 2 == 0 || !still_at_terminal(stage, actor, &slot) || !stage.scripted_ap_routes.owns_bound_head(
        &stage.scripted_aps, actor, ticket, &slot, &npc.animator.machine, ENTER,
    ) || stage.scripted_aps.entry_reference.get(&slot.handle).is_none() {
        return false;
    }
    stage.scripted_ap_poses.insert(npc.name, PoseOwner {
        ticket, slot, entry: Some(EntryPose { drawable: npc.entity, previous_time: old.time, elapsed: None, output: None, produced_at: None, published: None, contact: None }),
    });
    true
}

#[allow(dead_code)] // Physics and SSC must not consume an unverified producer.
pub(super) fn take_entry_root(stage: &mut super::Stage, npc: &super::Npc) -> Option<EntryRoot> {
    let actor = active_rescuer(stage, npc)?;
    let watch = stage.scripted_ap_poses.get(&actor.object)?;
    if !owns_entry_transform(stage, actor, watch, npc.entity) || !stage.scripted_ap_routes.owns_bound_head(
        &stage.scripted_aps, actor, watch.ticket, &watch.slot, &npc.animator.machine, ENTER,
    ) {
        return None;
    }
    let watch = stage.scripted_ap_poses.get_mut(&actor.object)?;
    watch.entry.as_mut()?.output.take().filter(|result| result.ticket == watch.ticket)
}

/// 2E4318 -> 2D5F04 and 2D60F8 -> 1AC150. Evaluate the proved
/// two-contributor ENTER slice of the NPC root mixer from the same
/// sampled lower-pose clocks. This produces a local frame delta, not a
/// root set/teleport, a physical controller receipt or an SSC completion.
pub(super) fn observe_entry_root(
    stage: &mut super::Stage,
    npc: &super::Npc,
    controller: &[crate::player::Layer],
    clips: &HashMap<u32, crate::player::ClipInfo>,
    tick: f32,
) -> Option<()> {
    let actor = active_rescuer(stage, npc)?;
    let watch = stage.scripted_ap_poses.get(&actor.object)?;
    if !owns_entry_transform(stage, actor, watch, npc.entity) || !stage.scripted_ap_routes.owns_bound_head(
        &stage.scripted_aps, actor, watch.ticket, &watch.slot, &npc.animator.machine, ENTER,
    ) {
        return None;
    }
    let (elapsed, entry_time) = npc.animator.scripted_ap_entry_clock(watch.slot.entry)?;
    if !tick.is_finite() || tick < 0. || !stage.now.is_finite() { return None; }
    let w = crate::player::scripted_ap_entry_weight(elapsed);
    let old_id = sid("res-sprint-no-gun");
    let base: Vec<_> = controller.iter().filter(|l| !l.additive && !l.partial).collect();
    let from = base.iter().find(|row| sid(&row.clip) == old_id).copied();
    let to = base.iter().find(|row| sid(&row.clip) == watch.slot.entry).copied();
    if base.len() != usize::from(from.is_some()) + usize::from(to.is_some())
        || (w > 1e-4 && !to.is_some_and(|row| !row.looping && (row.weight-w).abs() < 2e-5
            && (row.time-entry_time).abs() < 2e-5))
        || (w <= 1e-4 && to.is_some())
        || (1.-w > 1e-4 && !from.is_some_and(|row| (row.weight-(1.-w)).abs() < 2e-5))
        || (from.is_none() && w != 1.)
    {
        return None;
    }
    let agent = stage.agents.get(actor.object)?;
    let origin = Vec3::from_array(agent.position);
    if !origin.is_finite() || !agent.yaw.is_finite() { return None; }
    let facing = Quat::from_rotation_y(agent.yaw);
    let raw = stage.scripted_aps.entry_reference.get(&watch.slot.handle)?;
    let clip = clips.get(&watch.slot.entry)?;
    if raw.samples.len() != clip.phase_frames || clip.phase_period() <= 0.
        || !(0. ..=clip.phase_period()).contains(&entry_time) {
        return None;
    }
    let (goal, rotation) = crate::player::coupled_ap_goal(&raw.align, &raw.samples, entry_time * clip.fps)?;
    let relative_ap_rotation = facing.conjugate() * raw.rotation * rotation;
    let relative_ap = facing.conjugate() * (raw.origin + raw.rotation * goal - origin);
    let watch = stage.scripted_ap_poses.get_mut(&actor.object)?;
    let motion = watch.entry.as_mut()?;
    let expected = elapsed - motion.elapsed.unwrap_or(0.);
    if motion.elapsed.is_some_and(|last| elapsed <= last) || (expected - tick).abs() > 2e-5 {
        return None;
    }
    let mut next_time = motion.previous_time;
    let mut ordinary = Vec3::ZERO;
    if let Some(from) = from {
        let old = clips.get(&old_id)?;
        let span = from.time - motion.previous_time;
        // Only the interior, single relative sprint leaf was audited.
        // Do not use ambiguous wrap, other previous clips, skipped clocks
        // or non-identity rotational deltas as a new authoritative frame.
        if old.align.len() < 2 || !(0. ..=old.phase_period()).contains(&from.time)
            || !(0. ..=old.phase_period()).contains(&motion.previous_time)
            || (span-expected).abs()>2e-5 || span < 0. {
            return None;
        }
        let (a, qa) = old.align_at(motion.previous_time);
        let (b, qb) = old.align_at(from.time);
        if qa.dot(qb).abs() < 1.-1e-6 { return None; }
        ordinary = b-a;
        next_time = from.time;
    }
    let result = EntryRoot { ticket: watch.ticket,
        local_translation: ordinary.lerp(relative_ap, w),
        local_rotation: Quat::IDENTITY.slerp(relative_ap_rotation.normalize(), w),
        motion_weight: w,
        phase: entry_time / clip.phase_period(),
    };
    if !result.local_translation.is_finite() || !result.local_rotation.is_normalized() { return None; }
    motion.previous_time = next_time;
    motion.elapsed = Some(elapsed);
    motion.output = Some(result);
    motion.produced_at = Some(stage.now);
    motion.contact = None;
    Some(())
}

/// The caller must witness the original actor correction lane. In
/// particular, a script or navigation order is not the +5876 policy
/// byte, and Nav mode 8 cannot be emulated as ordinary static contact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ContactOwner {
    pub(super) nav_mode: u32,
    pub(super) forced_grid_correction: bool,
    pub(super) nav_has_special_motion: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ContactLane {
    /// 1AF118 skips *this* NPC grid correction, not subsequent world
    /// contact. Do not infer that it permits a positional write.
    AuthoredRoot,
    /// 1AF614 and 1AF688: resolve grid/contact first, then mix the
    /// result with the generated world root by the original weight.
    Grid { fraction: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ContactRequest {
    ticket: ApproachTicket,
    drawable: u32,
    tick: f32,
    frame: f64,
    pub(super) start: Vec3,
    pub(super) desired: Vec3,
    pub(super) orientation: Quat,
    pub(super) lane: ContactLane,
    pub(super) motion_flag_weight: f32,
    owner: ContactOwner,
    residence: EntryResidence,
    contact_nav: Option<(ResidentContactMesh, usize)>,
}

pub(super) use crate::nav::local_contact::ContactOccupancy as ContactObstacleState;

/// Inputs to the checked consumer, supplied by the same-frame contact
/// owner. This boundary cannot inject a position or infer occupancy.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(super) struct ContactInputs<'a> {
    pub(super) request: ContactRequest,
    pub(super) obstacle_state: ContactObstacleState<'a>,
    pub(super) actor_feedback: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ContactFrame {
    pub(super) next: Vec3,
    pub(super) orientation: Quat,
    /// A permitted write to the AP navigation *candidate* state,
    /// not an SSC completion or publication of a physical root.
    pub(super) nav_feedback: Option<f32>,
}

// 2EC578(mode 2,0x20) takes +228 via 2E2728, not +216 or the
// minimum used by mode 0. In the verified ENTER pair the outgoing
// sprint doesn't carry flag 0x20, leaving the entry node's weight.
fn entry_contact_lane(flags: u32, motion_weight: f32, owner: ContactOwner) -> Option<ContactLane> {
    // The actual bound mode-5 entry may use the no-grid lane, but
    // support/contact for forced mode 5 is not the old mode-0 probe.
    let skip_grid = flags & 0x20 != 0 && !owner.forced_grid_correction;
    if owner.nav_has_special_motion || !(0. ..=1.).contains(&motion_weight)
        || !(owner.nav_mode == 0 || (owner.nav_mode == 5 && skip_grid))
    {
        return None;
    }
    if skip_grid {
        Some(ContactLane::AuthoredRoot)
    } else {
        Some(ContactLane::Grid { fraction: if owner.forced_grid_correction { 1. } else { 1. - motion_weight } })
    }
}

#[allow(dead_code)] // live contact-context production is an independent boundary
fn current_entry_contact(
    stage: &super::Stage, npc: &super::Npc, owner: ContactOwner,
) -> Option<ContactRequest> {
    let actor = active_rescuer(stage, npc)?;
    let watch = stage.scripted_ap_poses.get(&actor.object)?;
    if !owns_entry_transform(stage, actor, watch, npc.entity)
        || !stage.scripted_ap_routes.owns_bound_head(&stage.scripted_aps, actor, watch.ticket,
            &watch.slot, &npc.animator.machine, ENTER)
    {
        return None;
    }
    let pose = watch.entry.as_ref()?;
    let root = pose.output?;
    let elapsed = pose.elapsed?;
    if root.ticket != watch.ticket || pose.produced_at != Some(stage.now) { return None; }
    let a = stage.agents.get(actor.object)?;
    let start = Vec3::from_array(a.position);
    let body = Quat::from_rotation_y(a.yaw);
    let desired = start + body * root.local_translation;
    let orientation = (body * root.local_rotation).normalize();
    let lane = entry_contact_lane(watch.slot.head_flags, root.motion_weight, owner)?;
    let residence = entry_residence(stage, &watch.slot)?;
    let contact_nav = match lane {
        ContactLane::AuthoredRoot => None,
        ContactLane::Grid { .. } => {
            let (index, seed) = stage.navigation.find(start)?;
            let resident = stage.navigation.contact_resident(index)?;
            if (resident.mesh, seed) != stage.scripted_aps.placement(watch.ticket.ap)?.polygon {
                return None;
            }
            Some((resident, seed))
        }
    };
    Some(ContactRequest { ticket: watch.ticket, drawable: npc.entity, tick: elapsed, frame: stage.now, start,
        desired, orientation, lane, motion_flag_weight: root.motion_weight, owner, residence, contact_nav })
}

#[allow(dead_code)] // a real controller must still supply the obstacle/feedback input
pub(super) fn prepare_entry_contact(
    stage: &super::Stage, npc: &super::Npc, owner: ContactOwner,
) -> Option<ContactRequest> {
    let request = current_entry_contact(stage, npc, owner)?;
    let pose = stage.scripted_ap_poses.get(&npc.name)?.entry.as_ref()?;
    pose.contact.is_none().then_some(request)
}

/// Synchronous static-map borrow under one already-live AP request.
/// No map can be borrowed across actor/route replacement. This is not
/// an assertion that the request does not need dynamic records.
#[allow(dead_code)] // No verified live obstacle/request producer yet.
pub(super) fn inspect_static_entry_grid<T>(
    stage: &super::Stage, npc: &super::Npc, request: ContactRequest,
    observe: impl FnOnce(&crate::nav::local_contact::StaticGrid) -> T,
) -> Option<T> {
    if !matches!(request.lane, ContactLane::Grid { .. })
        || prepare_entry_contact(stage, npc, request.owner) != Some(request)
    { return None; }
    let (resident, seed) = request.contact_nav?;
    let (index, current_seed) = stage.navigation.find(request.start)?;
    if current_seed != seed || stage.navigation.contact_resident(index)? != resident { return None; }
    let mesh = stage.navigation.meshes.get(index)?;
    let grid = crate::nav::local_contact::StaticGrid::build(mesh, seed, request.start)?;
    Some(observe(&grid))
}

/// An original first sweep result under the synchronous static-map
/// lease. Not the completed 1A9E30 contact, and never a Nav-applied point.
#[allow(dead_code)] // Complete scene obstacle production and timed recovery stay gated.
pub(super) fn inspect_static_entry_sweep(
    stage: &super::Stage, npc: &super::Npc, request: ContactRequest,
) -> Option<crate::nav::local_contact::Sweep> {
    inspect_static_entry_grid(stage, npc, request, |grid| {
        grid.sweep(request.start, request.desired - request.start)
    }).flatten()
}

/// The static local solver computes the result for the current request.
/// No invented recovery budget is passed along the Stage path.
#[allow(dead_code)]
pub(super) fn inspect_static_entry_correction(
    stage: &super::Stage, npc: &super::Npc, request: ContactRequest,
) -> Option<crate::nav::local_contact::StaticCorrection> {
    inspect_static_entry_grid(stage, npc, request, |grid| {
        grid.correct(request.start, request.desired, None)
    }).flatten()
}

/// Consume a live request using the same-owner NAV map and actor sample.
/// Original 1AF688 queries 1A9E30 first, then 1AF6BC writes +436 and
/// 1AF6F8 blends the point; this stops at that contact candidate seam,
/// never physical Agent/SSC publication.
#[allow(dead_code)]
pub(super) fn record_entry_contact(
    stage: &mut super::Stage, npc: &super::Npc,
    request: ContactRequest, inputs: ContactInputs<'_>,
) -> bool {
    if inputs.request != request || prepare_entry_contact(stage, npc, request.owner) != Some(request) {
        return false;
    }
    let ContactLane::Grid { fraction } = request.lane else { return false; };
    let Some((resident, seed)) = request.contact_nav else { return false; };
    use crate::nav::local_contact::{FeedbackInput, solve_feedback};
    let Some((next, feedback)) = solve_feedback(&stage.navigation, FeedbackInput {
        resident, seed, start: request.start, desired: request.desired, fraction,
        actor_feedback: inputs.actor_feedback,
    }, inputs.obstacle_state) else { return false; };
    let Some(watch) = stage.scripted_ap_poses.get_mut(&npc.name) else { return false; };
    let Some(pose) = watch.entry.as_mut() else { return false; };
    let Some(order) = stage.scripted_ap_routes.orders.get_mut(&npc.name) else { return false; };
    if order.ticket != request.ticket || !matches!(order.state, ApproachState::GraphPending) { return false; }
    let Some((nav_actor, nav_contact)) = stage.scripted_ap_routes.nav_contact.get_mut(&npc.name)
        .filter(|(actor, _)| *actor == request.ticket.actor)
    else { return false; };
    debug_assert_eq!(*nav_actor, request.ticket.actor);
    *nav_contact = feedback; // 1AF6BC updates the Nav object before candidate publication.
    order.contact_feedback = Some(feedback); // retain the source ticket's proof, not the nav lifetime
    pose.contact = Some((request, Some(ContactFrame { next, orientation: request.orientation, nav_feedback: Some(feedback) })));
    true
}

#[allow(dead_code)]
pub(super) fn take_entry_contact(
    stage: &mut super::Stage, npc: &super::Npc, request: ContactRequest,
) -> Option<ContactFrame> {
    if current_entry_contact(stage, npc, request.owner) != Some(request) { return None; }
    let watch = stage.scripted_ap_poses.get_mut(&npc.name)?;
    let entry = watch.entry.as_mut()?;
    let (recorded_request, output) = entry.contact.as_mut()?;
    if *recorded_request != request { return None; }
    output.take()
}

/// Witnessed inputs of the ordinary actor scheduler. These are not
/// made from whether a contact candidate or an animation exists.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(super) struct EntryPublication {
    pub(super) request: ContactRequest,
    pub(super) actor_step: f32,
    pub(super) context_blocks_root: bool,
    pub(super) nav_pause: u8,
    pub(super) external_motion_owner: bool,
}

/// 1B0578 → 1AEC80, mode 0 or actual AP mode 5 with neither
/// an independent motion owner nor forced correction. 1AC150 can
/// produce a nonzero candidate on these very frames, but 1AEF68
/// clears v25 at 1AEF70 before 1AF278/F4B04. The two collision
/// bypass flags do not authorize the animation to write motion.
/// Publish the unchanged authored owner and carry the authentic
/// ENTER clock, not its discarded displacement. Other modes,
/// external owners and mandatory corrections remain gated.
#[allow(dead_code)]
pub(super) fn commit_entry_authored_root(
    stage: &mut super::Stage, npc: &super::Npc, input: EntryPublication,
) -> bool {
    let request = input.request;
    if !input.actor_step.is_finite() || input.actor_step <= 0.
        || input.context_blocks_root || input.nav_pause & 0x10 != 0 || input.external_motion_owner
        || request.lane != ContactLane::AuthoredRoot
        || prepare_entry_contact(stage, npc, request.owner) != Some(request)
        || stage.agent_boarded.contains_key(&npc.name)
        || !stage.spawners.get(&npc.name).is_some_and(|source| source.parent.is_none())
    { return false; }
    let Some(watch) = stage.scripted_ap_poses.get(&npc.name) else { return false; };
    // Same original ENTER head, independent world/local bypasses;
    // 1A67A0/F4AD8 retain the current unparented yaw in this lane.
    const AUTHORED: u32 = 0x4 | 0x10 | 0x20;
    if watch.slot.head_flags & (AUTHORED | 0x40) != AUTHORED { return false; }
    let q = Quat::from_xyzw(0., request.orientation.y, 0., request.orientation.w);
    if !request.desired.is_finite() || !q.is_finite() || q.length_squared() == 0. {
        return false;
    }
    let Some(agent) = stage.agents.get(npc.name) else { return false; };
    let position = Vec3::from_array(agent.position);
    let yaw = agent.yaw;
    if !position.is_finite() || !yaw.is_finite() { return false; }
    let Some(entry) = stage.scripted_ap_poses.get_mut(&npc.name)
        .and_then(|watch| watch.entry.as_mut())
    else { return false; };

    // The actor's attached parts and locator still receive the
    // committed same pose. Both +436 and world motion stay untouched.
    let Some(root) = entry.output.take() else { return false; };
    entry.contact = Some((request, None));
    entry.published = Some(PublishedRoot { frame: request.frame, phase: root.phase, residence: request.residence,
        position, yaw });
    stage.publish_agent_root(npc.name);
    true
}

#[cfg(test)]
pub(super) fn entry_nav_feedback(stage: &super::Stage, ticket: ApproachTicket) -> Option<f32> {
    stage.scripted_ap_routes.orders.get(&ticket.actor.object)
        .filter(|order| order.ticket == ticket).and_then(|order| order.contact_feedback)
}

#[cfg(test)]
mod contact_tests {
    #[cfg(feature="runtime")]
    #[test]
    #[ignore = "requires installed Uncharted 2 disc"]
    fn installed_static_ap_rig_uses_the_actual_resident_bank_and_pose_source() -> Result<()> {
        use super::super::{Stage, Npc, PACKAGE_LIMIT, World};
        use crate::anim_tree::Graph;
        use crysirror_core::path::{Mount,VfsPath};
        let root = std::env::var_os("UNCHARTED2_ROOT").unwrap();
        let main = std::path::Path::new(&root).join("PS3_GAME/USRDIR/build/main");
        let manifest = crate::levels(&std::fs::read_to_string(main.join("pak22.txt"))?)?;
        let archive = |name, path| super::super::tests::installed_archive(name, path);
        let levels = archive("p550-ap-foreground", "pak22.psarc")?;
        let anim = archive("p550-ap-banks", "actor27.psarc")?;
        let dc = archive("p550-ap-sets", "dc1.psarc")?;
        let binary = super::super::read_all(dc.open("anim-npc.bin")?.as_ref(), PACKAGE_LIMIT)?;
        let graph = Graph::load("anim-npc", &binary)?;
        let table = crate::anim_state::parse_module(&graph.dc, sid("anim-npc"))?;
        let set_data = super::super::read_all(dc.open("anim-sets.bin")?.as_ref(), PACKAGE_LIMIT)?;
        let sets = crate::anim_sets::AnimSets::parse(&set_data)?;
        let chain = sets.sets_for(["rescuer"]);
        let base_rig = super::super::NaughtyDogVm::npc_rig(&anim, "rescuer-base",
            &["anim-rescuer-lite".into()], &super::super::npc_controller_clips(&graph, &table, &sets, &chain))?
            .expect("normal runtime bank selection");
        let sprint = sid("res-sprint-no-gun");
        assert!(base_rig.1.iter().any(|x| sid(&x.name) == sprint));
        assert_eq!((base_rig.0.animation_bank, base_rig.0.hash), (0x597c8551, 0xf29826cf));
        let base_clips = super::super::npc_clip_infos(&base_rig.1, &sets, &chain);
        for (level,area,mark,actor,expected_bank,records) in [
            ("village-2-hub-2a","village-2-hub-2a-ingame10.pak","res-waits-17","continue-ally-start-position-57",
             "anim-village-war-02-hub.pak",[(0x4938ca0b,0x43d78),(0x42dfc97f,0x43e38),(0x890b8d5d,0x44138)]),
            ("village-3","village-3-a-1-ingame10.pak","res-waits-1","continue-ally-start-position-7",
             "anim-village-war.pak",[(0xef0815f9,0x1f2640),(0x8733b65b,0x1f2b00),(0x4ce7f279,0x1f2680)]),
        ] {
            let mut banks = RuntimeBanks::default();
            let def = &manifest[level];
            assert!(resident_packages([def], &banks.scene_packages).is_empty());
            for p in &def.packages {
                assert!(super::super::package_path(&levels,p).is_some(),"{level} archive package {p}");
                banks.note_package(p);
            }
            let sources = resident_packages([def], &banks.scene_packages);
            assert!(sources.iter().any(|p| p == expected_bank));
            let load = |file| crate::mesh::Loaded::read(anim.open(file)?.as_ref(), PACKAGE_LIMIT);
            let own = load(expected_bank)?;
            let wrong_bank = load("anim-rescuer-lite.pak")?;
            let mut modified = load(expected_bank)?;
            for &(id, offset) in &records {
                let selected = resident_anim(id,&[&own,&wrong_bank],&base_rig.0)?.unwrap();
                assert_eq!(selected.at,offset);
                assert_eq!(sid(selected.name),id);
                assert!(resident_anim(id,&[],&base_rig.0)?.is_none());
                assert!(resident_anim(id,&[&own,&modified],&base_rig.0)?.is_none(),"ambiguous duplicate: no native registration order witness");
                let cd = modified.ptr(offset+8)?;
                modified.data[cd+4..cd+8].copy_from_slice(&(base_rig.0.hash ^ 1).to_be_bytes());
                assert!(resident_anim(id,&[&own,&modified],&base_rig.0)?.is_none(),"native wrong hierarchy must not fall back");
                modified.data[offset+0x14..offset+0x18].copy_from_slice(&(base_rig.0.animation_bank ^ 1).to_be_bytes());
                assert_eq!(resident_anim(id,&[&own,&modified],&base_rig.0)?.unwrap().at,offset);
                assert!(!base_clips.contains_key(&id));
            }
            let foreground = crate::mesh::Loaded::read(levels.open(area)?.as_ref(), PACKAGE_LIMIT)?;
            let mut stage = Stage::default();
            for item in foreground.directory.items.iter().filter(|i| i.kind == "SPAWNER_GROUP") {
                for spawner in crate::scene::spawner_records(&foreground, item.payload_offset as usize)? {
                    if spawner.name == mark || spawner.name == actor { stage.install_spawner(spawner); }
                }
            }
            for mesh in crate::nav::nav_meshes(&foreground, &foreground.directory)? { stage.navigation.add(mesh); }
            let handle = stage.scripted_aps.current(sid(mark)).unwrap();
            let mut uploads = 0;
            let upload = |glb: &[u8], uploads: &mut usize| -> Result<VfsPath> {
                assert_eq!(&glb[..4], b"glTF");
                let n = u32::from_le_bytes(glb[12..16].try_into()?) as usize;
                let data: serde_json::Value = serde_json::from_slice(&glb[20..20+n])?;
                let anims = data["animations"].as_array().unwrap();
                for (id, _) in records.into_iter().chain([(sprint,0)]) {
                    assert!(anims.iter().any(|clip| clip["name"].as_str().is_some_and(|n|sid(n)==id)),
                        "actual host source missing {id:08x}");
                }
                *uploads += 1;
                Ok(VfsPath::new(Mount::Asset, "p550-original-bank.glb")?)
            };
            banks.prepare_rig("rescuer", &mut stage, &base_rig, vec![handle], Vec::new(),
                &sets, &chain, &anim, &Default::default(), |_| anyhow::bail!("absent content cannot publish"))?;
            assert!(banks.ready.is_empty());
            banks.prepare_rig("rescuer", &mut stage, &base_rig, vec![handle], sources.clone(),
                &sets, &chain, &anim, &Default::default(), |g| upload(g,&mut uploads))?;
            assert_eq!(uploads,1);
            let plan = &banks.ready["rescuer"];
            assert_eq!(plan.requests,[handle]);
            assert_eq!(plan.source,"p550-original-bank.glb");
            assert!(records.iter().all(|(id,_)| plan.clips[id].phase_period() > 0.));
            assert!(stage.scripted_aps.placement(handle).is_some());
            assert!(!World::begin_scripted_ap(&mut stage,sid(actor),sid(mark),None),
                "real assets alone may not open an SSC move");
            let npc = Npc { name:sid(actor), entity:550, guardian:false, gunout:false,
                consumed_release:None, birth:None, sensor_head:None, sensor_shoulder:None, sensor_socket:None,
                pair_pose:Vec::new(), animator:crate::player::Animator::new(crate::anim_state::Machine::new(&table)),
                sets:chain.clone(), rig:"rescuer".into() };
            assert!(banks.presentation(&stage,&npc).is_none());
            banks.prepare_rig("rescuer", &mut stage, &base_rig, vec![handle], sources.clone(),
                &sets, &chain, &anim, &Default::default(), |_| anyhow::bail!("same residency need not rebuild"))?;
            let old = stage.spawners[&sid(mark)].clone();
            stage.install_spawner(old);
            let replacement = stage.scripted_aps.current(sid(mark)).unwrap();
            assert_ne!(replacement,handle);
            assert!(stage.scripted_aps.placement(handle).is_none());
            banks.prepare_rig("rescuer", &mut stage, &base_rig, vec![replacement], sources,
                &sets, &chain, &anim, &Default::default(), |g| upload(g,&mut uploads))?;
            assert_eq!(banks.ready["rescuer"].requests,[replacement]);
            assert_eq!(banks.reset().len(),2);
            assert!(banks.ready.is_empty());
            assert!(banks.scene_packages.is_empty());
            assert_eq!(uploads,2);
        }
        Ok(())
    }

    use super::*;

    #[test]
    fn scripted_ap_only_observes_original_clock_in_range_and_current() -> Result<()> {
        #[derive(serde::Deserialize)]
        struct Snapshot { rows: Vec<Row> }
        #[derive(serde::Deserialize)]
        struct Row {
            raw: f32, multiplier: f32, refs: u16, external_pause: bool,
            dt: f32, dt_bits: u32,
        }
        let native: Snapshot = serde_json::from_str(include_str!("../../tests/data/nd-ap-stock-clock1.json"))?;
        for row in native.rows {
            let mut clock = FrameClock::default();
            let local = row.raw * row.multiplier;
            clock.open(100., 100. + f64::from(local), f64::from(row.raw), row.raw,
                if row.refs != 0 || row.external_pause { 0. } else { local }, row.multiplier);
            let expected = row.dt > 0. && row.raw <= COMMON_UNCLAMPED_SECONDS
                && row.multiplier == 1.;
            assert_eq!(clock.sample.is_some(), expected);
            if let Some(s) = clock.sample {
                assert_eq!(s.seconds.to_bits(), row.dt_bits);
            }
        }
        let mut clock = FrameClock::default();
        clock.open(3., 3.016, 0.016, 0.016, 0.016, 1.);
        let snapshot = clock.sample.unwrap();
        clock.open(3.016, 3.032, 0.130, 0.016, 0.016, 1.);
        assert!(clock.sample.is_none(), "wall interval differs from graph loop");
        clock.open(3.032, 3.052, 0.020, 0.020, 0.020, 1.);
        assert_eq!(clock.sample.unwrap().epoch,snapshot.epoch+1);
        clock.clear();
        assert!(clock.sample.is_none());
        Ok(())
    }

    #[test]
    fn mode4_gate_matches_original_ap_short_age_and_command_enqueue() -> anyhow::Result<()> {
        #[derive(serde::Deserialize)]
        struct Sample {
            mark: String, case: String, source: [f32; 3], actor: [f32; 3],
            heading: [f32; 3], feedback: f32, ticks: [u32; 2], entry: String, queued: u32,
        }
        let cases: Vec<Sample> =
            serde_json::from_str(include_str!("../../tests/data/nd-ap-mode4-enter-range.json"))?;
        let mut marks = std::collections::HashSet::new();
        assert_eq!(cases.len(), 14);
        for sample in cases {
            let id = sid(&sample.mark);
            marks.insert(id);
            let ticket = ApproachTicket { actor: ActorInstance { object: sid("rescuer"), generation: 1 },
                ap: Handle { name: id, generation: 1 }, serial: 1 };
            let frame = Mode4Frame { ticket, nav_mode: 4, request_mode: 2, entered_tick: sample.ticks[0], actor_tick: sample.ticks[1],
                actor_root: sample.actor.into(), target_root: sample.source.into(), forward: sample.heading.into() };
            let outcome = (sample.entry != "0x2c8ccc").then_some(sample.queued == 1);
            assert_eq!(frame.in_short_enter_range(sample.feedback), outcome, "{} {}", sample.mark, sample.case);
            assert!(Mode4Frame { nav_mode: 5, ..frame }.in_short_enter_range(sample.feedback).is_none());
        }
        assert_eq!(marks.len(), 2);
        Ok(())
    }

    #[test]
    fn physical_mask_uses_motion_clock_and_never_accepts_unowned_nav_mode() {
        let owner = ContactOwner { nav_mode: 0, forced_grid_correction: false, nav_has_special_motion: false };
        // Native per-head control: incoming +216=.25 and +228=.50.
        // mode0=.25, mode1=.25, mode2=.50. The AP flag on the
        // genuinely active head normally selects AuthoredRoot.
        assert_eq!(entry_contact_lane(0x40036, 0.5, owner), Some(ContactLane::AuthoredRoot));
        // With a different selected head, the layered mask can still
        // include the AP. That control applies one half of correction.
        assert_eq!(entry_contact_lane(0x50000, 0.5, owner), Some(ContactLane::Grid { fraction: 0.5 }));
        let forced = ContactOwner { forced_grid_correction: true, ..owner };
        assert_eq!(entry_contact_lane(0x40036, 0.5, forced), Some(ContactLane::Grid { fraction: 1. }));
        assert!(entry_contact_lane(0x40036, 0.5, ContactOwner { nav_mode: 8, ..forced }).is_none());
        assert!(entry_contact_lane(0x40036, 0.5, ContactOwner { nav_has_special_motion: true, ..forced }).is_none());
        assert!(entry_contact_lane(0x40036, f32::NAN, forced).is_none());
    }
}

#[cfg(all(test, feature = "runtime"))]
mod npc_attachment_tests {
    use super::*;
    use crate::{adapter::{Stage, tests::installed_archive}, mesh::Loaded, scene, ss::World};
    use anyhow::{Context, Result};
    use crysirror_core::vfs::VfsProvider;
    use crysirror_resource::read_all;
    use std::sync::Arc;

    #[test]
    #[ignore = "installed BCAS20097 Rescuer and village collision; offline Stage support ray"]
    fn installed_ordinary_rescuer_support_ray_uses_current_stage_geometry() -> Result<()> {
        use crate::adapter::{Npc, PACKAGE_LIMIT};
        use ordinary_support::{observed_receipt, receipt_for_owner, ReturnStatus};
        use crate::{dc::Dc, ss::Runtime};
        use glam::Mat4;
        #[derive(serde::Deserialize)]
        struct Row {
            tag:u32,
            flags:u8,
            #[serde(default)] root:[f32; 4],
            #[serde(default)] queued:[[f32; 4]; 2],
            current_floor:[f32; 4],
            current_normal:[f32; 4],
        }
        #[derive(serde::Deserialize)]
        struct Sample { mark:String, initial: Row, probe:HashMap<String,Row>, matched_geometry:Row }
        let samples:Vec<Sample>=serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),"/tests/data/nd-npc-support-sensor.json")))?;
        assert_eq!(samples.len(), 2);
        let levels=installed_archive("p590-native-levels","pak22.psarc")?;
        let dc=installed_archive("p590-native-ai","dc1.psarc")?;
        let anims=installed_archive("p598-native-animations","actor27.psarc")?;
        let village_ssc=read_all(dc.open("ss-village-war.bin")?.as_ref(),PACKAGE_LIMIT)?;
        let aibin=read_all(dc.open("ai.bin")?.as_ref(),PACKAGE_LIMIT)?;
        let combat=Arc::new(crate::combat::CombatData::parse(&[("ai",&aibin)])?);
        let batches: serde_json::Value=serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),"/tests/data/nd-npc-support-batch.json")))?;
        let material_rows: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),"/tests/data/nd-npc-support-material.json")))?;
        for f in samples {
            let (level, actor, reference)=match f.mark.as_str() {
                "res-waits-17"=>("village-2-hub-2a","continue-ally-start-position-57","vil3-door-a-3"),
                "res-waits-1"=>("village-3-a-1","continue-ally-start-position-7","rescuer-run-to-7-apref-1"),
                _=>anyhow::bail!("unsupported original sample"),
            };
            let name = sid(actor);
            let path = |suffix:&str|format!("{level}{suffix}.pak");
            let fg = Loaded::read(levels.open(&path("-ingame10"))?.as_ref(),PACKAGE_LIMIT)?;
            let native = Loaded::read(levels.open(&path(""))?.as_ref(),PACKAGE_LIMIT)?;
            let (geo, support_sources)=crate::collision::level_object_with_support(&native)?;
            assert!(!geo.triangles.is_empty());
            let mut stage=Stage{combat:Some(combat.clone()),..Default::default()};
            stage.navigation.add_package(&fg,&fg.directory)?;
            for item in fg.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP") {
                for sp in scene::spawner_records(&fg,item.payload_offset as usize)? {
                    if sp.name==actor || sp.name==reference { stage.install_spawner(sp); }
                }
            }
            stage.declare_npc(name);
            stage.entities.insert(name,vec![590]);
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            let mut npc = Npc {name,entity:590,guardian:false,gunout:false,
                consumed_release:None,birth:None,sensor_head:None,sensor_shoulder:None,sensor_socket:None,
                pair_pose:Vec::new(),animator:crate::player::Animator::new(crate::anim_state::Machine {
                    state:0,time:0.,previous:None,fade:0.,
                }),sets:Vec::new(),rig:"rescuer".into()};
            let scope = active_rescuer(&stage,&npc).context("actual actor")?;
            let root:[f32;3]=f.initial.root[..3].try_into()?;
            stage.agents.get_mut(name).unwrap().position=root;
            stage.publish_agent_root(name);
            assert!(ordinary_queued_support_geometry(&stage,&npc).is_none(),"no loaded ray data");
            stage.ground.add_observed_collision(&geo.triangles,&support_sources);
            assert!(ordinary_queued_support_geometry(&stage,&npc).is_none(),"unprepared is not a completed miss");
            stage.ground.prepare();
            let actual=ordinary_queued_support_geometry(&stage,&npc).context("owned placed geometry probe")?;
            assert!(actual.static_prepared);
            assert_eq!(actual.from.to_array(),f.initial.queued[0][..3]);
            assert_eq!(actual.to.to_array(),f.initial.queued[1][..3]);
            let (owner,hit)=actual.hit.context("original room solid on actual actor support segment")?;
            assert_eq!(owner,None,"actual floor has no movable owner");
            let height=actual.from.lerp(actual.to,hit.t).y;
            assert!(hit.normal[1]>0.5 && hit.t>0. && hit.t<1.);
            // Original reader consumed the same measured distance and
            // slope, not a manufactured hit at the Agent's nominal Y.
            assert_eq!((f.matched_geometry.flags,f.matched_geometry.tag),(0xc0,256));
            assert!((height-f.matched_geometry.current_floor[1]).abs()<3e-6);
            let n: [f32; 3]=f.matched_geometry.current_normal[..3].try_into()?;
            assert!(Vec3::from_array(hit.normal).abs_diff_eq(n.into(),3e-6));
            eprintln!("P590 {} {} triangles t={:.8} len={:.8} floor={:.8} normal={:?} pat={:x}",
                f.mark,geo.triangles.len(),hit.t,hit.t*actual.from.distance(actual.to),height,hit.normal,hit.pat);
            assert_eq!((f.initial.flags,f.initial.tag),(0,0x1234));
            assert_eq!((f.probe["hit-bit-without-complete"].flags,f.probe["hit-bit-without-complete"].tag),(0x40,0x1234));
            assert_eq!((f.probe["complete-miss"].flags,f.probe["complete-miss"].tag),(0x80,0));
            assert_eq!((f.probe["complete-static-hit"].flags,f.probe["complete-static-hit"].tag),(0xc0,256));
            assert_eq!((f.probe["complete-tagged-hit"].flags,f.probe["complete-tagged-hit"].tag),(0xc0,0x14f));
            assert_eq!(f.probe["complete-static-hit"].current_floor[1]-f.probe["complete-tagged-hit"].current_floor[1],0.25);

            // The actual early-read / post-props producer used by Stage,
            // not a direct current ray into the current actor result.
            let native = &batches[&f.mark];
            let npcs = std::slice::from_ref(&npc);
            let raw = 0.016_f32;
            let t = f64::from(raw);
            let start = stage.advance_play_time(t, raw, 1.);
            read_previous_support(&mut stage,npcs,start);
            finish_stage_navigation_after_props(&mut stage,npcs,start);
            assert!(ordinary_support::observed_previous_support(&stage,&npc,start).is_none(),"not same frame");
            let following = stage.advance_play_time(t*2., raw, 1.);
            read_previous_support(&mut stage,npcs,following);
            let got = ordinary_support::observed_previous_support(&stage,&npc,following).context("previous native-stage ray")?;
            let raw_hit = observed_receipt(&stage,&npc,following).context("timely completed hit")?;
            assert_eq!(raw_hit.index,Some(got.index));
            assert_eq!(raw_hit.submitted,got.submitted);
            assert!(matches!(raw_hit.status,ReturnStatus::Hit{entity:None,..}));
            let shapes = material_rows[&f.mark].as_array().context("native keyed shape results")?;
            for shape in shapes {
                let data = shape["results"].as_array().context("native supported result states")?;
                assert_eq!(data[0]["packet_tag"].as_u64(),shape["pat"].as_u64().map(|value| value & 0xffff));
                assert_eq!(data[0]["reconciles"],1);
                assert_eq!(data[1]["reconciles"],0);
                assert_eq!(data[2]["reconciles"],0);
                assert_eq!(data[3]["actor_tag"],0x1234);
                assert_eq!(data[4]["actor_tag"],0);
                assert_eq!(data[4]["reconciles"],1);
                assert_eq!(data[0]["actor_tag"],data[1]["actor_tag"]);
                assert_eq!(data[0]["actor_tag"],data[2]["actor_tag"]);
            }
            assert_eq!(actual.hit,stage.ground.character_ray_owned(actual.from.to_array(),actual.to.to_array()),
                "support provenance does not change the legacy geometry winner");
            // The real 1D4ECC slot 0, the mode-2 WWS filter, and its
            // bounded collector agree on the selected original material.
            let selected: serde_json::Value = serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),"/tests/data/nd-npc-support-filter.json")))?;
            let ray = &selected[&f.mark];
            assert_eq!(ray["query"].as_u64(),Some(0x8000001a));
            assert_eq!(ray["world_group_filter_type"],2);
            let expected=&shapes[0]["results"][0];
            let supported=got.resolved_static_support.context("unique admitted native plate")?;
            assert_eq!(Some(u64::from(supported.material_slot)),expected["packet_tag"].as_u64());
            assert_eq!(Some(u64::from(supported.actor_tag)),ray["actor_tag"].as_u64());
            assert_eq!(actual.native_ordinary_tag,ray["actor_tag"].as_u64().map(|x|x as u16));
            assert!((f64::from(supported.height)-expected["floor"][1].as_f64().unwrap()).abs()<3e-6);
            assert!((f64::from(got.metres)-ray["fraction"].as_f64().unwrap()*1.75).abs()<3e-6);
            if f.mark=="res-waits-17" {
                assert_eq!(shapes.len(),2);
                assert_eq!(ray["body_groups"],serde_json::json!([1,14]));
                assert_eq!(ray["leaf_groups"],serde_json::json!([1,14]));
                assert_eq!(ray["stock_winners"],serde_json::json!(["0430012f","0430012f"]));
                assert_eq!(ray["both_admitted"],serde_json::json!(["0430012f","0000008b"]));
                assert_eq!(ray["snow_only"],serde_json::json!(["0000008b","0000008b"]));
                assert_eq!(shapes[1]["results"][0]["actor_tag"],256);
            } else {
                assert_eq!(shapes.len(),1);
                assert_eq!(ray["stock_winners"],serde_json::json!(["17c0002b","17c0002b"]));
            }
            let mut no_source=crate::ground::Ground::default();
            no_source.add_collision(&geo.triangles);
            no_source.prepare();
            let old=no_source.npc_support_ray(Vec3::from_array(root),Vec3::Y);
            assert_eq!(old.hit,actual.hit);
            assert!(old.native_ordinary_tag.is_none(),"ownerless PAT alone cannot furnish a tag");
            let same = |v: Vec3, json: &serde_json::Value| (0..3).all(|i|
                (f64::from(v[i])-json[i].as_f64().unwrap()).abs() < 3e-6);
            assert_eq!(got.read.epoch,got.submitted.epoch+1);
            assert_eq!(got.owner.actor,scope);
            assert_eq!(got.index,0,"only one submitted hosted actor");
            assert!(same(got.start,&native["request"][0]) && same(got.end,&native["request"][1]));
            assert!(same(got.normal,&native["hit"][2]));
            assert!((f64::from(got.metres)-native["hit"][1].as_f64().unwrap()).abs()<3e-6);
            assert_eq!(native["hit"][0],0xc0);
            // The physics/provider results are unchanged by read; the
            // native Actor consumer independently replaces tag and sets
            // +441. Stage doesn't pretend the raw observation did that.
            assert_eq!(native["before_controller"]["tag"],0x1234);
            assert_eq!(native["after_controller"]["tag"],256);
            assert_eq!(native["miss"][0],0x80);
            assert_eq!(native["negative"]["no-index"][0],0x40);
            assert_eq!(native["negative"]["no-request"][0],0x40);
            assert_eq!(native["before_controller"]["root"],native["after_controller"]["root"]);
            assert_eq!(stage.agents.get(name).unwrap().position,root);
            read_previous_support(&mut stage,npcs,following);
            assert_eq!(ordinary_support::observed_previous_support(&stage,&npc,following),Some(got));

            // The next newly submitted ray is a local miss. Its earlier
            // predecessor can still be read only in its own return phase.
            stage.agents.get_mut(name).unwrap().position[1] += 500.;
            stage.publish_agent_root(name);
            assert_eq!(ordinary_support::observed_previous_support(&stage,&npc,following),Some(got));
            finish_stage_navigation_after_props(&mut stage,npcs,following);
            stage.agents.get_mut(name).unwrap().position=root;
            stage.publish_agent_root(name);
            let third=stage.advance_play_time(t*3.,raw,1.);
            read_previous_support(&mut stage,npcs,third);
            assert!(ordinary_support::observed_previous_support(&stage,&npc,third).is_none(),"hosted local miss has no native completed-miss proof");
            let miss=observed_receipt(&stage,&npc,third).context("executed hosted miss, not pending")?;
            assert_eq!((miss.index,miss.status),(Some(0),ReturnStatus::Miss));
            assert_eq!(miss.submitted,raw_hit.read);
            finish_stage_navigation_after_props(&mut stage,npcs,third);
            let fourth=stage.advance_play_time(t*4.,raw,1.);
            read_previous_support(&mut stage,&[],fourth);
            assert!(ordinary_support::observed_previous_support(&stage,&npc,fourth).is_none(),"no current drawable can't borrow another's result");
            let discarded=receipt_for_owner(&stage,raw_hit.owner,fourth).context("discarded at retrieve")?;
            assert_eq!((discarded.index,discarded.status),(Some(0),ReturnStatus::Discarded));
            finish_stage_navigation_after_props(&mut stage,npcs,fourth);
            // Even if the replacement gets the same spawner, pose and
            // drawable ID, its weak lifetime is not the original one.
            assert!(World::kill(&mut stage,name));
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            stage.agents.get_mut(name).unwrap().position=root;
            stage.publish_agent_root(name);
            let fifth=stage.advance_play_time(t*5.,raw,1.);
            read_previous_support(&mut stage,npcs,fifth);
            assert!(ordinary_support::observed_previous_support(&stage,&npc,fifth).is_none());
            finish_stage_navigation_after_props(&mut stage,npcs,fifth);
            let bad_step=stage.advance_play_time(t*7.,raw,1.);
            read_previous_support(&mut stage,npcs,bad_step);
            assert!(ordinary_support::observed_previous_support(&stage,&npc,bad_step).is_none(),"gap must not retain a ready hit");

            let root_pose=stage.poses[&name];
            // Out-of-bounds in the known palette, not an original complete
            // result, and a stale physical locator isn't evidence either.
            stage.agents.get_mut(name).unwrap().position[1] += 500.;
            assert!(ordinary_queued_support_geometry(&stage,&npc).is_none(),"root and pose publication disagree");
            stage.publish_agent_root(name);
            let loaded_miss=ordinary_queued_support_geometry(&stage,&npc).context("available palette")?;
            assert!(loaded_miss.static_prepared && loaded_miss.hit.is_none());
            stage.agents.get_mut(name).unwrap().position=root;
            stage.publish_agent_root(name);
            assert_eq!(stage.poses[&name],root_pose);

            npc.entity+=1;
            assert!(ordinary_queued_support_geometry(&stage,&npc).is_none(),"foreign drawable");
            npc.entity-=1;
            stage.poses.insert(name,Mat4::IDENTITY);
            assert!(ordinary_queued_support_geometry(&stage,&npc).is_none(),"stale body transform");
            stage.poses.insert(name,root_pose);
            assert!(World::kill(&mut stage,name));
            assert!(ordinary_queued_support_geometry(&stage,&npc).is_none(),"retired actor");
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            assert_ne!(active_rescuer(&stage,&npc),Some(scope),"same name is not the same sensor owner");
            let next_actor=active_rescuer(&stage,&npc).context("next real birth")?;
            let npcs=std::slice::from_ref(&npc);
            let tick=|s:&mut Stage| {
                let time=s.real_seconds+t;
                s.advance_play_time(time,raw,1.)
            };
            stage.agents.get_mut(name).unwrap().position=root;
            stage.publish_agent_root(name);

            // Before acquisition, actually query the installed collision. An
            // installed village primary animation is then admitted by the
            // same Stage producer used when it was loaded in the adapter.
            let frame=tick(&mut stage);
            read_previous_support(&mut stage,npcs,frame);
            finish_stage_navigation_after_props(&mut stage,npcs,frame);
            assert!(observed_receipt(&stage,&npc,frame).is_none(),"not readable in its submission phase");
            let (process,lambda,bank_path,clip_name)=if f.mark=="res-waits-17" {
                (0xea5c_feae,0x18cb0,"anim-village-war-02-hub.pak","rescuer-opens-door-vil-02")
            } else {
                (0xee9d_e319,0x20d10,"anim-village-war.pak","rescuer-opens-door-end")
            };
            let packed=Loaded::read(anims.open(bank_path)?.as_ref(),PACKAGE_LIMIT)?;
            let (_,at)=crate::anim::items(&packed).find(|(n,_)| *n==clip_name).context("real village slot24 clip")?;
            let mut rt=Runtime::new(Dc::default());
            let base=rt.dc.load(sid("ss-village-war"),&village_ssc)?.base;
            let owner=rt.spawn(process,process,None)?;
            stage.agents.party_roles.insert(sid("rescuer"),name);
            rt.run_owned_lambda_for_test(&mut stage, owner, base+lambda)?;
            let unknown=stage.npc_nav_controllers.ticket(next_actor).context("real query before script")?;
            let script=stage.animations.get_mut(&name).context("actual SSC request")?;
            assert_eq!(script.clip,sid(clip_name));
            let duration=crate::anim::duration(&packed,at)?;
            let samples=crate::anim::raw_transforms(&packed,at,sid("align")).context("original align")?
                .into_iter().map(|(v,q,_)|(v,q)).collect();
            let rate=packed.f32(packed.ptr(at+8)?+28)?;
            let (pos,quat)=script.options.locator.context("stock fixed reference")?;
            script.root=Some((samples,rate,Mat4::from_rotation_translation(
                glam::Quat::from_array(quat).normalize(),pos.into())));
            script.source=Some((bank_path.into(),clip_name.into()));
            script.begin_loaded_playback(stage.now,duration,crate::anim::looping(&packed,at)?,true);
            stage.admit_loaded_npc_script_navigation(name);
            assert!(stage.npc_script_navigation_held(next_actor));
            let held=stage.npc_nav_controllers.ticket(next_actor).context("same actor after private NAV reset")?;
            assert_ne!(held,unknown);

            let frame=tick(&mut stage);
            read_previous_support(&mut stage,npcs,frame);
            let while_owned=observed_receipt(&stage,&npc,frame).context("acquiring slot24 must not discard real queued hit")?;
            assert_eq!(while_owned.owner.actor,next_actor);
            assert!(matches!(while_owned.status,ReturnStatus::Hit{native_tag:Some(_),..}));
            assert!(ordinary_support::observed_previous_support(&stage,&npc,frame).is_none(),"motion remains forbidden");
            finish_stage_navigation_after_props(&mut stage,npcs,frame);
            World::stop_animation(&mut stage,sid("rescuer"),0,0.);
            stage.finish_npc_script_navigation_motion();
            assert!(stage.npc_script_navigation_held(next_actor),"early mode 1 is not a release");
            let frame=tick(&mut stage);
            read_previous_support(&mut stage,npcs,frame);
            let queued_while_owned=observed_receipt(&stage,&npc,frame).context("running sensor while slot24 owns lower control")?;
            assert_eq!(queued_while_owned.submitted, while_owned.read);
            assert_eq!(queued_while_owned.index,Some(0));
            assert_eq!(queued_while_owned.status,while_owned.status);
            // Release after this read (stock completion already consumed
            // bit35 before it checked +512). Neither a repeat read nor
            // the cleared animation may create a movement-lane receipt.
            World::service_animation_receipts(&mut stage);
            stage.finish_npc_script_navigation_motion();
            assert!(!stage.npc_script_navigation_held(next_actor));
            read_previous_support(&mut stage,npcs,frame);
            assert_eq!(observed_receipt(&stage,&npc,frame),Some(queued_while_owned));
            assert!(ordinary_support::observed_previous_support(&stage,&npc,frame).is_none());
            finish_stage_navigation_after_props(&mut stage,npcs,frame);
            let frame=tick(&mut stage);
            read_previous_support(&mut stage,npcs,frame);
            let later=observed_receipt(&stage,&npc,frame).context("new submission after actual release")?;
            assert_eq!(later.submitted,queued_while_owned.read);
            assert_ne!(later.submitted,queued_while_owned.submitted);
            assert!(ordinary_support::observed_previous_support(&stage,&npc,frame).is_some());
            finish_stage_navigation_after_props(&mut stage,npcs,frame);

            assert!(World::kill(&mut stage,name));
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            assert!(observed_receipt(&stage,&npc,frame).is_none(),"truly retired body has no previously completed return");
            let frame=tick(&mut stage);
            read_previous_support(&mut stage,npcs,frame);
            assert!(observed_receipt(&stage,&npc,frame).is_none(),"a new life is not the same sensor");
            let stale=receipt_for_owner(&stage,later.owner,frame).context("old submitted index is discarded")?;
            assert_eq!((stale.index,stale.status),(Some(0),ReturnStatus::Discarded));

            // The identical Stage scheduling and real actor with unloaded
            // collision does not launch any index or report a hosted miss.
            stage.ground=Default::default();
            stage.agents.get_mut(name).unwrap().position=root;
            stage.publish_agent_root(name);
            finish_stage_navigation_after_props(&mut stage,npcs,frame);
            let frame=tick(&mut stage);
            read_previous_support(&mut stage,npcs,frame);
            let pending=observed_receipt(&stage,&npc,frame).context("unadmitted provider pending")?;
            assert_eq!((pending.index,pending.status),(None,ReturnStatus::Pending));
            assert!(ordinary_support::observed_previous_support(&stage,&npc,frame).is_none());
            assert_eq!(stage.agents.get(name).unwrap().position,root,"receipt alone never writes an Actor");

        }
        Ok(())
    }

    #[derive(serde::Deserialize)]
    struct Fixture {
        area: String,
        actor: String,
        mesh: u32,
        face: usize,
        root: [f32; 3],
        off_mesh: [f32; 3],
        near_edge: [f32; 3],
        born: NativeBirth,
        owned_case: Vec<NativeStep>,
    }

    #[derive(serde::Deserialize)]
    struct SoldierRow {
        mesh: Option<u32>,
        face: Option<usize>,
        row_mesh: Option<u32>,
        active: bool,
        owner: u32,
        root: [f32; 4],
    }

    #[derive(serde::Deserialize)]
    struct SoldierFixture {
        area: String,
        actor: String,
        mesh: u32,
        face: usize,
        root: [f32; 4],
        initial: SoldierRow,
        acquired: SoldierRow,
        off: SoldierRow,
        detached: SoldierRow,
        dead: SoldierRow,
        retire: SoldierRow,
    }

    #[test]
    #[ignore = "installed original Soldier, NAV and post-Agent lifetime"]
    fn installed_ordinary_soldier_primary_uses_owned_attachment_not_projection() -> Result<()> {
        let figures: Vec<SoldierFixture> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),"/tests/data/nd-soldier-primary-attachment.json")))?;
        assert_eq!(figures.len(), 2);
        let levels = installed_archive("p580-soldier-nav-levels","pak22.psarc")?;
        let data = installed_archive("p580-soldier-nav-ai","dc1.psarc")?;
        let ai = read_all(data.open("ai.bin")?.as_ref(),super::super::PACKAGE_LIMIT)?;
        let combat = Arc::new(crate::combat::CombatData::parse(&[("ai",&ai)])?);

        for f in figures {
            let pkg = Loaded::read(levels.open(&f.area)?.as_ref(),super::super::PACKAGE_LIMIT)?;
            let mut stage = Stage { combat: Some(combat.clone()), ..Default::default() };
            stage.navigation.add_package(&pkg, &pkg.directory)?;
            let index = stage.navigation.meshes.iter().position(|m| m.id == f.mesh).context("installed Soldier NAV")?;
            let resident = stage.navigation.contact_resident(index).unwrap();
            let mut spawn = None;
            for item in pkg.directory.items.iter().filter(|x| x.kind == "SPAWNER_GROUP") {
                for sp in scene::spawner_records(&pkg,item.payload_offset as usize)? {
                    if sp.name == f.actor { spawn = Some(sp); }
                }
            }
            let spawn = spawn.context("installed Soldier spawn")?;
            assert!(spawn.parent.is_none());
            assert_eq!(spawn.process_type,sid("Soldier"));
            let name = sid(&f.actor);
            assert_eq!(spawn.position, f.root[..3]);
            stage.install_spawner(spawn);
            stage.declare_npc(name);
            stage.entities.insert(name,vec![42]);
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            let actor_id = |stage:&Stage| ActorInstance { object:name, generation:stage.binding_generation(name) };
            let who = actor_id(&stage);
            let ticket = stage.npc_nav_controllers.ticket(who).context("private owner at live birth")?;
            let root: [f32;3] = f.root[..3].try_into().unwrap();
            let mut time=0.;
            let mut begin = |stage:&mut Stage, pose:[f32;3]| {
                let dt=0.016f32;
                stage.agents.get_mut(name).unwrap().position=pose;
                time+=f64::from(dt);
                stage.advance_play_time(time,dt,1.)
            };
            let standalone = |stage:&Stage| -> Option<ResidentContactMesh> {
                // Original P579-era host prediction, used here only as
                // a red control: require exactly one containing nav.
                let centre=Vec3::from_array(stage.agents.get(name)?.position);
                let mut matches=stage.navigation.meshes.iter().enumerate()
                    .filter_map(|(i, nav)| nav.find(centre).map(|_| i));
                let m=stage.navigation.contact_resident(matches.next()?)?;
                matches.next().is_none().then_some(m)
            };
            assert_eq!(standalone(&stage),Some(resident),"the old reader already guessed a row before the Actor update");
            assert_eq!(observed_ordinary_primary(&stage,who).map(|x| x.mesh),None);
            let seed = stage.npc_nav_controllers.birth_seed_snapshot(ticket).context("stock Soldier shares verified constructor")?;
            assert_eq!((seed.resident.map(|m|m.mesh),seed.face,f.initial.row_mesh),
                (f.initial.mesh,f.initial.face,None));
            let row_matches = |stage:&Stage, who, expected:&SoldierRow| -> Result<()> {
                let frame = stage.scripted_ap_clock.sample.context("post-Agent frame")?;
                let position: [f32;3] = expected.root[..3].try_into().unwrap();
                let row = observed_ordinary_primary(stage,who).context("owned Soldier primary row")?;
                let private = stage.npc_nav_controllers.observed_selection(stage.npc_nav_controllers.ticket(who).unwrap(),
                    frame.epoch,position).context("owned same-clock controller result")?;
                assert!(row.matches_soldier_body(who,row.mesh,position.into(),0.375,0.));
                assert!(!row.matches_soldier_body(who,row.mesh,position.into(),0.5,0.));
                assert!(!row.matches_soldier_body(who,row.mesh,position.into(),0.375,1.));
                assert_eq!((private.resident.map(|m|m.mesh),private.face,row.mesh.map(|m|m.mesh)),
                    (expected.mesh,expected.face,expected.row_mesh));
                assert_eq!(stage.scripted_ap_contact_sources.soldier_source(who).is_some(),expected.active);
                let cut=OpenSynchronousContactCut::observe(stage,who,resident);
                assert_eq!(cut.ordinary_primary.same_resident,usize::from(row.mesh==Some(resident)));
                assert_eq!(cut.ordinary_primary.detached,usize::from(row.mesh.is_none()));
                assert_eq!(cut.mixed_pool,LiveFieldPublication::Unavailable);
                Ok(())
            };

            let step=begin(&mut stage,root);
            assert!(observed_primary_attachment(&stage,who).is_none());
            stage.step_agents(step);
            assert_eq!(f.acquired.face,Some(f.face));
            row_matches(&stage,who,&f.acquired)?;

            let far=f.off.root[..3].try_into().unwrap();
            let step=begin(&mut stage,far);
            assert!(observed_primary_attachment(&stage,who).is_none(),"before post-Agent cannot substitute previous frame");
            stage.step_agents(step);
            assert_eq!(standalone(&stage),None,"old nav.find rejects a valid attached row");
            row_matches(&stage,who,&f.off)?;
            assert_eq!(f.off.face,None);
            assert_eq!(f.off.row_mesh,Some(f.mesh));

            let old=stage.npc_nav_controllers.ticket(who).unwrap();
            let next=stage.npc_nav_controllers.reset_query(old).context("same actor, new NAV revision")?;
            assert_ne!(next,old);
            assert!(observed_ordinary_primary(&stage,who).is_none(),"old row cannot authorize a new selection");
            assert!(stage.scripted_ap_contact_sources.primary_attachment.contains_key(&name));
            let step=begin(&mut stage,far);
            stage.step_agents(step);
            row_matches(&stage,who,&f.detached)?;
            assert!(f.detached.active);

            let step=begin(&mut stage,root);
            stage.step_agents(step);
            row_matches(&stage,who,&f.acquired)?;
            let step=begin(&mut stage,root);
            stage.agents.get_mut(name).unwrap().set_points(0.);
            stage.step_agents(step);
            assert!(observed_ordinary_primary(&stage,who).is_none(),"dead Actor gate skips publication");
            let retained=stage.scripted_ap_contact_sources.primary_attachment[&name];
            assert_eq!(retained.attachment.mesh.map(|m|m.mesh),f.dead.row_mesh);
            assert_eq!(stage.scripted_ap_contact_sources.soldier_source(who).is_some(),f.dead.active);
            assert_eq!(f.dead.owner,f.acquired.owner);
            assert!(World::kill(&mut stage,name));
            assert_eq!(stage.scripted_ap_contact_sources.soldier_source(who).is_some(),f.retire.active);
            assert!(stage.npc_nav_controllers.ticket(who).is_none());
            assert!(!stage.scripted_ap_contact_sources.primary_attachment.contains_key(&name));
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            let replacement=actor_id(&stage);
            assert_ne!(replacement,who);
            assert!(observed_ordinary_primary(&stage,replacement).is_none());
            let step=begin(&mut stage,root);
            stage.step_agents(step);
            row_matches(&stage,replacement,&f.acquired)?;
            assert!(observed_ordinary_primary(&stage,who).is_none(),"same-spawn reused handle cannot resurrect an old row");
        }
        Ok(())
    }

    #[derive(serde::Deserialize)]
    struct NativeBirth {
        p: [f32; 4],
        initial: NativeBinding,
        after_moving: NativeBinding,
    }

    #[derive(serde::Deserialize)]
    struct NativeBinding {
        mesh: Option<u32>,
        face: Option<usize>,
        row_mesh: Option<u32>,
    }

    #[derive(serde::Deserialize)]
    struct NativeStep {
        label: String,
        stop: String,
        navctrl_packet_result: u32,
    }

    #[test]
    #[ignore = "installed BCAS20097 NPC, authored NAV grid, isolated owned Stage step"]
    fn installed_ordinary_npc_nav_publishes_primary_attachment_independent_of_face() -> Result<()> {
        let figures: Vec<Fixture> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),"/tests/data/nd-npc-primary-attachment.json")))?;
        let levels=installed_archive("p575-npc-nav-levels","pak22.psarc")?;
        let ai=installed_archive("p575-npc-nav-ai","dc1.psarc")?;
        let ai=read_all(ai.open("ai.bin")?.as_ref(), super::super::PACKAGE_LIMIT)?;
        let combat=Arc::new(crate::combat::CombatData::parse(&[("ai",&ai)])?);
        for f in figures {
            assert_eq!(f.owned_case.iter().map(|s|(s.label.as_str(),s.stop.as_str(),s.navctrl_packet_result)).collect::<Vec<_>>(),
                [("post-physics","1b0628",0),("zero-delta","1b0270",0),("script-owned","1b0270",0),
                 ("class-owned","1b0270",0),("physics-owned","1b0628",0)]);
            let pack=Loaded::read(levels.open(&f.area)?.as_ref(),super::super::PACKAGE_LIMIT)?;
            let mut stage=Stage { combat:Some(combat.clone()), ..Default::default() };
            stage.navigation.add_package(&pack,&pack.directory)?;
            let mesh_i=stage.navigation.meshes.iter().position(|m|m.id==f.mesh).context("installed NAV residence")?;
            let resident=stage.navigation.contact_resident(mesh_i).unwrap();
            let name=super::super::sid(&f.actor);
            let mut actual=false;
            for i in pack.directory.items.iter().filter(|x|x.kind=="SPAWNER_GROUP") {
                for sp in scene::spawner_records(&pack,i.payload_offset as usize)? {
                    if sp.name==f.actor {
                        assert!(sp.parent.is_none());
                        stage.install_spawner(sp);
                        actual=true;
                    }
                }
            }
            assert!(actual);
            stage.declare_npc(name);
            stage.entities.insert(name,vec![42]);
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            let who=ActorInstance{object:name,generation:stage.binding_generation(name)};
            let mut real=0.;
            let mut open=|s:&mut Stage,pos:[f32;3]|{
                let raw=0.016_f32;real+=f64::from(raw);
                // Controlled final physical root (the PPU fixture feeds
                // the same world input). Producer is the real Stage
                // step/selector, not the actor's spawn locator.
                s.agents.get_mut(name).unwrap().position=pos;
                s.advance_play_time(real,raw,1.)
            };
            let current_face=|s:&Stage,owner:ActorInstance|{
                s.npc_nav_controllers.observed_selection(s.npc_nav_controllers.ticket(owner)?,
                    s.scripted_ap_clock.sample?.epoch,s.agents.get(owner.object)?.position)
                    .and_then(|v|v.face)
            };
            assert_eq!(f.born.p[..3],stage.agents.get(name).unwrap().position,
                "the initial private query must come from the authored spawn");
            let ticket=stage.npc_nav_controllers.ticket(who).unwrap();
            let initial=stage.npc_nav_controllers.birth_seed_snapshot(ticket).context("actual supported private seed")?;
            assert_eq!(initial.resident.map(|m|m.mesh),f.born.initial.mesh);
            assert_eq!(initial.face,f.born.initial.face);
            assert_eq!(f.born.initial.row_mesh,None);
            assert!(!stage.scripted_ap_contact_sources.primary_attachment.contains_key(&name),
                "the constructor must not publish a final primary row");
            let step=open(&mut stage,f.root);
            assert!(observed_primary_attachment(&stage,who).is_none(),"requires actual post-Agent phase");
            stage.step_agents(step);
            assert_eq!(current_face(&stage,who),f.born.after_moving.face);
            assert_eq!(observed_primary_attachment(&stage,who).unwrap().mesh.map(|m|m.mesh),f.born.after_moving.row_mesh);
            assert_eq!(f.born.after_moving.mesh,f.born.after_moving.row_mesh);
            // The second authentic spawn seeds another resident. Only a
            // real reset of the same query permits the #4 test input to
            // freshly select its own mesh; first-frame position cannot.
            stage.npc_nav_controllers.reset_query(ticket).unwrap();
            let step=open(&mut stage,f.root);
            stage.step_agents(step);
            let with_face=PrimaryAttachment { mesh:Some(resident),face_policy:Some(false) };
            assert_eq!(observed_primary_attachment(&stage,who),Some(with_face), "actual mesh {:08x}, face {}",f.mesh,f.face);
            assert_eq!(current_face(&stage,who),Some(f.face));
            let cut=OpenSynchronousContactCut::observe(&stage,who,resident);
            assert_eq!(cut.published_primary_attachments,1);
            assert_eq!(cut.actor_row_publication,LiveFieldPublication::Unavailable);

            // Original controlled polygon flag changes the current face,
            // not the already attached resident or the separate +16.
            let saved_flags=stage.navigation.meshes[mesh_i].polys[f.face].flags;
            stage.navigation.meshes[mesh_i].polys[f.face].flags |= 2;
            let step=open(&mut stage,f.root);
            stage.step_agents(step);
            assert_eq!(current_face(&stage,who),None);
            assert_eq!(observed_primary_attachment(&stage,who),Some(with_face));
            stage.navigation.meshes[mesh_i].polys[f.face].flags=saved_flags;
            let step=open(&mut stage,f.off_mesh);
            stage.step_agents(step);
            assert_eq!(current_face(&stage,who),None);
            assert_eq!(observed_primary_attachment(&stage,who),Some(with_face),"held mesh remains attached outside every face");

            let previous=stage.npc_nav_controllers.ticket(who).unwrap();
            stage.npc_nav_controllers.reset_query(previous).unwrap();
            assert!(observed_primary_attachment(&stage,who).is_none(),"the old row cannot certify the reset query");
            let step=open(&mut stage,f.off_mesh);
            stage.step_agents(step);
            assert_eq!(current_face(&stage,who),None);
            assert_eq!(observed_primary_attachment(&stage,who),Some(PrimaryAttachment {mesh:None, face_policy:Some(false)}));
            assert_eq!(OpenSynchronousContactCut::observe(&stage,who,resident).published_primary_attachments,0);
            let step=open(&mut stage,f.near_edge);
            stage.step_agents(step);
            assert_eq!(current_face(&stage,who),None);
            assert_eq!(observed_primary_attachment(&stage,who),Some(with_face),"same installed point cold broad hits, independent face misses");

            let previous_mesh=stage.navigation.clone();
            stage.navigation=previous_mesh;
            assert!(observed_primary_attachment(&stage,who).is_none(),"resident replacement cannot borrow row from old pointer");
            let step=open(&mut stage,f.root);
            stage.step_agents(step);
            assert!(observed_primary_attachment(&stage,who).is_none(),"unknown transfer cannot assign a new mesh by SID");
            let ticket=stage.npc_nav_controllers.ticket(who).unwrap();
            stage.npc_nav_controllers.reset_query(ticket).unwrap();
            let step=open(&mut stage,f.root);
            stage.step_agents(step);
            assert_eq!(current_face(&stage,who),Some(f.face));
            let new=stage.navigation.contact_resident(mesh_i).unwrap();
            assert_ne!(resident,new);
            assert_eq!(observed_primary_attachment(&stage,who).unwrap().mesh,Some(new));

            // A new clock without physics, wrong physical root and
            // active native life gate must not republish previous +16.
            let step=open(&mut stage,f.root);
            stage.step_agents(0.);
            assert!(observed_primary_attachment(&stage,who).is_none());
            stage.agents.get_mut(name).unwrap().set_points(0.);
            stage.step_agents(step);
            assert!(observed_primary_attachment(&stage,who).is_none());
            assert!(stage.scripted_ap_contact_sources.primary_attachment.contains_key(&name),"dead actor's slot is retained");
            assert!(World::kill(&mut stage,name));
            assert!(!stage.scripted_ap_contact_sources.primary_attachment.contains_key(&name),"actual teardown destroys the same owner's row");
            assert!(World::spawn(&mut stage,name));
            stage.sync_agents();
            let reborn=ActorInstance{object:name,generation:stage.binding_generation(name)};
            assert_ne!(who,reborn);
            assert!(observed_primary_attachment(&stage,reborn).is_none());
            // New incarnation restores the authored seed (which need
            // not be the resident reached before actual destruction).
            let step=open(&mut stage,f.root);
            stage.step_agents(step);
            assert_eq!(observed_primary_attachment(&stage,reborn).unwrap().mesh.map(|m|m.mesh),f.born.after_moving.row_mesh);
            assert!(observed_primary_attachment(&stage,who).is_none());
        }
        Ok(())
    }

    #[test]
    #[ignore = "installed BCAS20097 authored Rescuer mode/weak row and mixed-mask probes"]
    fn installed_ordinary_rescuer_second_row_uses_its_effective_birth_and_lifetime() -> Result<()> {
        use crate::{ground::PropCollision, nav::local_contact::{ActorCircle, ActorContactRaster}};
        use glam::{Mat4, Quat};
        use serde::Deserialize;
        use super::super::PACKAGE_LIMIT;

        #[derive(Deserialize)]
        struct NativeRow {
            owned: u32,
            weak: u32,
            pos: [f32; 3],
            mesh: Option<u32>,
            radius: f32,
            f: u8,
            flags: u8,
            effective: u8,
            requested: u8,
        }
        #[derive(Deserialize)]
        struct NamedTask { full: u32, predecessor: u32, results: [u32; 5] }
        #[derive(Deserialize)]
        struct Proof {
            area: String,
            mark: String,
            mesh: u32,
            face: usize,
            shape: String,
            actor: String,
            authored_demeanor: String,
            authored: [f32; 4],
            near: [f32; 4],
            far: [f32; 4],
            nodes: [[f32; 3]; 2],
            controls: HashMap<String, NativeRow>,
            planes: HashMap<String, [String; 3]>,
            named_task: NamedTask,
        }

        let controls: Vec<Proof> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"), "/tests/data/nd-ordinary-secondary-grid.json"
        )))?;
        let level = installed_archive("p578-secondary-scene", "pak22.psarc")?;
        let art = installed_archive("p578-secondary-art", "actor27.psarc")?;
        let files = installed_archive("p578-secondary-ai-and-tasks", "dc1.psarc")?;
        let ai = read_all(files.open("ai.bin")?.as_ref(), PACKAGE_LIMIT)?;
        let combat = Arc::new(crate::combat::CombatData::parse(&[("ai", &ai)])?);
        let mut rt = crate::ss::Runtime::new(crate::dc::Dc::default());
        assert_eq!(secondary_task_override(&rt), None);
        rt.dc.load(sid("tasks"), &read_all(files.open("tasks.bin")?.as_ref(), PACKAGE_LIMIT)?)?;
        rt.inner.tasks = crate::task::Graph::read(&mut rt.dc)?;
        assert_eq!(controls.len(),2);
        for f in controls {
            let source = Loaded::read(level.open(&f.area)?.as_ref(), PACKAGE_LIMIT)?;
            let mut records = Vec::new();
            for item in source.directory.items.iter().filter(|i| i.kind == "SPAWNER_GROUP") {
                records.extend(scene::spawner_records(&source, item.payload_offset as usize)?);
            }
            let spawner = |name: &str| records.iter().find(|s| s.name == name).cloned().context("actual spawner");
            let npc = spawner(&f.actor)?;
            let requester = spawner(match f.mark.as_str() {
                "res-waits-17" => "continue-ally-start-position-126",
                "res-waits-1" => "continue-ally-start-position-9",
                _ => anyhow::bail!("unexpected installed AP witness"),
            })?;
            let shape = spawner(&f.shape)?;
            assert_eq!(f.authored[..3], npc.position);
            assert!(npc.properties.iter().any(|(k,p)| *k == 0x1d91_f3e7
                && match p { crate::ss::Property::Str(s) => s == &f.authored_demeanor,
                    crate::ss::Property::Sid(s) => *s == sid(&f.authored_demeanor), _ => false }));
            let modes = (&f.controls["live"], &f.controls["request_only"], &f.controls["effective_alternate_control"]);
            assert_eq!(rescuer_secondary_birth_mode(&npc), Some(modes.0.effective));
            assert_eq!((modes.1.effective,modes.1.radius), (modes.0.effective,modes.0.radius));
            assert_ne!(modes.1.requested,modes.1.effective);
            assert_eq!(modes.2.effective,modes.1.requested);
            assert_ne!(modes.2.radius,modes.0.radius);
            let chapter = rt.inner.tasks.find_in_node(sid("shambhala"), sid("sham-courtyard-combat"))
                .context("actual named subnode")?;
            let village = rt.inner.tasks.nodes.iter().enumerate().find_map(|(i,n)|
                n.subnodes.iter().position(|s| s.continue_allies.iter().any(|a| a == &f.actor)).map(|j|(i,j)))
                .context("original continue owner for the actor")?;
            let ch = &rt.inner.tasks.nodes[chapter.0];
            assert!(ch.edges.contains(&(f.named_task.predecessor,ch.subnodes[chapter.1].id)));
            assert_eq!(f.named_task.full,sid("shambhala-sham-courtyard-combat"));
            let predecessor = ch.subnodes.iter().find(|s|s.id==f.named_task.predecessor).unwrap();
            let [named, prior] = [ch.subnodes[chapter.1].address,predecessor.address]
                .map(|address| rt.dc.mem.u32(address+0x1c).unwrap());
            for (i,(state,pre)) in [(0,0),(0,3),(2,0),(3,3),(0,0)].into_iter().enumerate() {
                rt.dc.mem.write_u32(named,state)?;
                rt.dc.mem.write_u32(prior,pre)?;
                assert_eq!(rt.inner.tasks.named_subnode_open(&rt.dc,f.named_task.full)?,
                    f.named_task.results[i]!=0);
            }
            rt.select_task(village)?;
            let stock_gate = secondary_task_override(&rt);
            assert_eq!(stock_gate,Some(false));

            let object = Loaded::read(art.open(&format!("{}.pak", shape.art_group.as_ref()
                .context("stock foreground art")?))?.as_ref(), PACKAGE_LIMIT)?;
            let rig = crate::skeleton::of_package(&object)?.context("actual collision reference rig")?;
            let matrix = Mat4::from_rotation_translation(Quat::from_array(shape.rotation), shape.position.into());
            let geometry = PropCollision::read(&object, &|j| rig.inverse_bind.get(j)
                .map(|m| Mat4::from_cols_array(m).inverse()))?;
            let mut stage = Stage { combat: Some(combat.clone()), ..Default::default() };
            stage.navigation.add_package(&source, &source.directory)?;
            let idx = stage.navigation.meshes.iter().position(|m| m.id == f.mesh).context("real NAV")?;
            let resident = stage.navigation.contact_resident(idx).context("live NAV")?;
            let [peer, querier, blocker] = [&npc,&requester,&shape].map(|s|sid(&s.name));
            for ((record,name),entity) in [npc,requester,shape].into_iter().zip([peer,querier,blocker]).zip(100..103) {
                stage.install_spawner(record);
                stage.entities.insert(name, vec![entity]);
                if name == blocker {
                    stage.ground.add_prop_collision(entity, &geometry, matrix.to_cols_array(), false);
                } else { stage.declare_npc(name); }
                assert!(World::spawn(&mut stage,name));
            }
            stage.sync_agents();
            let incarnation=|s:&Stage, object|ActorInstance { object, generation:s.binding_generation(object) };
            let actor=incarnation(&stage,peer);
            let req=incarnation(&stage,querier);
            let step=|s:&mut Stage, rt:&crate::ss::Runtime| {
                let dt = 0.016_f32;
                let t = s.advance_play_time(s.real_seconds+f64::from(dt),dt,1.);
                s.npc_contact_secondary_override = secondary_task_override(rt);
                s.step_agents(t);
                s.sync_prop_activity();
            };
            let reset=|s:&mut Stage, o| {
                let ticket=s.npc_nav_controllers.ticket(o).expect("owned private control");
                s.npc_nav_controllers.reset_query(ticket).expect("same generation");
            };
            assert!(observed_ordinary_secondary(&stage,actor).is_none());
            stage.agents.get_mut(querier).unwrap().position=f.nodes[0];
            reset(&mut stage,req);
            step(&mut stage,&rt);
            assert!(observed_ordinary_secondary(&stage,actor).is_none(),
                "first primary attachment and second publisher can straddle a callback");
            step(&mut stage,&rt);
            let row=|s:&Stage,n:&NativeRow| -> Result<()> {
                let found=observed_ordinary_secondary(s,actor).context("live original secondary")?;
                assert_eq!(n.owned,n.weak);
                assert_eq!(n.flags,0xc8);
                assert_eq!(found.owner,actor);
                assert_eq!(found.centre,n.pos);
                assert_eq!(found.faction,n.f);
                assert_eq!(found.radius,n.radius);
                assert_eq!(found.mesh.map(|m|m.mesh),n.mesh);
                Ok(())
            };
            row(&stage,&f.controls["original_pose_published"])?;

            let original_mesh = f.controls["original_pose_published"].mesh;
            stage.agents.get_mut(peer).unwrap().position=f.near[..3].try_into().unwrap();
            assert!(observed_ordinary_secondary(&stage,actor).is_none(),"old pose is not the published new one");
            reset(&mut stage,actor);
            step(&mut stage,&rt);
            if original_mesh != Some(f.mesh) {
                assert!(observed_ordinary_secondary(&stage,actor).is_none(),"transferred primary isn't the secondary's earlier copy");
            }
            step(&mut stage,&rt);
            row(&stage,modes.0)?;

            let planes=|s:&Stage, requester, key:&str| -> Result<()> {
                let cut=OpenSynchronousContactCut::observe(s,requester,resident);
                assert_eq!(cut.mixed_pool,LiveFieldPublication::Unavailable);
                let rel=cut.relation_header.context("real published relations")?;
                let shapes=s.object_navigation.known_ordinary_actor_footprints(&s.navigation,cut.objects,resident,rel)
                    .context("current convex row")?;
                let mut circles = Vec::<ActorCircle>::new();
                if let Some(r)=observed_ordinary_primary(s,actor)
                    && let Some(c)=r.foreign_circle(requester,resident,rel).unwrap() {circles.push(c);}
                let second=visit_ordinary_secondaries(s,resident,|r| {
                    if r.owner==actor && let Some(c)=r.foreign_circle(requester,resident,rel).unwrap() {circles.push(c);}
                });
                assert_eq!(cut.ordinary_secondary,second);
                let (raw,_) = ActorContactRaster::build(&s.navigation,resident,f.face,f.nodes.map(Vec3::from_array),
                    &circles,&shapes).context("bounded same-clock masks")?.native_hashes(f.nodes[0].into());
                assert_eq!(raw.map(|x|format!("{x:016x}")),f.planes[key],"{} {key}",f.mark);
                Ok(())
            };
            planes(&stage,req,"live")?;
            let flags=stage.navigation.meshes[idx].polys[f.face].flags;
            stage.navigation.meshes[idx].polys[f.face].flags |= 2;
            step(&mut stage,&rt);
            stage.navigation.meshes[idx].polys[f.face].flags=flags;
            row(&stage,&f.controls["no_face"])?;
            planes(&stage,req,"no_face")?;
            planes(&stage,actor,"self_excluded")?;

            if modes.0.effective==2 {
                assert_eq!(secondary_task_override(&rt),Some(false));
                rt.dc.mem.write_u32(named,2)?;
                stage.npc_contact_secondary_override=secondary_task_override(&rt);
                assert!(observed_ordinary_secondary(&stage,actor).is_none(),"late task gate change invalidates the old field");
                step(&mut stage,&rt);
                assert_eq!(observed_ordinary_secondary(&stage,actor).unwrap().radius,1.5);
                planes(&stage,req,"named_task_override")?;
                rt.select_task(village)?;
            }
            reset(&mut stage,actor);
            stage.agents.get_mut(peer).unwrap().position=f.far[..3].try_into().unwrap();
            step(&mut stage,&rt);
            assert!(observed_ordinary_secondary(&stage,actor).is_none(),"the actual detach publishes on the separate body callback");
            step(&mut stage,&rt);
            row(&stage,&f.controls["detached"])?;
            planes(&stage,req,"detached")?;
            reset(&mut stage,actor);
            stage.agents.get_mut(peer).unwrap().position=f.near[..3].try_into().unwrap();
            step(&mut stage,&rt); step(&mut stage,&rt);
            planes(&stage,req,"live")?;
            stage.agents.get_mut(peer).unwrap().request_demeanor(modes.1.requested);
            step(&mut stage,&rt);
            assert!(observed_ordinary_secondary(&stage,actor).is_none(), "a request does not prove animator-effective posture");
            assert!(observed_ordinary_primary(&stage,actor).is_some());
            assert!(World::kill(&mut stage,peer));
            assert!(stage.scripted_ap_contact_sources.secondary_birth.get(&peer).is_none());
            assert!(observed_ordinary_secondary(&stage,actor).is_none());
            assert!(stage.nav_contact_relations.replace_pair(1,1,0));
            assert!(World::spawn(&mut stage,peer));
            stage.sync_agents();
            let reborn = incarnation(&stage,peer);
            assert_ne!(actor,reborn);
            assert_eq!(stage.scripted_ap_contact_sources.rescuer[&peer].registration_kinds,[1,4,0]);
            assert!(stage.nav_contact_relations.replace_pair(1,1,1));
            step(&mut stage,&rt); step(&mut stage,&rt);
            assert!(observed_ordinary_secondary(&stage,reborn).is_none(), "friendly now cannot lend a birth object");
            assert!(OpenSynchronousContactCut::observe(&stage,req,resident).ordinary_secondary.not_registered>0);
        }
        Ok(())
    }

    #[test]
    #[ignore = "installed BCAS20097 owned ordinary primary and authored convex fixtures"]
    fn installed_ordinary_primary_rows_feed_local_contact_without_requiring_face() -> Result<()> {
        use crate::{ground::PropCollision, nav::local_contact::{ActorCircle, ActorContactRaster}};
        use glam::{Mat4, Quat};
        use serde::Deserialize;
        use super::super::PACKAGE_LIMIT;

        #[derive(Deserialize)]
        struct NativeRow {
            owned: u32,
            weak: u32,
            pos: [f32; 3],
            mesh: Option<u32>,
            radius: f32,
            lead: [f32; 2],
            f: u8,
            flags: u8,
            face: Option<usize>,
        }
        #[derive(Deserialize)]
        struct Case {
            raw: [String; 3],
            count: usize,
        }
        #[derive(Deserialize)]
        struct LeadControl {
            parked: [f32; 2],
            moving: [f32; 2],
            min_dt: f32,
        }
        #[derive(Deserialize)]
        struct Proof {
            area: String,
            mark: String,
            mesh: u32,
            face: usize,
            shape: String,
            actor: String,
            authored: [f32; 4],
            near: [f32; 4],
            far: [f32; 4],
            nodes: [[f32; 3]; 2],
            live: NativeRow,
            no_face: NativeRow,
            detached: NativeRow,
            lead_controls: LeadControl,
            states: HashMap<String, Case>,
        }

        let controls: Vec<Proof> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"), "/tests/data/nd-ordinary-primary-grid.json"
        )))?;
        assert_eq!(controls.len(), 2);
        let level = installed_archive("p576-primary-scene", "pak22.psarc")?;
        let art = installed_archive("p576-primary-art", "actor27.psarc")?;
        let ai = installed_archive("p576-primary-ai", "dc1.psarc")?;
        let ai = read_all(ai.open("ai.bin")?.as_ref(), PACKAGE_LIMIT)?;
        let combat = Arc::new(crate::combat::CombatData::parse(&[("ai", &ai)])?);
        for f in controls {
            let source = Loaded::read(level.open(&f.area)?.as_ref(), PACKAGE_LIMIT)?;
            let mut records = Vec::new();
            for item in source.directory.items.iter().filter(|i| i.kind == "SPAWNER_GROUP") {
                records.extend(scene::spawner_records(&source, item.payload_offset as usize)?);
            }
            let spawner = |name: &str| records.iter().find(|s| s.name == name).cloned().context("actual spawner");
            let mark = spawner(&f.mark)?;
            let npc = spawner(&f.actor)?;
            let query_name = match f.mark.as_str() {
                "res-waits-17" => "continue-ally-start-position-126",
                "res-waits-1" => "continue-ally-start-position-9",
                _ => anyhow::bail!("unverified fixture"),
            };
            let requester = spawner(query_name)?;
            let shape = spawner(&f.shape)?;
            let ids = [sid(&npc.name), sid(&requester.name), sid(&shape.name)];
            let [peer, querier, blocker] = ids;
            assert_eq!(f.authored[..3], npc.position);
            // P555 is a controlled two-node query in the installed
            // AP's local area, not the AP's original spawner locator.
            assert!(Vec3::from_array(mark.position).distance(f.nodes[1].into()) < 2.);
            let object = Loaded::read(art.open(&format!("{}.pak",
                shape.art_group.as_ref().context("stock object art")?))?.as_ref(), PACKAGE_LIMIT)?;
            let rig = crate::skeleton::of_package(&object)?.context("actual collision reference rig")?;
            let matrix = Mat4::from_rotation_translation(Quat::from_array(shape.rotation),
                Vec3::from_array(shape.position));
            let geometry = PropCollision::read(&object, &|j| rig.inverse_bind.get(j)
                .map(|m| Mat4::from_cols_array(m).inverse()))?;

            let mut stage = Stage { combat: Some(combat.clone()), ..Default::default() };
            stage.navigation.add_package(&source, &source.directory)?;
            let mesh_i = stage.navigation.meshes.iter().position(|m| m.id == f.mesh).context("real NAV")?;
            let resident = stage.navigation.contact_resident(mesh_i).context("live NAV")?;
            for ((record, name), index) in [npc, requester, shape].into_iter().zip(ids).zip(100..103) {
                stage.install_spawner(record);
                stage.entities.insert(name, vec![index]);
                if name == blocker {
                    stage.ground.add_prop_collision(index, &geometry, matrix.to_cols_array(), false);
                } else {
                    stage.declare_npc(name);
                }
                assert!(World::spawn(&mut stage, name));
            }
            stage.sync_agents();
            let incarnation = |s: &Stage, object| ActorInstance { object, generation: s.binding_generation(object) };
            let request = incarnation(&stage, querier);
            let player = incarnation(&stage, peer);
            let reset = |s: &mut Stage, a| {
                let ticket = s.npc_nav_controllers.ticket(a).expect("ordinary NPC controller");
                s.npc_nav_controllers.reset_query(ticket).expect("same live binding");
            };
            let mut time = 0.;
            let mut start_step = |s: &mut Stage| {
                time += f64::from(0.016_f32);
                let seconds = s.advance_play_time(time, 0.016, 1.);
                s.sync_prop_activity();
                seconds
            };
            let set = |s: &mut Stage, who, p: [f32; 3]| { s.agents.get_mut(who).unwrap().position = p; };
            let nodes = f.nodes.map(Vec3::from_array);
            let check = |s: &Stage, requester, name, expected_foreign| -> Result<()> {
                let cut = OpenSynchronousContactCut::observe(s, requester, resident);
                assert_eq!(cut.mixed_pool, LiveFieldPublication::Unavailable);
                assert_eq!(cut.actor_row_publication, LiveFieldPublication::Unavailable);
                assert_eq!(cut.ordinary_primary.unobserved, 0, "{} {name}", f.mark);
                let relation = cut.relation_header.context("published relation")?;
                let shapes = s.object_navigation.known_ordinary_actor_footprints(
                    &s.navigation, cut.objects, resident, relation,
                ).context("actual bounded convex subset")?;
                let mut actors = Vec::new();
                let updated = visit_ordinary_primaries(s, resident, |row| {
                    if let Some(c) = row.foreign_circle(requester, resident, relation).unwrap() {
                        actors.push(c);
                    }
                });
                assert_eq!(updated, cut.ordinary_primary);
                assert_eq!(actors.len(), expected_foreign, "{} {name}", f.mark);
                let raster = |rows: &[ActorCircle]| ActorContactRaster::build(
                    &s.navigation, resident, f.face, nodes, rows, &shapes,
                );
                let (raw, selected) = raster(&actors).context("real hosted primary+object local raster")?
                    .native_hashes(nodes[0]);
                let expected = &f.states[name];
                assert_eq!(raw.map(|h| format!("{h:016x}")), expected.raw, "{} {name}", f.mark);
                assert_eq!(selected.is_some(), expected.count == 2, "{} {name}", f.mark);
                if name == "primary_and_object" {
                    // .5m was the earlier geometry witness, not the
                    // installed radius. The whole raw route distinguishes it.
                    let wrong = [ActorCircle::Primary { centre: f.live.pos.into(), radius: 0.5 }];
                    let (wrong, _) = raster(&wrong).context("forced .5m control")?.native_hashes(nodes[0]);
                    assert_ne!(wrong[1], raw[1]);
                }
                Ok(())
            };
            let assert_row = |s: &Stage, native: &NativeRow| -> Result<()> {
                let row = observed_ordinary_primary(s, player).context("published real weak-owned primary")?;
                assert_eq!(native.owned, native.weak);
                assert_eq!(native.lead, [0.; 2]); // stock constructor reference
                assert_eq!(native.flags & !0x02, 0xd0);
                assert_eq!(row.owner, player);
                assert_eq!(row.body, NpcPrimaryBody { centre: native.pos, radius: native.radius, faction: native.f });
                assert_eq!(row.mesh.map(|m| m.mesh), native.mesh);
                assert_eq!(row.face_policy, Some(native.flags & 2 != 0));
                let clock = s.scripted_ap_clock.sample.unwrap();
                let ticket = s.npc_nav_controllers.ticket(player).unwrap();
                assert_eq!(s.npc_nav_controllers.observed_selection(ticket, clock.epoch, native.pos)
                    .and_then(|sel| sel.face), native.face);
                Ok(())
            };

            set(&mut stage, querier, f.nodes[0]);
            reset(&mut stage, request);
            let seconds = start_step(&mut stage);
            assert_eq!(OpenSynchronousContactCut::observe(&stage, request, resident).ordinary_primary.unobserved, 2);
            stage.step_agents(seconds);
            let initial_foreign = usize::from(observed_ordinary_primary(&stage, player).unwrap().mesh == Some(resident));
            check(&stage, request, "authored_pose", initial_foreign)?;
            // Change only the current body: no owned receipt and no
            // inference from the old PPU row or this new position.
            let near = f.near[..3].try_into().unwrap();
            set(&mut stage, peer, near);
            let stale = OpenSynchronousContactCut::observe(&stage, request, resident);
            assert_eq!(stale.ordinary_primary.unobserved, 1);
            assert!(observed_ordinary_primary(&stage, player).is_none());
            reset(&mut stage, player);
            let seconds = start_step(&mut stage);
            assert!(observed_ordinary_primary(&stage, player).is_none());
            stage.step_agents(seconds);
            assert_row(&stage, &f.live)?;
            check(&stage, request, "primary_and_object", 1)?;

            // Controlled lower motion receipt: on original code this
            // difference publishes a nonzero lead even with the same
            // current stock geometry. The hosted stationary consumer
            // must refuse it and not substitute the old .5 fixture.
            let lead = &f.lead_controls;
            assert_eq!(lead.parked, [0.; 2]);
            assert!((lead.moving[0] * lead.min_dt - 0.125).abs() < 1e-6);
            assert!((lead.moving[1] * lead.min_dt + 0.0625).abs() < 1e-6);
            let old = [near[0] - 0.125, near[1], near[2] + 0.0625];
            finish_agent_steps(&mut stage, seconds, std::iter::once((peer, Some(old))));
            assert!(observed_primary_body(&stage, player).is_some());
            assert!(observed_primary_attachment(&stage, player).is_some());
            assert!(observed_ordinary_primary(&stage, player).is_none());
            let incomplete = OpenSynchronousContactCut::observe(&stage, request, resident);
            assert_eq!(incomplete.ordinary_primary.unobserved, 1);
            assert_eq!(incomplete.published_primary_attachments, 2,
                "Unknown lead must not erase either proven mesh attachment");

            let flags = stage.navigation.meshes[mesh_i].polys[f.face].flags;
            stage.navigation.meshes[mesh_i].polys[f.face].flags |= 2;
            let seconds = start_step(&mut stage);
            stage.step_agents(seconds);
            assert_row(&stage, &f.no_face)?;
            stage.navigation.meshes[mesh_i].polys[f.face].flags = flags;
            check(&stage, request, "attached_no_face", 1)?;

            assert!(World::request_nav_blocker_shape(&mut stage, blocker, false));
            check(&stage, request, "primary_only", 1)?;
            assert!(World::request_nav_blocker_shape(&mut stage, blocker, true));
            check(&stage, request, "primary_only", 1)?; // until the real post-pose producer
            stage.sync_prop_activity();
            check(&stage, request, "primary_and_object", 1)?;

            // Different incarnation field in the requester. Original fixture
            // explicitly retired other synthetic requester's own slots.
            assert!(World::kill(&mut stage, querier));
            check(&stage, player, "self_excluded", 0)?;
            reset(&mut stage, player);
            let far = f.far[..3].try_into().unwrap();
            set(&mut stage, peer, far);
            let seconds = start_step(&mut stage);
            stage.step_agents(seconds);
            assert_row(&stage, &f.detached)?;
            assert_eq!(OpenSynchronousContactCut::observe(&stage, request, resident).ordinary_primary.detached, 1);
            check(&stage, request, "detached_live", 0)?;

            set(&mut stage, peer, near);
            let seconds = start_step(&mut stage);
            stage.step_agents(seconds);
            check(&stage, request, "primary_and_object", 1)?;
            assert!(World::kill(&mut stage, peer));
            check(&stage, request, "retired_primary", 0)?;
            assert!(World::spawn(&mut stage, peer));
            stage.sync_agents();
            assert_ne!(incarnation(&stage, peer), player);
            assert!(observed_ordinary_primary(&stage, player).is_none());
            assert_eq!(OpenSynchronousContactCut::observe(&stage, request, resident).ordinary_primary.unobserved, 1);
        }
        Ok(())
    }
}
