// SPDX-License-Identifier: MPL-2.0
//! BCAS20097's synchronous static branch of the actor-local navigation mask.
//! This is a NAV polygon raster, not a replacement for physical collision.
use super::{
    NavMesh, Navigation, POLY_BLOCKED, POLY_LINK,
    object_face::{ObjectFootprint, ObjectFootprintProbe},
};
use glam::{Quat, Vec2, Vec3};
use std::collections::VecDeque;

const SIDE: usize = 128;
const CELL: f32 = 0.25; // 2B7200
const HALF: f32 = SIDE as f32 * CELL * 0.5;
type Plane = [u128; SIDE];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cell {
    Outside,
    Blocked,
    Clear,
}

/// Only the first native grid traversal, before 1A9E30's additional
/// edge adjustment, tangential sweep, or nearest-cell recovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SweepEnd {
    OutsideStart,
    BlockedStart,
    Blocked,
    Reached,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sweep {
    pub(crate) end: SweepEnd,
    pub(crate) position: Vec3,
    pub(crate) normal: Vec3,
    pub(crate) blocked_cell: Option<u16>,
    pub(crate) last_cell: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum StaticCorrection {
    Traversed {
        first: Sweep,
        inset: Vec3,
        second: Option<Sweep>,
        position: Vec3,
    },
    /// The bounded native search has no free center; keep the pre-step position.
    NoLegalOrigin {
        position: Vec3,
    },
    /// The shape of recovery is known but no same-owner frame budget was supplied.
    NeedsRecovery {
        target: Vec3,
    },
    Recovered {
        target: Vec3,
        position: Vec3,
    },
}

/// Verified single-root ordinary weights only. No other Nav
/// mode, debug override, special root flag or collision owner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum OrdinaryContactMode {
    #[allow(dead_code)] // original mode-2/no-direction control
    NoDisplacement,
    Direction(Vec3),
}

/// The two original local stages; never an Actor transform or receipt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OrdinaryContactProposal {
    pub(crate) first: StaticCorrection,
    pub(crate) second: StaticCorrection,
    pub(crate) position: Vec3,
}

/// Native +16 is a resident mesh *instance*, not just its SID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ResidentContactMesh {
    pub(crate) mesh: u32,
    pub(crate) generation: u64,
}

// Native identity is a resident pointer. Distinct incarnations must
// stay distinct across scene clear, Navigation copies, and table reuse.
fn new_contact_generation() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let mut current = NEXT.load(Ordering::Relaxed);
    loop {
        let next = current.checked_add(1).expect("navigation contact identity overflow");
        match NEXT.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(generation) => return generation,
            Err(observed) => current = observed,
        }
    }
}

