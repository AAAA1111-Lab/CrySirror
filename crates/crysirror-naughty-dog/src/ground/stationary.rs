// SPDX-License-Identifier: MPL-2.0
//! BCAS20097 player Move initial overlaps (543A58 → 5443E0).
//! The two stationary collectors are distinct from both the subsequent
//! motion sweep and the narrower downward support registration probe.
use super::{CastMode, CollisionGroup, Ground, RayHit, Support};
use crate::{collision, mesh::Loaded};
use anyhow::Result;
use crysirror_physics::{Pose, Shape, ShapeQuery};
use glam::{Mat4, Vec3};
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct PropCollision {
    pub objects: Vec<collision::Object>,
    hulls: Vec<Arc<[Hull]>>,
    nav_boxes: Vec<Option<collision::NavConvexBox>>,
}

pub(super) struct Hull {
    core: ShapeQuery,
    faces: std::ops::Range<usize>,
    lo: Vec3,
    hi: Vec3,
    radius: f32,
    pat: u32,
}

impl PropCollision {
    pub(crate) fn read(p: &Loaded, bind: &dyn Fn(usize) -> Option<Mat4>) -> Result<Self> {
        Self::read_geometry(p, bind, None)
    }

    pub(crate) fn read_uc3_london_blocker(p: &Loaded, bind: &dyn Fn(usize) -> Option<Mat4>) -> Result<Self> {
        Self::read_geometry(p, bind, Some(collision::Uc3KeyframedBox::LondonBlocker))
    }

    pub(crate) fn read_uc3_docks_bridge(p: &Loaded, bind: &dyn Fn(usize) -> Option<Mat4>) -> Result<Self> {
        Self::read_geometry(p, bind, Some(collision::Uc3KeyframedBox::DocksBridge))
    }

    pub(crate) fn read_uc3_docks_winch_blocker(p: &Loaded, bind: &dyn Fn(usize) -> Option<Mat4>) -> Result<Self> {
        Self::read_geometry(p, bind, Some(collision::Uc3KeyframedBox::DocksWinchBlocker))
    }

    fn read_geometry(p: &Loaded, bind: &dyn Fn(usize) -> Option<Mat4>,
        uc3_box: Option<collision::Uc3KeyframedBox>) -> Result<Self> {
        let mut groups: Vec<Vec<Hull>> = Vec::new();
        let mut nav_boxes = Vec::new();
        let mut append = |group: usize, leaf: collision::ConvexLeaf<'_>| {
            let collision::ConvexLeaf {
                points,
                m,
                radius,
                pat,
                faces,
            } = leaf;
            if !radius.is_finite() || radius < 0. || points.len() < 4 {
                return;
            }
            let points = points
                .iter()
                .map(|&v| m.transform_point3(v))
                .collect::<Vec<_>>();
            let shape = Shape::ConvexHull {
                points: Arc::new(points),
            };
            let Ok(core) = ShapeQuery::new(&shape, Pose::default()) else {
                // An invalid/coplanar hull cannot supply a solid. Keep its
                // existing planes for the separate triangle consumers.
                return;
            };
            let (lo, hi) = core.bounds();
            let shell = Vec3::splat(radius);
            if groups.len() <= group {
                groups.resize_with(group + 1, Vec::new);
            }
            groups[group].push(Hull {
                core,
                faces,
                lo: lo - shell,
                hi: hi + shell,
                radius,
                pat,
            });
        };
        let objects = if let Some(profile) = uc3_box {
            collision::uc3_keyframed_box_geometry(p, bind, &mut append, profile)?
        } else {
            collision::prop_geometry(p, bind, &mut append, &mut |i, nav_box| {
                nav_boxes.resize(i + 1, None);
                nav_boxes[i] = Some(nav_box);
            })?
        };
        // FB298 uses the fallback object root only if the rig does
        // not contain joint 255. Validate this from the installed
        // hierarchy rather than interpreting 255 as always special.
        let mut hierarchies = p.directory.items.iter().filter(|item| item.kind == "JOINT_HIERARCHY");
        let fallback_anchor = hierarchies.next().is_some_and(|item| {
            p.ptr(item.payload_offset as usize + 8)
                .and_then(|at| p.u16(at + 0xc))
                .is_ok_and(|count| (1..=255).contains(&count))
        }) && hierarchies.next().is_none();
        if fallback_anchor && collision::single_foreground(p) {
            nav_boxes.resize(objects.len(), None);
        } else {
            nav_boxes.clear();
        }
        // add_groups drops pass-through and water triangles. Map face
        // indices once so a rounded hull is not also tested as flat fans.
        for (object, group) in objects.iter().zip(&mut groups) {
            let mut cursor = 0;
            let mut skipped = 0;
            for hull in group {
                skipped += object.triangles[cursor..hull.faces.start]
                    .iter()
                    .filter(|t| t.pat & (collision::PAT_PASS_THRU | collision::PAT_WATER) != 0)
                    .count();
                cursor = hull.faces.end;
                hull.faces = hull.faces.start - skipped..hull.faces.end - skipped;
            }
        }
        let hulls = groups.into_iter().map(Arc::from).collect();
        Ok(Self { objects, hulls, nav_boxes })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ObjectNavBounds {
    pub(crate) reference: Mat4,
    pub(crate) lo: Vec3,
    pub(crate) hi: Vec3,
}

#[derive(Debug, Copy, Clone)]
pub(crate) struct StartContact {
    pub support: Option<Support>,
    pub pat: u32,
    pub ball: usize,
    pub displacement: Vec3,
}

// Original 543A58 has separate five-entry start collectors per ball.
// 17D8 → 1B40 retains the closest signed starts *before* Move drops
// downward correction. Preserve an existing equal-depth entry.
#[derive(Default)]
struct Starts {
    hits: [Option<(f32, StartContact)>; 5],
}

impl Starts {
    fn add(&mut self, hit: StartContact, depth: f32) {
        if !depth.is_finite() || depth <= 0. || !hit.displacement.is_finite() {
            return;
        }
        let mut weakest = 0;
        for i in 0..self.hits.len() {
            let Some((d, _)) = self.hits[i] else {
                self.hits[i] = Some((depth, hit));
                return;
            };
            if d < self.hits[weakest].unwrap().0 {
                weakest = i;
            }
        }
        if depth > self.hits[weakest].unwrap().0 {
            self.hits[weakest] = Some((depth, hit));
        }
    }
    fn select(self, best: &mut Option<StartContact>) {
        for (_, mut hit) in self.hits.into_iter().flatten() {
            // 544570..544690 clamps downward correction before comparing
            // squared lengths. t=0 alone is not a displacement.
            hit.displacement.y = hit.displacement.y.max(0.);
            if hit.displacement.length_squared()
                > best.map_or(0., |old| old.displacement.length_squared())
            {
                *best = Some(hit);
            }
        }
    }
}

impl Ground {
    pub(crate) fn add_prop_collision(
        &mut self,
        id: u32,
        prop: &PropCollision,
        world: [f32; 16],
        enabled: bool,
    ) {
        self.add_art_collision(id, &prop.objects, world, enabled);
        if let Some(body) = self.bodies.get_mut(&id) {
            for (g, hulls) in body.groups.iter_mut().zip(&prop.hulls) {
                g.hulls = hulls.clone();
            }
            for (g, nav_box) in body.groups.iter_mut().zip(&prop.nav_boxes) {
                g.nav_box = *nav_box;
            }
        }
    }

    /// FB298's default part 255 anchor is the object root, not the
    /// single collision piece's reference frame used by FB028.
    pub(crate) fn object_nav_anchor(&self, id: u32) -> Option<Vec3> {
        let body = self.bodies.get(&id)?;
        if body.groups.is_empty() { return None; }
        let anchor = Mat4::from_cols_array(&body.transform).w_axis.truncate();
        anchor.is_finite().then_some(anchor)
    }