impl ResidentContactMesh {
    pub(crate) fn fresh(mesh: u32) -> Self {
        Self { mesh, generation: new_contact_generation() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RectangleTicket {
    index: usize,
    generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RectangleQuery {
    owner: ResidentContactMesh,
    observed: u64,
}

#[derive(Debug)]
struct Rectangle {
    owner: Option<ResidentContactMesh>,
    object: u32,
    ticket: RectangleTicket,
    points: [Vec3; 4],
    ordinary: Option<OrdinaryRectangle>,
    /// Row +16. Detaching is not unregistering the weak owner.
    attached: bool,
    /// ProcessGameObject+256, independent of row +16.
    requested: bool,
}

#[derive(Debug)]
struct OrdinaryRectangle {
    anchor: Vec3,
    last_footprint: Option<ObjectFootprint>,
    // Unsupported data is not a proven empty record for a census.
    reliable: bool,
}

/// The installed authored rectangle and upright convex object subset,
/// not a complete census of dynamic scene bodies. The native table always scans 256
/// slots (+136 capacity); vacant and retired slots do not add occupancy.
#[derive(Debug)]
pub(crate) struct RectangularContacts {
    rows: Vec<Option<Rectangle>>,
    epoch: u64,
}

impl Default for RectangularContacts {
    fn default() -> Self {
        Self { rows: Vec::new(), epoch: new_contact_generation() }
    }
}

/// The synchronous local producer's complete enumeration for this
/// same resident NAV instance. Missing/unsupported bodies are not
/// silently translated into a rectangle or an empty table.
#[allow(dead_code)] // complete live producer is still independent
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContactRow {
    Rectangle(RectangleTicket),
    Unsupported,
}

#[allow(dead_code)] // only the local module produces complete witnesses so far
#[derive(Clone, Copy, Debug)]
pub(crate) enum ContactOccupancy<'a> {
    Unavailable,
    /// Independent zero-row observation (native +136 is capacity).
    ObservedRecords(usize),
    Registered {
        table: &'a RectangularContacts,
        observed: RectangleQuery,
        live: &'a [ContactRow],
    },
}

#[allow(dead_code)] // live runtime general obstacle census is a separate producer
impl RectangularContacts {
    /// 102DAC reads rectangle schema, then 2AC618 allocates first
    /// available slot. This takes an already confirmed resident NAV
    /// instance; it does not adopt raw spawner data on unrelated meshes.
    pub(crate) fn register(
        &mut self, mesh: &NavMesh, owner: ResidentContactMesh, source: &crate::scene::SpawnerRecord,
    ) -> Option<RectangleTicket> {
        if source.process_type != 0xdadf_1043 || mesh.id != owner.mesh
            || mesh.parent.is_some() || source.parent.is_some() { return None; }
        let object = crate::dc::sid(&source.name);
        let standard_half_extent = |key| source.properties.iter().find_map(|(name, prop)| match prop {
            crate::ss::Property::Float(f) if *name == key && f.is_finite() && *f > 0. => Some(*f*0.5),
            _ => None,
        });
        let width = standard_half_extent(0x1745_a49f)?;
        let depth = standard_half_extent(0x1ec7_9ff1)?;
        let center = Vec3::from_array(source.position);
        let orientation = glam::Quat::from_array(source.rotation);
        if !center.is_finite() || !orientation.is_normalized() || mesh.find(center).is_none() {
            return None;
        }
        // 102B58 → 2AB6A0 stores XZ of the four rotated local offsets
        // in perimeter order. 2B48AC..2B4E18 adds the current center
        // before rasterizing. The two resident horizontal rectangles
        // only affect the local navigation mask, not world collision.
        let ex = orientation * Vec3::new(width, 0., 0.);
        let ez = orientation * Vec3::new(0., 0., depth);
        let points = [-ex-ez, -ex+ez, ex+ez, ex-ez].map(|p| center + p);
        if points.iter().any(|p| !p.is_finite()) { return None; }
        self.allocate(object, Some(owner), points, true, None)
    }

    /// FB3C8 → 2AC618 creates a detached type-3 row, then FB298
    /// can publish immediately. The object, not the mesh, owns this
    /// lease, including on miss/disable and through a valid relocation.
    pub(crate) fn register_ordinary(&mut self, object: u32, anchor: Vec3) -> Option<RectangleTicket> {
        if !anchor.is_finite() { return None; }
        self.allocate(object, None, [Vec3::ZERO; 4], false,
            Some(OrdinaryRectangle { anchor, last_footprint: None, reliable: false }))
    }

    fn allocate(&mut self, object: u32, owner: Option<ResidentContactMesh>,
        points: [Vec3; 4], attached: bool, ordinary: Option<OrdinaryRectangle>) -> Option<RectangleTicket> {
        if self.rows.iter().flatten().any(|r| r.object == object) { return None; }
        let index = self.rows.iter().position(Option::is_none).unwrap_or(self.rows.len());
        if index >= 256 { return None; }
        let epoch = new_contact_generation();
        let ticket = RectangleTicket { index, generation: epoch };
        let row = Some(Rectangle { owner, object, ticket, points, ordinary, attached, requested: false });
        if index == self.rows.len() {
            self.rows.push(row);
        } else {
            self.rows[index] = row;
        }
        self.epoch = epoch;
        Some(ticket)
    }

    /// FB298 updates the default anchor before the dirty bit; FB028
    /// clears active +16 on refresh and only a successful F7F60 writes
    /// a replacement. Anchor-only updates do not redo the face or corners.
    pub(crate) fn step_ordinary(
        &mut self, nav: &Navigation, ticket: RectangleTicket, anchor: Option<Vec3>,
        refresh: Option<ObjectFootprintProbe>,
    ) -> bool {
        let Some(Some(row)) = self.rows.get_mut(ticket.index) else { return false; };
        if row.ticket != ticket { return false; }
        let Some(shape) = row.ordinary.as_mut() else { return false; };
        let resident_is_current = |owner| nav.meshes.iter().enumerate()
            .any(|(i, _)| nav.contact_resident(i) == Some(owner));
        let old = (row.owner, row.attached, row.requested, shape.anchor, shape.last_footprint, shape.reliable);
        if let Some(anchor) = anchor.filter(|p| p.is_finite()) {
            shape.anchor = anchor;
        }
        if anchor.is_none_or(|p| !p.is_finite()) || row.owner.is_some_and(|o| !resident_is_current(o)) {
            // A stale lease cannot adopt a replacement mesh, even a
            // reload of the same SID. The birth owner must retire it.
            shape.reliable = false;
            row.attached = false;
            row.requested = false;
        } else if let Some(result) = refresh {
            row.attached = false;
            row.requested = false;
            shape.reliable = false;
            match result {
                ObjectFootprintProbe::Hit(footprint) if resident_is_current(footprint.hit.resident) => {
                    row.owner = Some(footprint.hit.resident);
                    row.attached = true;
                    shape.last_footprint = Some(footprint);
                    shape.reliable = true;
                }
                ObjectFootprintProbe::Miss => shape.reliable = true,
                _ => {}
            }
        }
        if row.attached && let Some(footprint) = shape.last_footprint {
            row.points = footprint.offsets.map(|p| shape.anchor + Vec3::new(p.x, 0., p.y));
        }
        let changed = (row.owner, row.attached, row.requested, shape.anchor, shape.last_footprint, shape.reliable) != old;
        if changed { self.epoch = new_contact_generation(); }
        true
    }

    /// Read only the shape producer's row that actually belongs to
    /// this object and residency. The native detached (+16 zero) state
    /// is not equivalent to an absent ticket or unresolved geometry.
    pub(crate) fn current_ordinary_anchor(
        &self, navigation: &Navigation, object: u32, ticket: RectangleTicket,
    ) -> Result<Option<Vec3>, ()> {
        let row = self.rows.get(ticket.index).and_then(Option::as_ref).ok_or(())?;
        let shape = row.ordinary.as_ref().ok_or(())?;
        if row.ticket != ticket || row.object != object || !shape.reliable {
            return Err(());
        }
        if !row.attached { return Ok(None); }
        let resident = row.owner.ok_or(())?;
        if !navigation.meshes.iter().enumerate().any(|(i, _)| navigation.contact_resident(i) == Some(resident)) {
            return Err(());
        }
        Ok(Some(shape.anchor))
    }

    #[cfg(test)]
    pub(crate) fn ordinary_receipt(&self, ticket: RectangleTicket) -> Option<(Vec3, ObjectFootprint)> {
        let row = self.rows.get(ticket.index)?.as_ref()?;
        let shape = row.ordinary.as_ref()?;
        if row.ticket != ticket || !row.attached || !shape.reliable { return None; }
        Some((shape.anchor, shape.last_footprint?))
    }

    /// 2AC9B8 clears the registered slot, but not the table's capacity.
    /// A Rust ticket includes the generation so a late old producer
    /// cannot clear a different entity now occupying the same slot.
    pub(crate) fn retire(&mut self, ticket: RectangleTicket) -> bool {
        let Some(row) = self.rows.get_mut(ticket.index) else { return false; };
        if row.as_ref().is_none_or(|r| r.ticket != ticket) { return false; }
        let epoch = new_contact_generation();
        *row = None;
        self.epoch = epoch;
        true
    }

    /// F44D0 on the verified rectangular rows. Disable
    /// clears only participation and its request bit; the object keeps
    /// its lease/corners. Enable changes intent, not mesh attachment.
    /// Other movement/re-registration producers remain independent.
    pub(crate) fn set_requested(&mut self, ticket: RectangleTicket, enabled: bool) -> bool {
        let Some(Some(row)) = self.rows.get_mut(ticket.index) else { return false; };
        if row.ticket != ticket { return false; }
        let evidence_changed = if !enabled && let Some(shape) = row.ordinary.as_mut() {
            !std::mem::replace(&mut shape.reliable, true)
        } else { false };
        if evidence_changed || row.requested != enabled || (!enabled && row.attached) {
            row.requested = enabled;
            if !enabled { row.attached = false; }
            self.epoch = new_contact_generation();
        }
        true
    }

    /// Validate all physical leases in this independently owned
    /// structural registry. Its completeness does not stand in for
    /// the original mixed global 256-slot table.
    fn actor_rows(
        &self, navigation: &Navigation, observed: RectangleQuery,
        request: ResidentContactMesh, tickets: &[RectangleTicket],
    ) -> Option<Vec<&Rectangle>> {
        let loaded = |resident| navigation.meshes.iter().enumerate()
            .any(|(i, _)| navigation.contact_resident(i) == Some(resident));
        if observed != self.query(request) || tickets.len() > 256 || !loaded(request) { return None; }
        let mut seen = [false; 256];
        let mut rows = Vec::with_capacity(tickets.len());
        for &ticket in tickets {
            let row = self.rows.get(ticket.index)?.as_ref()?;
            if row.ticket != ticket || std::mem::replace(&mut seen[ticket.index], true)
                || row.ordinary.as_ref().is_some_and(|s| !s.reliable)
                || (row.attached && row.owner.is_none_or(|o| !loaded(o)))
            {
                return None;
            }
            rows.push(row);
        }
        (self.rows.iter().flatten().count() == rows.len()).then_some(rows)
    }

    #[cfg(test)]
    pub(crate) fn excludes_from_actor_grid(
        &self, navigation: &Navigation, observed: RectangleQuery,
        request: ResidentContactMesh, tickets: &[RectangleTicket],
    ) -> bool {
        self.actor_rows(navigation, observed, request, tickets).is_some_and(|rows| {
            rows.into_iter().all(|row| !row.attached || row.owner != Some(request))
        })
    }

    /// 2B48AC..2B4E18 uses the current same-mesh type-3 ordinary
    /// footprint in the raw layer before actor circles. No pre-link
    /// parent, alternate rectangle producer, or stale row is inferred.
    pub(crate) fn actor_ordinary_footprints(
        &self, navigation: &Navigation, observed: RectangleQuery, request: ResidentContactMesh,
        tickets: &[RectangleTicket], relations: ActorNavRelations,
    ) -> Option<Vec<&[Vec3; 4]>> {
        let permits = relations.permits_rescuer_candidate(0)?; // 2AB878 structural default
        let mut footprints = Vec::new();
        for row in self.actor_rows(navigation, observed, request, tickets)? {
            if row.attached && row.owner == Some(request) {
                row.ordinary.as_ref()?; // same-resident legacy producer is not certified here
                if permits { footprints.push(&row.points); }
            }
        }
        Some(footprints)
    }

    #[cfg(test)]
    pub(crate) fn registered_actor_fixture_rows(
        &self, request: ResidentContactMesh,
    ) -> (RectangleQuery, Vec<RectangleTicket>) {
        (self.query(request), self.rows.iter().flatten().map(|row| row.ticket).collect())
    }

    pub(crate) fn query(&self, owner: ResidentContactMesh) -> RectangleQuery {
        RectangleQuery { owner, observed: self.epoch }
    }

    fn covers(
        &self, owner: ResidentContactMesh, query: RectangleQuery, live: &[ContactRow],
    ) -> bool {
        if query != self.query(owner) || live.len() > 256 { return false; }
        let mut seen = [false; 256];
        for record in live {
            let ContactRow::Rectangle(ticket) = record else { return false; };
            let Some(Some(row)) = self.rows.get(ticket.index) else { return false; };
            if row.owner != Some(owner) || row.ticket != *ticket || seen[ticket.index]
                || row.ordinary.as_ref().is_some_and(|s| !s.reliable) { return false; }
            seen[ticket.index] = true;
        }
        !self.rows.iter().flatten().any(|row| row.ordinary.as_ref().is_some_and(|s| !s.reliable))
            && self.rows.iter().flatten().filter(|row| row.owner == Some(owner)).count() == live.len()
    }

    // This local proof enumerates the current set of rectangles ONLY.
    // Missing caller proof of other obstacle types is never zero.
    pub(crate) fn build_local_grid(
        &self, mesh: &NavMesh, owner: ResidentContactMesh, seed: usize, root: Vec3, query: RectangleQuery,
    ) -> Option<StaticGrid> {
        if owner != query.owner || owner.mesh != mesh.id || query.observed != self.epoch { return None; }
        if self.rows.iter().flatten().any(|row| row.ordinary.as_ref().is_some_and(|s| {
            !s.reliable || (row.attached && row.owner.is_some_and(|o| o.mesh == owner.mesh && o != owner))
        })) {
            // Reject the same-ID/new-residency read even before the
            // object's next FB298 step is able to retire participation.
            return None;
        }
        let rectangles = self.rows.iter().flatten()
            .filter(|r| r.owner == Some(owner) && r.attached).map(|r| &r.points);
        StaticGrid::from_mesh(mesh, seed, root, rectangles)
    }
}

/// Input to native 1A9E30, already bound to a single controller request;
/// the actor+5924 scalar is copied independently of geometric truncation.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct FeedbackInput {
    pub(crate) resident: ResidentContactMesh,
    pub(crate) seed: usize,
    pub(crate) start: Vec3,
    pub(crate) desired: Vec3,
    pub(crate) fraction: f32,
    pub(crate) actor_feedback: f32,
}

/// 1AF688 → 1A9E30 → 1AF6BC/1AF6F8, the supported local-grid
/// candidate only. The caller owns the one-shot Nav feedback write;
/// a candidate does not publish a final physical actor position.
#[allow(dead_code)]
pub(crate) fn solve_feedback(
    navigation: &super::Navigation, input: FeedbackInput, occupancy: ContactOccupancy<'_>,
) -> Option<(Vec3, f32)> {
    let FeedbackInput { resident, seed, start, desired, fraction, actor_feedback } = input;
    if !(0. ..=1.).contains(&fraction) || !actor_feedback.is_finite() { return None; }
    let (index, current_seed) = navigation.find(start)?;
    if current_seed != seed || navigation.contact_resident(index)? != resident { return None; }
    let mesh = navigation.meshes.get(index)?;
    let grid = match occupancy {
        ContactOccupancy::ObservedRecords(0) => StaticGrid::build(mesh, seed, start)?,
        ContactOccupancy::Registered { table, observed, live }
            if table.covers(resident, observed, live) =>
                table.build_local_grid(mesh, resident, seed, start, observed)?,
        _ => return None,
    };
    let StaticCorrection::Traversed { position, .. } = grid.correct(start, desired, None)?
        else { return None; }; // no witnessed recovery clock or world admission
    let delta = position - desired;
    let next = Vec3::new(delta.x.mul_add(fraction, desired.x),
        delta.y.mul_add(fraction, desired.y), delta.z.mul_add(fraction, desired.z));
    next.is_finite().then_some((next, actor_feedback))
}

/// 2AEF88's native same-face short circuit. No floor projection,
/// cross-face search, clearance adjustment or motion is done here.
pub(crate) fn same_ordinary_face(
    nav: &super::Navigation, resident: ResidentContactMesh, face: usize, nodes: [Vec3; 2],
) -> Option<usize> {
    let locate = |point| {
        let mut hits = nav.meshes.iter().enumerate()
            .filter_map(|(m, mesh)| mesh.find(point).map(|f| (m, f)));
        let hit = hits.next()?;
        hits.next().is_none().then_some(hit)
    };
    if nodes.iter().any(|p| !p.is_finite()) { return None; }
    let (index, found) = locate(nodes[0])?;
    let mesh = nav.meshes.get(index)?;
    let poly = mesh.polys.get(face)?;
    if face != found || locate(nodes[1])? != (index, found)
        || mesh.parent.is_some() || nav.contact_resident(index)? != resident
        || poly.flags & (POLY_LINK | POLY_BLOCKED) != 0 || !(3..=4).contains(&poly.count)
    { return None; }
    // A point on a shared edge can be assigned either face by the
    // wider lookup. This same-face shortcut only admits strict interior.
    let strict_interior = |world: Vec3| {
        let point = world - mesh.origin;
        (0..poly.count).all(|n| {
            let a = poly.vertices[n];
            let b = poly.vertices[(n+1) % poly.count];
            (b.x-a.x) * (point.z-a.z) - (b.z-a.z) * (point.x-a.x) < 0.
        })
    };
    nodes.into_iter().all(strict_interior).then_some(index)
}

/// Synchronous local product for the proven adjacent-cell solver.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct AdjacentPath {
    pub(crate) terminal: Vec3,
    pub(crate) distance: f32,
}

impl AdjacentPath {
    /// Only this grid's 2B7200/2AFA00 default cell is represented.
    /// 2ADFE4 compares Nav+416 against Body's last node horizontally,
    /// not the actor or the plan origin. Its first gate is strict.
    /// 2CAD00 then consumes the separately published path metric
    /// Body+288 and the current ordinary slot's approach allowance.
    pub(crate) fn allows_direction_mode(self, requested: Vec3, slot_allowance: f32) -> bool {
        adjacent_terminal_gate(requested, self.terminal, self.distance, slot_allowance)
    }
}

pub(crate) fn adjacent_terminal_gate(requested: Vec3, terminal: Vec3, distance: f32,
    slot_allowance: f32) -> bool {
    let delta = requested - terminal;
    let horizontal = delta.x.mul_add(delta.x, delta.z * delta.z).sqrt();
    horizontal < CELL * std::f32::consts::SQRT_2
        && distance.is_finite() && distance >= 0.
        && slot_allowance.is_finite() && slot_allowance >= 0.
        && distance <= 0.5_f32.max(slot_allowance)
}

/// Separate 2ACD78 -> 2B1460/2B1B60 product for the proven empty
/// zero-clearance case: two open side-neighbor cells along the exact
/// short segment. Recovered, redirected, multi-cell and dynamically
/// occupied queries require their own solver, not a direct-path fallback.
#[allow(dead_code)] // the Stage has no complete live census producer yet
pub(crate) fn adjacent_static_path(
    nav: &super::Navigation, resident: ResidentContactMesh, face: usize,
    nodes: [Vec3; 2], occupancy: ContactOccupancy<'_>,
) -> Option<AdjacentPath> {
    if !matches!(occupancy, ContactOccupancy::ObservedRecords(0)) { return None; }
    let index = same_ordinary_face(nav, resident, face, nodes)?;
    let grid = StaticGrid::build(nav.meshes.get(index)?, face, nodes[0])?;
    grid.adjacent_path(nodes)
}

/// The already-published 85BA0 header, not the mutable source faction
/// matrix. 2B4328 treats hostile candidates as absent when the original
/// ordinary AP request's work+24 bit0 is clear. The remaining relation
/// policies/packet variants are intentionally not represented here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ActorNavRelations([u8; 18]);

/// Faction source table (86020/85A88) and the independently published
/// contact-table header (2B5920 -> 2AC794 -> 85BA0). Actor faction writes
/// are not this source, and readers do not publish it on demand.
///
/// Stage supplies the verified single-player default source. The real
/// retail override dispatch is still unmapped; this header is an exact
/// observation of the hosted source only, not a complete retail cut.
pub(crate) struct ContactRelationPublisher {
    source: [[u32; 12]; 12],
    observation: Option<(f64, ActorNavRelations)>,
}

impl Default for ContactRelationPublisher {
    fn default() -> Self {
        Self { source: crate::npc::DEFAULT_RELATIONS.map(|row| row.map(u32::from)), observation: None }
    }
}

impl ContactRelationPublisher {
    /// 85A88 replaces both words, including when left == right, and
    /// does not touch the previously published table. The game-side
    /// producers of source overrides are not dispatched by Stage yet.
    #[allow(dead_code)]
    pub(crate) fn replace_pair(&mut self, left: usize, right: usize, relation: u32) -> bool {
        if left >= 12 || right >= 12 { return false; }
        self.source[left][right] = relation;
        self.source[right][left] = relation;
        true
    }

    /// The source word read at birth by 85A58, not a header bit.
    pub(crate) fn source_pair(&self, left: usize, right: usize) -> Option<u32> {
        self.source.get(left)?.get(right).copied()
    }

    #[cfg(test)]
    pub(crate) fn source(&self) -> [[u32; 12]; 12] { self.source }

    /// Drop the hosted cutoff on restart or frame entry, not the
    /// relation source. A zero-duration tick can reuse the same time.
    pub(crate) fn invalidate_observation(&mut self) {
        self.observation = None;
    }

    /// Original synchronous 1DEA90 performs this after 1DE3B0 when
    /// the actor loop is taken. Rebuild all 144 bits, treating exactly
    /// word value 2 as hostile. No writes to registrations or actor IDs.
    pub(crate) fn publish_after_npc_step(&mut self, frame: f64) {
        if !frame.is_finite() {
            self.invalidate_observation();
            return;
        }
        let mut header = [0; 18];
        for (index, &value) in self.source.iter().flatten().enumerate() {
            if value == 2 {
                header[index / 8] |= 1 << (index & 7);
            }
        }
        self.observation = Some((frame, ActorNavRelations(header)));
    }

    pub(crate) fn observed_header(&self, frame: f64) -> Option<ActorNavRelations> {
        let (published, snapshot) = self.observation?;
        (published == frame).then_some(snapshot)
    }
}

impl ActorNavRelations {
    #[allow(dead_code)] // independent native module witnesses, not the Stage publisher
    pub(crate) fn from_published_header(header: [u8; 18]) -> Self { Self(header) }