    /// The FB028 shape candidate in the current object's own frame.
    /// Read installed body parts in their current pose, after pose/move
    /// updates. Render visibility is not an allocation or shape lease.
    pub(crate) fn object_nav_bounds(&self, id: u32) -> Option<ObjectNavBounds> {
        let body = self.bodies.get(&id)?;
        let mut reference = Mat4::from_cols_array(&body.transform);
        let mut union: Option<(Vec3, Vec3)> = None;
        let count = body.groups.len();
        if count == 0 { return None; }
        for group in &body.groups {
            // Unknown world solver ownership or partial geometry is not
            // authority to publish an incomplete or synthetic obstacle.
            if group.solved.is_some() || group.motion_type != Some(6) { return None; }
            let shape = group.nav_box?;
            let pose = group.bound_world * shape.bind;
            // FB028 replaces the object reference with the piece's
            // current pose for a one-piece container. Accumulate in
            // that frame; F7F60 receives the moving reference as well.
            let local = if count == 1 {
                reference = pose;
                // Validate the live pose even though its relative
                // transform is algebraically the identity.
                shape.in_frame(pose)?;
                Mat4::IDENTITY
            } else {
                reference.inverse() * pose
            };
            let (lo, hi) = shape.in_frame(local)?;
            union = Some(union.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
        }
        let (lo, hi) = union?;
        Some(ObjectNavBounds { reference, lo, hi })
    }

    /// Query an existing moving body, testing the actual convex boundaries
    /// of every group against the lower and upper sphere. This does not
    /// invent rounded edges on the companion mesh or on level geometry.
    pub(crate) fn prop_start_contact(
        &self,
        entity: u32,
        at: Vec3,
        radius: f32,
    ) -> Result<Option<StartContact>> {
        let Some(body) = self
            .bodies
            .get(&entity)
            .filter(|b| b.enabled && b.character_collision)
        else {
            return Ok(None);
        };
        if !at.is_finite() || !radius.is_finite() || radius <= 0. {
            return Ok(None);
        }
        let mut best = None;

        let extent = Vec3::splat(radius);
        for (ball, h) in [radius, crate::combat::CHARACTER_HEIGHT - radius]
            .into_iter()
            .enumerate()
        {
            let mut starts = Starts::default();
            let center = at + Vec3::Y * h;
            for (group, part) in body.groups.iter().enumerate() {
                let support = Support { entity, group };
                for i in part.mesh_indices() {
                    let points = body.world[i].map(Vec3::from_array);
                    let [a, b, c] = points;
                    if (center + extent).cmplt(a.min(b).min(c)).any()
                        || (center - extent).cmpgt(a.max(b).max(c)).any()
                        || (b - a).cross(c - a).length_squared() < 1e-18
                    {
                        continue;
                    }
                    if let Some((normal, depth)) =
                        crysirror_physics::overlap_ball_triangle(center, radius, points)
                    {
                        starts.add(
                            StartContact {
                                support: Some(support),
                                pat: body.pat[i],
                                ball,
                                displacement: normal * depth,
                            },
                            depth,
                        );
                    }
                }
                if part.hulls.is_empty() {
                    continue;
                }
                let local = part.bound_world.inverse().transform_point3(center);
                if !local.is_finite() {
                    continue;
                }
                for hull in part.hulls.iter() {
                    if (local + extent).cmplt(hull.lo).any()
                        || (local - extent).cmpgt(hull.hi).any()
                    {
                        continue;
                    }
                    let sphere = ShapeQuery::new(
                        &Shape::Ball {
                            radius: radius + hull.radius,
                        },
                        Pose::at(local),
                    )?;
                    let Some((normal, depth)) = sphere.separation(&hull.core)? else {
                        continue;
                    };
                    starts.add(
                        StartContact {
                            support: Some(support),
                            pat: hull.pat,
                            ball,
                            displacement: part.bound_world.transform_vector3(normal * depth),
                        },
                        depth,
                    );
                }
            }
            starts.select(&mut best);
        }
        Ok(best)
    }
}

impl CollisionGroup {
    pub(super) fn mesh_indices(&self) -> impl Iterator<Item = usize> + '_ {
        let mut cursor = 0;
        self.triangles.clone().filter(move |i| {
            let index = i - self.triangles.start;
            while cursor < self.hulls.len() && index >= self.hulls[cursor].faces.end {
                cursor += 1;
            }
            !self
                .hulls
                .get(cursor)
                .is_some_and(|h| h.faces.contains(&index))
        })
    }