    pub(crate) fn permits_rescuer_candidate(self, faction: usize) -> Option<bool> {
        if faction >= 12 { return None; }
        let index = 12 + faction; // requester faction 1, 12×12 relation bits
        Some(self.0[index / 8] & (1 << (index & 7)) == 0)
    }
}

/// The raw fields of the original zero-lead, attached circle rows.
/// Only the complete actor roster consumer may construct these.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ActorCircle {
    DefaultSoldier(Vec3),
    Primary { centre: Vec3, radius: f32 },
    Separation { centre: Vec3, radius: f32 },
}

/// 2B4328 produces raw polygon, local route, and separation planes
/// before 2B4080 and the reachability pass. 2B487C writes the primary
/// to route; 2B4E98 writes a Rescuer's separate companion layer.
#[allow(dead_code)] // triggered by a complete local controller snapshot only
pub(crate) struct ActorContactRaster {
    origin: Vec3,
    occupied: Plane,
    route: Plane,
    separation: Plane,
}

#[allow(dead_code)]
impl ActorContactRaster {
    pub(crate) fn build(
        nav: &super::Navigation, resident: ResidentContactMesh, face: usize,
        nodes: [Vec3; 2], rows: &[ActorCircle], footprints: &[&[Vec3; 4]],
    ) -> Option<Self> {
        if rows.iter().filter(|r| !matches!(r, ActorCircle::Separation { .. })).count() > 100 {
            return None; // do not assume which native main candidate survives the slot cap
        }
        let index = same_ordinary_face(nav, resident, face, nodes)?;
        let (origin, occupied) = StaticGrid::raster_mesh(
            nav.meshes.get(index)?, face, nodes[0], footprints.iter().copied(),
        )?;
        let mut route = occupied;
        let mut separation = [0; SIDE];
        for row in rows {
            let (centre, radius, companion) = match *row {
                ActorCircle::DefaultSoldier(centre) => (centre, 0.375, false),
                ActorCircle::Primary { centre, radius } => (centre, radius, false),
                ActorCircle::Separation { centre, radius } => (centre, radius, true),
            };
            let delta = centre - nodes[0];
            if !delta.is_finite() || !radius.is_finite() || radius <= 0. { return None; }
            let xz = delta.x.mul_add(delta.x, delta.z * delta.z);
            if !native_circle_range(xz, HALF + radius)? { continue; }
            if companion {
                raster_circle(&mut separation, origin, centre, radius)?;
                continue;
            }
            // 2B4774's directional exception is false when both bound
            // rows have the proved +32 zero lead. The next strict gate
            // is *3D* distance < radius + 1.25m.
            let xyz = (delta.x * delta.x + delta.y * delta.y) + delta.z * delta.z;
            if native_circle_range(xyz, radius + 1.25)? {
                raster_circle(&mut route, origin, centre, radius)?;
            }
        }
        Some(Self { origin, occupied, route, separation })
    }

    pub(crate) fn adjacent_path(self, nodes: [Vec3; 2]) -> Option<AdjacentPath> {
        // Native locally reachable points can be recovered/redirected.
        // This scoped consumer only publishes the original direct pair.
        self.selected(nodes[0])?.adjacent_path(nodes)
    }

    pub(crate) fn ordinary_contact_proposal(&self, start: Vec3, body: Quat, local: Vec3,
        mode: OrdinaryContactMode) -> Option<OrdinaryContactProposal> {
        self.selected(start)?.ordinary_contact_proposal(start, body, local, mode)
    }

    fn selected(&self, root: Vec3) -> Option<StaticGrid> {
        StaticGrid::from_raster(self.origin, root, self.occupied, self.route)
    }

    #[cfg(test)]
    pub(crate) fn native_hashes(&self, root: Vec3) -> ([u64; 3], Option<[u64; 2]>) {
        ([self.occupied, self.route, self.separation].map(hash_plane),
            self.selected(root).map(|grid| grid.hashes()))
    }
}

/// PPU reciprocal-square-root estimates are refined before the
/// comparative branch. Refuse numerically ambiguous cutoff cases
/// rather than guessing which side of a native last-bit tie wins.
fn native_circle_range(distance_squared: f32, limit: f32) -> Option<bool> {
    let boundary = limit * limit;
    let tolerance = boundary * (8. * f32::EPSILON);
    (distance_squared.is_finite() && (distance_squared - boundary).abs() > tolerance)
        .then_some(distance_squared < boundary)
}

/// 2B3828 -> 2B35A0: an XZ disk scanned at row centres. The +0.5
/// X bias precedes span truncation; the Z span also uses +0.5 but
/// the maximum row/column is exclusive. Negative spans clip, not wrap.
fn raster_circle(plane: &mut Plane, origin: Vec3, centre: Vec3, radius: f32) -> Option<()> {
    let local = (centre - origin) / CELL;
    let x = local.x + 0.5;
    let z = local.z;
    let radius = radius / CELL;
    if !x.is_finite() || !z.is_finite() || !radius.is_finite() || radius <= 0. { return None; }
    let lo = ((z - radius + 0.5) as i32).max(0);
    let hi = ((z + radius + 0.5) as i32).min(SIDE as i32);
    let radius_squared = radius * radius;
    for row in lo..hi {
        let relative = (row as f32 + 0.5) - z;
        let remaining = (-relative).mul_add(relative, radius_squared);
        let half = remaining.max(0.).sqrt();
        // VMX refines its sqrt estimate before truncation. Leave
        // last-bit ambiguous nonzero spans unresolved rather than
        // deciding an unevidenced boundary cell on another CPU.
        let uncertain = |edge: f32| (edge - edge.round()).abs() <= 8. * f32::EPSILON * half.max(1.);
        if half > 0. && (uncertain(x - half) || uncertain(x + half)) { return None; }
        let a = ((x - half) as i32).max(0);
        let b = ((x + half) as i32).min(SIDE as i32);
        for col in a..b { plane[row as usize] |= mask(col as usize); }
    }
    Some(())
}