    pub(super) fn cast_hulls(
        &self,
        center: Vec3,
        offset: Vec3,
        radius: f32,
        accept: &impl Fn(Vec3) -> bool,
        mut limit: f32,
    ) -> Result<Option<RayHit>> {
        let inv = self.bound_world.inverse();
        let local = inv.transform_point3(center);
        let delta = inv.transform_vector3(offset);
        let length = delta.length();
        if !local.is_finite() || !length.is_finite() || length <= 0. {
            return Ok(None);
        }
        let extent = Vec3::splat(radius);
        let lo = local.min(local + delta) - extent;
        let hi = local.max(local + delta) + extent;
        let mut closest = None;
        for hull in self.hulls.iter() {
            if hi.cmplt(hull.lo).any() || lo.cmpgt(hull.hi).any() {
                continue;
            }
            let ball = ShapeQuery::new(
                &Shape::Ball {
                    radius: radius + hull.radius,
                },
                Pose::at(local),
            )?;
            // ShapeQuery::sweep deliberately ignores intersecting pairs.
            // As on the mesh, a second inward motion can hit at t=0.
            let (t, n) = if let Some((n, _)) = ball.separation(&hull.core)? {
                (0., n)
            } else if let Some(hit) = ball.sweep(delta, length * limit, &hull.core)? {
                (hit.distance / length, hit.normal)
            } else if ball.intersects(&hull.core)? {
                // Exact contact: not penetrating, but already intersecting,
                // so neither strict separation nor a future sweep reports it.
                // The original callback still tests the inward direction.
                (
                    0.,
                    (local - hull.core.closest_point(local)).normalize_or_zero(),
                )
            } else {
                continue;
            };
            let normal = self.bound_world.transform_vector3(n).normalize_or_zero();
            if t >= 0.
                && t <= limit
                && moving_inward(t, normal.dot(offset))
                && accept(normal)
                && (closest.is_none() || t < limit)
            {
                closest = Some(RayHit {
                    t,
                    normal: normal.to_array(),
                    pat: hull.pat,
                });
                limit = t;
            }
        }
        Ok(closest)
    }
}

// Original 3AF4FC → 3AA938 writes 0x34000000 in both cast slots.
// HavokWwsSpherecast 4244..4284: a start also contributes a sweep
// only for strict inward motion. Tangent starts are not five hits.
pub(super) fn moving_inward(t: f32, dot: f32) -> bool {
    if t == 0. {
        dot < -f32::EPSILON
    } else {
        dot < 0.
    }
}

const STAIRS: u32 = 1 << 12;
#[derive(Clone, Copy, PartialEq)]
enum LevelEntry {
    UpperWall,
    Retained,
    LowerRim,
}

const MIN_MOVE: f32 = 0.0001;
const MOVE_RADIUS: f32 = 0.5; // 541E78 / 530CA8, not the registration probe.
fn slide(remaining: Vec3, hit: RayHit) -> Vec3 {
    // 544E18 (5456FC/5458A0): steep wall and incline have
    // different responses. NO_STAND vs STAIRS matters on the seam.
    let n = Vec3::from_array(hit.normal);
    let tangent = remaining - n * remaining.dot(n);
    if hit.pat & STAIRS != 0 || (hit.pat & collision::PAT_NO_STAND == 0 && n.y.abs() >= 0.4) {
        tangent.normalize_or_zero() * remaining.length()
    } else if tangent.y > 0. && n.y > 0. {
        let axis = Vec3::new(n.x, 0., n.z).normalize_or_zero();
        remaining - axis * remaining.dot(axis)
    } else {
        tangent
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct BodyMove {
    pub position: Vec3,
    pub carrier: Option<Support>,
    pub initial: Option<StartContact>,
    pub swept: Vec3,
    pub down: Vec3,
}

impl Ground {
    pub(crate) fn registered_body(&self, prior: Support) -> bool {
        let entity = prior.entity;
        let Some(body) = self
            .bodies
            .get(&entity)
            .filter(|b| b.enabled && b.character_collision)
        else {
            return false;
        };
        if body.groups.get(prior.group).is_none()
            || !body.groups.iter().any(|g| !g.hulls.is_empty())
            || !body.groups.iter().all(|g| {
                g.motion_type == Some(6)
                    && g.solved.is_none()
                    && g.bound_world.is_finite()
                    && (g.bound_world.determinant() - 1.).abs() < 1e-3
            })
        {
            return false;
        }
        true
    }

    // BCAS20097 545C38 -> 540DD0 verifies standing. 5420E4 also
    // requires a carrier, not an exact group-number match to the
    // smaller foot sensor. Restrict cross-group stance to the same
    // eligible compound; never borrow support from a second entity.
    pub(crate) fn registered_support(&self, entity: u32, at: Vec3) -> Result<Option<Support>> {
        if !self.move_standing(Some(entity), at)? {
            return Ok(None);
        }
        let Some((Some(carrier), hit)) = self.sphere_cast_shapes(
            at + Vec3::Y * 0.5,
            -Vec3::Y * 0.85,
            0.4,
            |_| true,
            CastMode::Move(Some(entity)),
        )?
        else {
            return Ok(None);
        };
        if carrier.entity != entity || hit.pat & (1 << 6) != 0 {
            return Ok(None);
        }
        Ok(Some(carrier))
    }

    fn move_standing(&self, entity: Option<u32>, at: Vec3) -> Result<bool> {
        let cast = |o: Vec3, d: f32, r: f32| {
            self.sphere_cast_shapes(o, -Vec3::Y * d, r, |_| true, CastMode::Move(entity))
        };
        for radius in [0.15, 0.075, 0.0375] {
            let Some((owner, hit)) = cast(at + Vec3::Y * (0.2 + radius), 0.7, radius)? else {
                continue;
            };
            if hit.pat & STAIRS != 0
                || (hit.pat & collision::PAT_NO_STAND == 0 && hit.normal[1] > 0.707)
            {
                return Ok(owner.map(|o| o.entity) == entity);
            }
        }
        Ok(false)
    }

    /// The 545F7C Move branch, limited to an existing keyframed solid
    /// binding with real rounded collision. A hand-off outside the
    /// prop or failure of the separate sensors belongs to the general
    /// controller. Never use this as a scripted or airborne root.
    pub(crate) fn registered_move(
        &self,
        prior: Support,
        foot: Vec3,
        command: Vec3,
    ) -> Result<Option<BodyMove>> {
        let entity = prior.entity;
        if !foot.is_finite() || !command.is_finite() || command.length() < MIN_MOVE {
            return Ok(None);
        }
        if !self.registered_body(prior) {
            return Ok(None);
        }
        let r = MOVE_RADIUS;
        let initial = self.prop_start_contact(entity, foot, r)?;
        self.body_move(Some(entity), foot, command, initial)
    }

    fn level_starts(&self, center: Vec3, ball: usize) -> Starts {
        let extent = Vec3::splat(MOVE_RADIUS);
        let lo = center - extent;
        let hi = center + extent;
        let mut starts = Starts::default();
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            let node = &self.nodes[i as usize];
            if lo.cmpgt(node.hi.into()).any() || hi.cmplt(node.lo.into()).any() {
                continue;
            }
            if node.count == 0 {
                stack.extend([node.start, node.start + 1]);
                continue;
            }
            for j in node.start..node.start + node.count {
                let points = self.solid[j as usize].map(Vec3::from_array);
                let [a, b, c] = points;
                if lo.cmpgt(a.max(b).max(c)).any()
                    || hi.cmplt(a.min(b).min(c)).any()
                    || (b - a).cross(c - a).length_squared() < 1e-18
                {
                    continue;
                }
                if let Some((normal, depth)) =
                    crysirror_physics::overlap_ball_triangle(center, MOVE_RADIUS, points)
                {
                    starts.add(
                        StartContact {
                            support: None,
                            pat: self.solid_pat[j as usize],
                            ball,
                            displacement: normal * depth,
                        },
                        depth,
                    );
                }
            }
        }
        starts
    }

    /// A level Move accepted by 545C38 has a standing bit, but no
    /// platform registration. Recheck only the *same* supported root.
    /// Never infer an existing standing contact from an arbitrary spawn.
    pub(crate) fn level_stance_at(&self, prior: Option<Vec3>, foot: Vec3) -> Result<bool> {
        Ok(prior == Some(foot) && self.move_standing(None, foot)?)
    }

    /// 63B840 -> 546230 -> 545F7C runs Move on the level too. In
    /// particular 543A58 resolves signed *starts* before the lateral
    /// casts, even when the command points away from a wall. Restrict
    /// acquisition to verified upper-ball lateral starts on native
    /// level solids. After a center-ray miss, a revalidated 545C38
    /// stance still owns the next Move. Both balls are queried again:
    /// the lower one can now win, or neither may overlap. A missing
    /// stance or competing prop still belongs to the general controller.
    pub(crate) fn level_wall_move(
        &self,
        foot: Vec3,
        command: Vec3,
        stance: Option<Vec3>,
    ) -> Result<Option<BodyMove>> {
        let entry = if stance == Some(foot) {
            LevelEntry::Retained
        } else {
            LevelEntry::UpperWall
        };
        self.level_move(foot, command, entry)
    }

    /// The legacy center rejected the step of a grounded Move owner.
    /// A lone lower overlap can still be standing (545C38 → 540DD0).
    /// Verify the start before dispatch and the actual new foot in
    /// body_move. Neither a missed center nor an overlap grants support.
    pub(crate) fn level_rim_move(
        &self,
        foot: Vec3,
        command: Vec3,
    ) -> Result<Option<BodyMove>> {
        self.level_move(foot, command, LevelEntry::LowerRim)
    }

    fn level_move(
        &self,
        foot: Vec3,
        command: Vec3,
        entry: LevelEntry,
    ) -> Result<Option<BodyMove>> {
        if self.nodes.is_empty()
            || !foot.is_finite()
            || !command.is_finite()
            || command.length() < MIN_MOVE
        {
            return Ok(None);
        }
        let r = MOVE_RADIUS;
        let h = crate::combat::CHARACTER_HEIGHT;
        let upper = self.level_starts(foot + Vec3::Y * (h - r), 1);
        if (entry == LevelEntry::UpperWall && upper.hits[0].is_none())
            || (entry == LevelEntry::LowerRim && upper.hits[0].is_some())
        {
            return Ok(None);
        }
        let mut initial = None;
        self.level_starts(foot + Vec3::Y * r, 0)
            .select(&mut initial);
        upper.select(&mut initial);
        if entry == LevelEntry::UpperWall
            && initial.is_none_or(|c| c.ball != 1 || c.displacement.y != 0.)
        {
            return Ok(None);
        }
        if entry == LevelEntry::LowerRim
            && (initial.is_none_or(|c| c.ball != 0 || c.pat & collision::PAT_NO_STAND != 0)
                || !self.move_standing(None, foot)?)
        {
            return Ok(None);
        }
        if initial.is_some_and(|c| c.pat == 0 || c.pat & (STAIRS | (1 << 6)) != 0) {
            return Ok(None);
        }
        let lo = foot - Vec3::new(r, 0., r);
        let hi = foot + Vec3::new(r, h, r);
        for (&id, body) in &self.bodies {
            if body.enabled
                && body.character_collision
                && hi.cmpge(body.lo.into()).all()
                && lo.cmple(body.hi.into()).all()
                && self.prop_start_contact(id, foot, r)?.is_some()
            {
                return Ok(None);
            }
        }
        self.body_move(None, foot, command, initial)
    }

    /// BCAS20097 5BE9A0 -> 5464D4 -> 5462C8. A level-only descending
    /// Fall does *not* apply Move's signed start offset (543A58, owner
    /// 80D3CABD) or 5432C8 step-down. Only own the proven airborne case.
    /// Landing/prop contacts remain with the caller's existing resolver.
    pub(crate) fn descending_level_fall(&self, foot: Vec3, dy: f32) -> Result<Option<Vec3>> {
        if !foot.is_finite() || !dy.is_finite() || dy >= -MIN_MOVE {
            return Ok(None);
        }
        let Some(at) = self.sweep_controller(None, foot, Vec3::Y * dy, true)? else {
            return Ok(None);
        };
        // 545C38, prior standing=false, +218 enabled: 540C44 first.
        // On a miss the -.25 sweep is *only* a test, not another move.
        if self.sphere_cast(at + Vec3::Y * 0.35, -Vec3::Y * 0.4, 0.1)?.is_some() {
            return Ok(None);
        }
        let Some(test) = self.sweep_controller(None, at, -Vec3::Y * 0.25, true)? else {
            return Ok(None);
        };
        Ok((test.distance(at) >= 0.16).then_some(at))
    }

    fn sweep_controller(&self, entity: Option<u32>, start: Vec3, command: Vec3, falling: bool) -> Result<Option<Vec3>> {
        let r = MOVE_RADIUS;
        let mut at = start;
        let mut left = command;
        let direction = command.normalize();
        for _ in 0..5 {
            if left.length() < MIN_MOVE {
                break;
            }
            let mut first = None;
            for h in [r, crate::combat::CHARACTER_HEIGHT - r] {
                let hit =
                    self.sphere_cast_shapes(at + Vec3::Y * h, left, r, |n| n.dot(left) < 0., CastMode::Move(entity))?;
                if let Some((owner, hit)) = hit
                    // 5442E4..544310: select the lower slot only for
                    // a strictly earlier hit. Equal fractions go to slot 1.
                    && first.is_none_or(|(_, old): (_, RayHit)| hit.t <= old.t)
                {
                    first = Some((owner, hit));
                }
            }
            let Some((owner, hit)) = first else {
                at += left;
                break;
            };
            if owner.map(|o| o.entity) != entity || hit.pat & (1 << 6) != 0 {
                return Ok(None);
            }
            // 543A58 stores a second, resolved center (544270..544310)
            // in the caller's +336 slot. Its separation is the normal
            // times the scalar at B05000, not a change to travel time.
            // 5457F0..54586C accepts that center inside the ball radius.
            let contact = left.mul_add(Vec3::splat(hit.t), at + Vec3::Y * r);
            let resolved = contact + Vec3::from_array(hit.normal) * 0.001;
            at = if resolved.distance(contact) < r {
                resolved
            } else {
                contact
            } - Vec3::Y * r;
            let remaining = left * (1. - hit.t);
            left = if falling {
                // 5456D0..545708: no grounded projection while descending.
                // On an ordinary surface the slide keeps the residual length,
                // including a steep positive wall. Other flags are separate.
                if hit.pat & (collision::PAT_NO_STAND | STAIRS) != 0 || remaining.y > 0. {
                    return Ok(None);
                }
                let n = Vec3::from_array(hit.normal);
                (remaining - n * remaining.dot(n)).normalize_or_zero() * remaining.length()
            } else {
                slide(remaining, hit)
            };
            left -= direction * left.dot(direction).min(0.);
        }
        Ok(Some(at))
    }

    fn body_move(
        &self,
        entity: Option<u32>,
        foot: Vec3,
        command: Vec3,
        initial: Option<StartContact>,
    ) -> Result<Option<BodyMove>> {
        let r = MOVE_RADIUS;
        let start = foot + initial.map_or(Vec3::ZERO, |c| c.displacement);
        let Some(mut at) = self.sweep_controller(entity, start, command, false)? else {
            return Ok(None);
        };
        let swept = at - start;
        let down = self.move_down(entity, at, r)?;
        at += down;
        // A height computed from an unrelated point under the center is
        // not the body result. 545C38 asks the three smaller shape
        // sensors whether we are still on our feet. 5420E4 independently
        // decides which rigid group should carry the next frame.
        let carrier = if let Some(entity) = entity {
            let Some(carrier) = self.registered_support(entity, at)? else {
                return Ok(None);
            };
            Some(carrier)
        } else if self.move_standing(None, at)? {
            None
        } else {
            return Ok(None);
        };
        Ok(Some(BodyMove {
            position: at,
            carrier,
            initial,
            swept,
            down,
        }))
    }

    // 5432C8. A wall hit can redirect the remaining downward cast.
    // A miss discards the downward adjustment, not the Move response.
    fn move_down(&self, entity: Option<u32>, at: Vec3, r: f32) -> Result<Vec3> {
        let from = at + Vec3::Y * r;
        let mut moved = Vec3::ZERO;
        let mut left = -Vec3::Y * 0.6;
        for _ in 0..5 {
            let Some((_, hit)) =
                self.sphere_cast_shapes(from + moved, left, r, |_| true, CastMode::Move(entity))?
            else {
                return Ok(Vec3::ZERO);
            };
            moved += left * hit.t;
            let n = Vec3::from_array(hit.normal);
            if hit.pat & STAIRS != 0 || (hit.pat & collision::PAT_NO_STAND == 0 && n.y > 0.4) {
                return Ok(moved);
            }
            left *= 1. - hit.t;
            left -= n * left.dot(n);
            left.y = left.y.min(0.);
            if left.length() < MIN_MOVE {
                return Ok(Vec3::ZERO);
            }
        }
        Ok(moved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moving_body_start_filter_rejects_residual_tangent_motion() {
        // SPU 4234..42FC, both r=.5 slots, gap=0 and gap=-.01.
        for multiple in [-1000., -2., -1.01, -1., -0.99, -0.5, 0., 1., 1000.] {
            assert_eq!(moving_inward(0., multiple * f32::EPSILON), multiple < -1.);
        }
        assert!(moving_inward(0.25, -0.5 * f32::EPSILON));
    }

    #[test]
    fn moving_body_retains_distance_only_on_a_ramp() {
        let step = Vec3::new(0.024244, 0., -0.023954);
        for (ny, pat, dy) in [
            (0.39_f32, 19, 0.),
            (0.4, 19, 0.00879145),
            (0.82, 19, 0.00934362),
            (-0.82, 19, -0.00934362),
            (0.82, 128, 0.),
        ] {
            let hit = RayHit {
                normal: [-(1. - ny * ny).sqrt(), ny, 0.],
                pat,
                t: 0.25,
            };
            let delta = step * hit.t + slide(step * (1. - hit.t), hit);
            assert!((delta.y - dy).abs() < 1e-6, "{ny} {pat} {delta:?}");
        }
        let side = RayHit {
            normal: [0.2900074, 0., 0.9570244],
            pat: 19,
            t: 0.,
        };
        let slope = RayHit {
            normal: [0.5973037, 0.7826738, -0.17507176],
            pat: 19,
            t: 0.25,
        };
        for (a, b, expected) in [
            (side, slope, [-0.022192955, 0.012948513, 0.006823301]),
            (slope, side, [-0.022398949, 0.012551785, 0.004127741]),
        ] {
            let d = Vec3::new(-0.0295, 0., -0.0017);
            let rest = slide(d * (1. - a.t), a);
            let result = d * a.t + rest * b.t + slide(rest * (1. - b.t), b);
            assert!(
                result.distance(expected.into()) < 1e-6,
                "{result:?} {expected:?}"
            );
        }
    }
}