impl StaticGrid {
    fn adjacent_path(&self, nodes: [Vec3; 2]) -> Option<AdjacentPath> {
        let (x, z) = cell_index(self.origin, nodes[0])?;
        let (a, b) = cell_index(self.origin, nodes[1])?;
        let delta = nodes[1] - nodes[0];
        if x.abs_diff(a) + z.abs_diff(b) != 1
            || self.classify(nodes[1]) != Cell::Clear
            || self.sweep(nodes[0], delta)?.end != SweepEnd::Reached
        { return None; }
        let distance = delta.x.mul_add(delta.x, delta.z * delta.z).sqrt();
        (distance.is_finite() && distance > 0.).then_some(AdjacentPath { terminal: nodes[1], distance })
    }
}

pub(crate) struct StaticGrid {
    origin: Vec3,
    /// Bit X is stored MSB-first, as in 2AFAA8/1AA2C8.
    occupied: Plane,
    selected: Plane,
}

fn mask(x: usize) -> u128 {
    1 << (SIDE - 1 - x)
}

impl StaticGrid {
    /// 2ACED4 → 2ACD78 → 2B6E28 → 2B4EB8 → 2B4328,
    /// for an unparented resident poly, no dynamic records, and radius
    /// mode zero. This fixture branch owns no tasks nor physics writes.
    /// A caller must independently establish that it wants the static
    /// subset, not that its real world happens to contain no obstacles.
    pub(crate) fn build(mesh: &NavMesh, seed: usize, root: Vec3) -> Option<Self> {
        Self::from_mesh(mesh, seed, root, std::iter::empty())
    }

    fn from_mesh<'a>(
        mesh: &NavMesh, seed: usize, root: Vec3, rectangles: impl Iterator<Item = &'a [Vec3; 4]>,
    ) -> Option<Self> {
        let (origin, occupied) = Self::raster_mesh(mesh, seed, root, rectangles)?;
        Self::from_raster(origin, root, occupied, occupied)
    }

    fn raster_mesh<'a>(
        mesh: &NavMesh, seed: usize, root: Vec3, rectangles: impl Iterator<Item = &'a [Vec3; 4]>,
    ) -> Option<(Vec3, Plane)> {
        if mesh.parent.is_some()
            || !root.is_finite()
            || !mesh.origin.is_finite()
            || mesh.find(root) != Some(seed)
            || mesh.polys.len() > 255
        {
            return None;
        }
        // 2B0498: the addition of 0.5 precedes truncation even on the
        // negative axes. A floor/round on world coordinates is different.
        let snap = |v: f32| (((v - HALF) / CELL) + 0.5).trunc() * CELL;
        let origin = Vec3::new(snap(root.x), root.y, snap(root.z));
        let middle = Vec2::new(origin.x + HALF, origin.z + HALF);
        if !origin.is_finite() || !middle.is_finite() {
            return None;
        }
        let mut occupied = [u128::MAX; SIDE];
        let mut discovered = [false; 256];
        let mut queue = VecDeque::from([seed]);
        discovered[seed] = true;
        // 2B4C0C–2B4DC0 admits neighbours only through edges within
        // the horizontally projected radius. Do not raster an entire
        // file just because several polygons overlap an apparent floor.
        while let Some(index) = queue.pop_front() {
            let poly = mesh.polys.get(index)?;
            if poly.flags & POLY_BLOCKED != 0 {
                continue;
            }
            if poly.flags & POLY_LINK != 0 || !(3..=4).contains(&poly.count) {
                return None;
            }
            let verts = poly.vertices.map(|v| mesh.origin + v);
            if verts[..poly.count].iter().any(|v| !v.is_finite()) {
                return None;
            }
            raster_polygon(&mut occupied, origin, &verts[..poly.count], false);
            for i in 0..poly.count {
                let other = usize::from(poly.neighbours[i]);
                if other == 255 || discovered[other] {
                    continue;
                }
                if mesh.polys.get(other).is_none() {
                    return None;
                }
                let a = Vec2::new(verts[i].x, verts[i].z);
                let b = Vec2::new(verts[(i + 1) % poly.count].x, verts[(i + 1) % poly.count].z);
                let d = b - a;
                let t =
                    ((middle - a).dot(d) / d.length_squared().max(f32::MIN_POSITIVE)).clamp(0., 1.);
                if (a + d * t).distance_squared(middle) < HALF * HALF {
                    discovered[other] = true;
                    queue.push_back(other);
                }
            }
        }
        for rectangle in rectangles {
            // 2B4E18 uses the *same* scan converter with blocked=1,
            // before perimeter closure and the seed's reachability flood.
            raster_polygon(&mut occupied, origin, rectangle, true);
        }
        Some((origin, occupied))
    }

    fn from_raster(origin: Vec3, root: Vec3, occupied: Plane, route: Plane) -> Option<Self> {
        // 2AFC98 mode 0 copies the raw raster; verified foreign
        // primary rows extend that copy, not the raw polygon plane.
        // 2B4080 closes the perimeter and diagonals before flood.
        let mut bounded = route;
        for (z, bits) in bounded.iter_mut().enumerate() {
            let d = z.min(SIDE - 1 - z);
            let offset = (38usize.saturating_sub(d)).max(1);
            let edge = (1u128 << offset) - 1;
            *bits |= if d == 0 {
                u128::MAX
            } else {
                edge | (edge << (SIDE - offset))
            };
        }
        let (x, z) = cell_index(origin, root)?;
        if bounded[z] & mask(x) != 0 {
            // The producer's alternative 2B4E34 nearest-seed route
            // is independent. Absence isn't an all-clear empty grid.
            return None;
        }
        // 2B3360 propagates horizontally on each row and vertically
        // between rows. Store the complement of that seed's component.
        let selected = flood(&bounded, x, z).map(|r| !r);
        Some(Self {
            origin,
            occupied,
            selected,
        })
    }

    pub(crate) fn classify(&self, point: Vec3) -> Cell {
        let Some((x, z)) = cell_index(self.origin, point) else {
            return Cell::Outside;
        };
        if self.selected[z] & mask(x) == 0 {
            Cell::Clear
        } else {
            Cell::Blocked
        }
    }

    /// 2B0C10 → 2B0784, traversing only the effective, mode-0 static
    /// mask. The native caller still owns any subsequent slide/recovery.
    pub(crate) fn sweep(&self, start: Vec3, delta: Vec3) -> Option<Sweep> {
        if !start.is_finite() || !delta.is_finite() {
            return None;
        }
        let still = |end, cell| Sweep {
            end,
            position: start,
            normal: Vec3::ZERO,
            blocked_cell: cell,
            last_cell: cell,
        };
        let Some((x, z)) = cell_index(self.origin, start) else {
            return Some(still(SweepEnd::OutsideStart, None));
        };
        let mut cell = [x as i32, z as i32];
        let index = |[x, z]: [i32; 2]| -> u16 { (z as usize * SIDE + x as usize) as u16 };
        let blocked = |[x, z]: [i32; 2]| self.selected[z as usize] & mask(x as usize) != 0;
        if blocked(cell) {
            return Some(still(SweepEnd::BlockedStart, Some(index(cell))));
        }
        let local = (start - self.origin) / CELL;
        let stride = delta / CELL;
        if !stride.is_finite() || !(start + delta).is_finite() {
            return None;
        }
        let coord = [local.x, local.z];
        let motion = [stride.x, stride.z];
        let signs = motion.map(|d| if d < 0. { -1 } else { 1 });
        // 2B0990/2B09B4: for an axis below FLT_MIN use an
        // unreachable t=2, rather than multiplying zero by infinity.
        let reciprocal = motion.map(|d| {
            if d.abs() < f32::MIN_POSITIVE {
                0.
            } else {
                d.recip()
            }
        });
        let offset = std::array::from_fn::<_, 2, _>(|i| {
            if reciprocal[i] == 0. {
                2.
            } else {
                -coord[i] * reciprocal[i]
            }
        });
        let mut boundary =
            std::array::from_fn::<_, 2, _>(|i| (cell[i] + i32::from(signs[i] > 0)) as f32);
        let time = |i: usize, v: f32| v.mul_add(reciprocal[i], offset[i]);
        let extent = |i| time(i, if signs[i] > 0 { SIDE as f32 - 0.5 } else { 0.5 });
        let limit = 1.0f32.min(extent(0)).min(extent(1));
        for _ in 0..=2 * SIDE {
            let tx = time(0, boundary[0]);
            let tz = time(1, boundary[1]);
            // 2B0AD8 uses a strict compare. True corner ties visit
            // Z first; a vector just to either side can differ.
            let (i, t) = if tx < tz { (0, tx) } else { (1, tz) };
            if t > limit {
                // The verified static bordered plane cannot leave its
                // extent before meeting a blocked cell. Do not alias the
                // separate original extent-only code 3 to reached.
                return (limit == 1.).then_some(Sweep {
                    end: SweepEnd::Reached,
                    position: start + delta,
                    normal: Vec3::ZERO,
                    blocked_cell: None,
                    last_cell: Some(index(cell)),
                });
            }
            let mut next = cell;
            next[i] += signs[i];
            if next.iter().any(|&v| !(0..SIDE as i32).contains(&v)) {
                return None;
            }
            // Even when both endpoints are free, an intermediate
            // crossed cell can terminate the traversal.
            if blocked(next) {
                let axis = if i == 0 { Vec3::X } else { Vec3::Z };
                let t = t.max(0.);
                let position = Vec3::new(
                    delta.x.mul_add(t, start.x),
                    delta.y.mul_add(t, start.y),
                    delta.z.mul_add(t, start.z),
                );
                return Some(Sweep {
                    end: SweepEnd::Blocked,
                    position,
                    normal: axis * (-signs[i] as f32),
                    blocked_cell: Some(index(next)),
                    last_cell: Some(index(cell)),
                });
            }
            cell = next;
            boundary[i] += signs[i] as f32;
        }
        None
    }

    /// 1AC5DC clips the pose's world delta first. The ordinary
    /// mode-4 branch at 1AEF04/1AEFB8 still uses the *unclipped*
    /// Align magnitude, with the same actor origin, then 1AF688
    /// clips that candidate through the same occupied/selected map.
    /// On the stock no-displacement mode-2 lane (1B0054), the
    /// second target is the original position, not the first result.
    pub(crate) fn ordinary_contact_proposal(&self, start: Vec3, body: Quat, local: Vec3,
        mode: OrdinaryContactMode) -> Option<OrdinaryContactProposal> {
        if !start.is_finite() || !body.is_normalized() || !local.is_finite() { return None; }
        let first = self.correct(start, start + body * local, None)?;
        if !matches!(first, StaticCorrection::Traversed { .. }) {
            return None; // no audited recovery clock/owner for this lane
        }
        let next = match mode {
            OrdinaryContactMode::NoDisplacement => start,
            OrdinaryContactMode::Direction(axis)
                if axis.is_normalized() && axis.y == 0. && local.y.abs() < 1e-6 =>
            {
                let length = local.length();
                start + axis * length
            }
            OrdinaryContactMode::Direction(_) => return None,
        };
        let second = self.correct(start, next, None)?;
        let StaticCorrection::Traversed { position, .. } = second else { return None; };
        Some(OrdinaryContactProposal { first, second, position })
    }

    /// Original mode-zero 1A9E30 on a verified static map only. A
    /// computed candidate does not grant the later controller's write.
    pub(crate) fn correct(
        &self,
        start: Vec3,
        desired: Vec3,
        recovery_step: Option<f32>,
    ) -> Option<StaticCorrection> {
        if !start.is_finite() || !desired.is_finite() {
            return None;
        }
        if self.classify(start) != Cell::Clear {
            let Some(target) = self.closest_recovery_center(start) else {
                return Some(StaticCorrection::NoLegalOrigin { position: start });
            };
            let Some(step) = recovery_step else {
                return Some(StaticCorrection::NeedsRecovery { target });
            };
            if !step.is_finite() || step < 0. {
                return None;
            }
            // Only the found-center path reads the independently
            // provided 46938 timing value and caps Euclidean distance.
            let delta = target - start;
            let length = delta.length();
            let position = if length <= step {
                target
            } else {
                let d = delta / length;
                Vec3::new(
                    d.x.mul_add(step, start.x),
                    d.y.mul_add(step, start.y),
                    d.z.mul_add(step, start.z),
                )
            };
            return Some(StaticCorrection::Recovered { target, position });
        }
        let first = self.sweep(start, desired - start)?;
        let inset = self.inset_if_needed(first);
        if first.end != SweepEnd::Blocked {
            return Some(StaticCorrection::Traversed {
                first,
                inset,
                second: None,
                position: inset,
            });
        }
        // 1AA41C..1AA464 uses the *inset* position. Remove the
        // first contact normal but keep the tangential and vertical
        // remainders; no discard of the whole intended motion.
        let remainder = desired - inset;
        let tangent = remainder - first.normal * first.normal.dot(remainder);
        let second = self.sweep(inset, tangent)?;
        let position = self.inset_if_needed(second);
        Some(StaticCorrection::Traversed {
            first,
            inset,
            second: Some(second),
            position,
        })
    }

    fn center(&self, cell: u16) -> Vec3 {
        let (x, z) = (usize::from(cell) % SIDE, usize::from(cell) / SIDE);
        self.origin + Vec3::new((x as f32 + 0.5) * CELL, 0., (z as f32 + 0.5) * CELL)
    }

    fn inset_if_needed(&self, hit: Sweep) -> Vec3 {
        if !matches!(hit.end, SweepEnd::Reached | SweepEnd::Blocked) {
            return hit.position;
        }
        let Some((x, z)) = cell_index(self.origin, hit.position) else {
            return hit.position;
        };
        if (self.occupied[z] | self.selected[z]) & mask(x) == 0 {
            return hit.position;
        }
        let Some(last) = hit.last_cell else {
            return hit.position;
        };
        // 1AA3F4..1AA40C and 1AA520..1AA538: toward the center
        // of the last walkable cell, with two rounded products.
        let bias = f32::from_bits(0x3ba3_d70a);
        hit.position + ((self.center(last) - hit.position) * 8.) * bias
    }

    /// 2B6238 → 2B0C28: row-major, strictly nearer center in
    /// the first successful radius (1…7 metres), on the effective plane.
    fn closest_recovery_center(&self, start: Vec3) -> Option<Vec3> {
        let local = (start - self.origin) / CELL;
        if !local.is_finite() {
            return None;
        }
        for radius in 1..=7 {
            let r = radius as f32 / CELL;
            let lower = |q: f32| ((q - r) as i32).max(0) as usize;
            let upper = |q: f32| ((q + r) as i32).clamp(0, SIDE as i32 - 1) as usize;
            let mut best = r * r;
            let mut selected = None;
            for z in lower(local.z)..=upper(local.z) {
                let dz = (z as f32 - local.z) + 0.5;
                for x in lower(local.x)..=upper(local.x) {
                    if self.selected[z] & mask(x) != 0 {
                        continue;
                    }
                    let dx = (x as f32 - local.x) + 0.5;
                    let d = dx.mul_add(dx, dz * dz);
                    if d < best {
                        best = d;
                        selected = Some((z * SIDE + x) as u16);
                    }
                }
            }
            if let Some(cell) = selected {
                return Some(self.center(cell));
            }
        }
        None
    }

    #[cfg(test)]
    pub(crate) fn hashes(&self) -> [u64; 2] {
        [self.occupied, self.selected].map(hash_plane)
    }
}

#[cfg(test)]
fn hash_plane(rows: Plane) -> u64 {
    // Golden big-endian FNV-1a over every original mask bit.
    rows.iter().flat_map(|r| r.to_be_bytes())
        .fold(0xcbf2_9ce4_8422_2325u64, |a, b| {
            (a ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        })
}

fn cell_index(origin: Vec3, point: Vec3) -> Option<(usize, usize)> {
    if !point.is_finite() {
        return None;
    }
    let p = (point - origin) / CELL;
    let (x, z) = (p.x.trunc(), p.z.trunc());
    ((0. ..128.).contains(&x) && (0. ..128.).contains(&z)).then_some((x as usize, z as usize))
}

/// 2B3B60 → 2B35A0: convert to cells, then use half-cell
/// scanlines with an inclusive minimum and exclusive maximum column.
fn raster_polygon(occupied: &mut Plane, origin: Vec3, verts: &[Vec3], blocked: bool) {
    let mut lo = [SIDE as i32; SIDE];
    let mut hi = [0i32; SIDE];
    for i in 0..verts.len() {
        let a = (verts[i] - origin) / CELL;
        let b = (verts[(i + 1) % verts.len()] - origin) / CELL;
        let (a, b) = if a.z <= b.z { (a, b) } else { (b, a) };
        if b.z <= 0. || a.z >= SIDE as f32 || a.z == b.z {
            continue;
        }
        let z0 = ((a.z + 0.5) as i32).clamp(0, SIDE as i32) as usize;
        let z1 = ((b.z + 0.5) as i32).clamp(0, SIDE as i32) as usize;
        let slope = (b.x - a.x) / (b.z - a.z);
        let intercept = ((a.x - a.z * slope) + slope * 0.5) + 0.5;
        for z in z0..z1 {
            let x = slope.mul_add(z as f32, intercept) as i32;
            lo[z] = lo[z].min(x);
            hi[z] = hi[z].max(x);
        }
    }
    for (z, row) in occupied.iter_mut().enumerate() {
        for x in lo[z].max(0)..hi[z].min(SIDE as i32) {
            if blocked { *row |= mask(x as usize); } else { *row &= !mask(x as usize); }
        }
    }
}

fn flood(occupied: &Plane, x: usize, z: usize) -> Plane {
    let mut result = [0; SIDE];
    result[z] = mask(x);
    let mut queue = VecDeque::from([z]);
    while let Some(z) = queue.pop_front() {
        let free = !occupied[z];
        let mut row = result[z] & free;
        loop {
            let next = (row | row << 1 | row >> 1) & free;
            if row == next {
                break;
            }
            row = next;
        }
        result[z] = row;
        for i in [z.checked_sub(1), (z + 1 < SIDE).then_some(z + 1)]
            .into_iter()
            .flatten()
        {
            let new = row & !occupied[i] & !result[i];
            if new != 0 {
                result[i] |= new;
                queue.push_back(i);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_local_flood_does_not_cross_diagonal_contact_or_a_closed_row() {
        let mut blocked = [u128::MAX; SIDE];
        blocked[24] ^= mask(24) | mask(25);
        blocked[25] ^= mask(25);
        blocked[26] ^= mask(26);
        let f = flood(&blocked, 24, 24);
        assert_eq!(f[24], mask(24) | mask(25));
        assert_eq!(f[25], mask(25));
        assert_eq!(f[26], 0);
    }
}
