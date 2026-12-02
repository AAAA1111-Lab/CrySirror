// SPDX-License-Identifier: MPL-2.0
//! The 3.x physics API (`physics/CCPhysicsWorld.cpp`, `CCPhysicsBody.cpp`,
//! `CCPhysicsShape.cpp`, `CCPhysicsContact.cpp`; MIT) in 2D.
//!
//! A body follows its node: its centre is the node's anchor point in world
//! space and its shapes (circles, boxes, convex polygons, edge boxes and
//! segments, in body coordinates) take the node's world transform. Each
//! step integrates dynamic bodies (gravity when enabled, velocity,
//! angular velocity) back into their nodes, then tests every shape pair
//! of distinct bodies for overlap (separating axes). A new overlap is a
//! contact; it is reported to `EventListenerPhysicsContact` only when both
//! category/contact-test masks match (`collisionBeginCallback`), and its
//! end is reported as a separation. Pairs whose collision masks (or
//! groups) allow it, and whose begin callbacks did not refuse it, are
//! pushed apart by inverse mass and get a restitution impulse; friction,
//! rotation response and joints are not simulated.
use super::{Arg, Content, Obj, ObjId, Runtime, Script};
use crate::math::{Mat4, Size, Vec2};
use crate::node::NodeId;
use anyhow::Result;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum Geometry {
    Circle { radius: f32, offset: Vec2 },
    Polygon { points: Vec<Vec2> },
    Segment { a: Vec2, b: Vec2, border: f32 },
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub body: Option<ObjId>,
    pub geometry: Geometry,
    pub category: u32,
    pub collision: u32,
    pub contact_test: u32,
    pub group: i32,
    pub tag: i32,
    /// `PhysicsMaterial` elasticity (default 0.5).
    pub restitution: f32,
}

impl Shape {
    pub fn new(geometry: Geometry) -> Self {
        Shape { body: None, geometry, category: u32::MAX, collision: u32::MAX, contact_test: 0, group: 0, tag: 0, restitution: 0.5 }
    }
    pub fn box_points(size: Size, offset: Vec2) -> Vec<Vec2> {
        let (w, h) = (size.width / 2., size.height / 2.);
        [(-w, -h), (-w, h), (w, h), (w, -h)].iter().map(|(x, y)| Vec2::new(x + offset.x, y + offset.y)).collect()
    }
}

#[derive(Clone, Debug)]
pub struct Body {
    pub node: Option<NodeId>,
    pub shapes: Vec<ObjId>,
    pub dynamic: bool,
    pub gravity: bool,
    pub enabled: bool,
    pub rotation_enabled: bool,
    pub velocity: Vec2,
    pub angular_velocity: f32,
    pub mass: f32,
    pub tag: i32,
    pub velocity_limit: f32,
}

impl Default for Body {
    fn default() -> Self {
        Body { node: None, shapes: Vec::new(), dynamic: true, gravity: true, enabled: true, rotation_enabled: true, velocity: Vec2::ZERO, angular_velocity: 0., mass: 1., tag: 0, velocity_limit: f32::INFINITY }
    }
}

#[derive(Clone, Debug)]
pub struct World {
    pub gravity: Vec2,
    pub speed: f32,
    pub auto_step: bool,
    pub debug_mask: i64,
    /// Overlapping shape pairs: whether they notify and whether they
    /// collide (masks, groups and the begin callbacks' answer).
    pub contacts: BTreeMap<(ObjId, ObjId), (bool, bool)>,
}

impl Default for World {
    fn default() -> Self {
        // PhysicsWorld::init: gravity (0, -98).
        World { gravity: Vec2::new(0., -98.), speed: 1., auto_step: true, debug_mask: 0, contacts: BTreeMap::new() }
    }
}

#[derive(Default)]
pub struct Physics {
    /// Scene node -> its world (`Scene::createWithPhysics`).
    pub worlds: BTreeMap<NodeId, World>,
    pub bodies: BTreeMap<ObjId, Body>,
    pub shapes: BTreeMap<ObjId, Shape>,
    /// Node -> body object.
    pub by_node: BTreeMap<NodeId, ObjId>,
    /// `PhysicsWorld` objects and their scenes.
    pub world_objs: BTreeMap<ObjId, NodeId>,
}

impl Physics {
    /// Bodies attached to nodes and their shapes.
    pub fn objects(&self) -> impl Iterator<Item = ObjId> + '_ {
        self.by_node.values().copied().chain(self.by_node.values().filter_map(|b| self.bodies.get(b)).flat_map(|b| b.shapes.iter().copied()))
    }
    pub fn released(&mut self, id: ObjId) {
        self.bodies.remove(&id);
        self.shapes.remove(&id);
        for w in self.worlds.values_mut() {
            w.contacts.retain(|(a, b), _| *a != id && *b != id);
        }
    }
    pub fn node_released(&mut self, n: NodeId) {
        self.by_node.remove(&n);
        self.worlds.remove(&n);
        self.world_objs.retain(|_, s| *s != n);
    }
}

fn transform(m: &Mat4, p: Vec2) -> Vec2 {
    m.transform_point(p)
}

/// A shape's world geometry: polygon points, or a circle.
enum WorldShape {
    Poly(Vec<Vec2>),
    Circle(Vec2, f32),
}

fn project(points: &[Vec2], axis: Vec2) -> (f32, f32) {
    let mut lo = f32::MAX;
    let mut hi = f32::MIN;
    for p in points {
        let d = p.x * axis.x + p.y * axis.y;
        lo = lo.min(d);
        hi = hi.max(d);
    }
    (lo, hi)
}

fn axes(points: &[Vec2]) -> Vec<Vec2> {
    let n = points.len();
    (0..n).map(|i| {
        let e = points[(i + 1) % n] - points[i];
        let l = e.length().max(1.0e-6);
        Vec2::new(-e.y / l, e.x / l)
    }).collect()
}

fn centroid(p: &[Vec2]) -> Vec2 {
    let n = p.len().max(1) as f32;
    let s = p.iter().fold(Vec2::ZERO, |acc, q| acc + *q);
    Vec2::new(s.x / n, s.y / n)
}

/// Separating-axis test: the contact normal (pointing from `a` to `b`)
/// and the penetration depth when the shapes overlap.
fn overlap(a: &WorldShape, b: &WorldShape) -> Option<(Vec2, f32)> {
    let best = |axes: &[Vec2], pa: &dyn Fn(Vec2) -> (f32, f32), pb: &dyn Fn(Vec2) -> (f32, f32)| -> Option<(Vec2, f32)> {
        let mut out: Option<(Vec2, f32)> = None;
        for ax in axes {
            let (a0, a1) = pa(*ax);
            let (b0, b1) = pb(*ax);
            if a1 < b0 || b1 < a0 {
                return None;
            }
            let d = (a1 - b0).min(b1 - a0);
            if out.is_none_or(|(_, x)| d < x) {
                out = Some((*ax, d));
            }
        }
        out
    };
    let (ca, cb, found) = match (a, b) {
        (WorldShape::Circle(ca, ra), WorldShape::Circle(cb, rb)) => {
            let d = ca.distance(*cb);
            if d >= ra + rb {
                return None;
            }
            let n = if d > 1.0e-6 { (*cb - *ca) * (1. / d) } else { Vec2::new(0., 1.) };
            return Some((n, ra + rb - d));
        }
        (WorldShape::Poly(p), WorldShape::Circle(c, r)) | (WorldShape::Circle(c, r), WorldShape::Poly(p)) => {
            if p.len() < 2 {
                return None;
            }
            let mut list = axes(p);
            if let Some(nearest) = p.iter().min_by(|x, y| x.distance(*c).total_cmp(&y.distance(*c))) {
                let d = *c - *nearest;
                let l = d.length();
                if l > 1.0e-6 {
                    list.push(Vec2::new(d.x / l, d.y / l));
                }
            }
            let poly = |ax: Vec2| project(p, ax);
            let circ = |ax: Vec2| {
                let cd = c.x * ax.x + c.y * ax.y;
                (cd - r, cd + r)
            };
            let found = if matches!(a, WorldShape::Poly(_)) { best(&list, &poly, &circ) } else { best(&list, &circ, &poly) };
            let (pa, pb) = if matches!(a, WorldShape::Poly(_)) { (centroid(p), *c) } else { (*c, centroid(p)) };
            (pa, pb, found)
        }
        (WorldShape::Poly(p), WorldShape::Poly(q)) => {
            if p.len() < 2 || q.len() < 2 {
                return None;
            }
            let list: Vec<Vec2> = axes(p).into_iter().chain(axes(q)).collect();
            (centroid(p), centroid(q), best(&list, &|ax| project(p, ax), &|ax| project(q, ax)))
        }
    };
    let (mut n, d) = found?;
    let dir = cb - ca;
    if n.x * dir.x + n.y * dir.y < 0. {
        n = Vec2::new(-n.x, -n.y);
    }
    Some((n, d))
}

impl Runtime {
    /// The physics world of the scene `node` belongs to.
    pub fn world_of(&self, node: NodeId) -> Option<NodeId> {
        let mut cur = node;
        loop {
            if self.physics.worlds.contains_key(&cur) {
                return Some(cur);
            }
            cur = self.graph.get(cur).ok()?.parent?;
        }
    }

    fn body_matrix(&self, node: NodeId) -> Result<Mat4> {
        let anchor = self.graph.get(node)?.anchor_in_points();
        Ok(self.graph.node_to_world(node)? * Mat4::translation(anchor.x, anchor.y, 0.))
    }

    fn world_shape(&self, m: &Mat4, s: &Shape) -> WorldShape {
        match &s.geometry {
            Geometry::Circle { radius, offset } => {
                let c = transform(m, *offset);
                // A uniform world scale scales the radius.
                let e = transform(m, *offset + Vec2::new(*radius, 0.));
                WorldShape::Circle(c, c.distance(e))
            }
            Geometry::Polygon { points } => WorldShape::Poly(points.iter().map(|p| transform(m, *p)).collect()),
            Geometry::Segment { a, b, border } => {
                let (a, b) = (transform(m, *a), transform(m, *b));
                let d = b - a;
                let l = d.length().max(1.0e-6);
                let n = Vec2::new(-d.y / l * border.max(0.5), d.x / l * border.max(0.5));
                WorldShape::Poly(vec![a + n, b + n, b - n, a - n])
            }
        }
    }

    /// `PhysicsWorld::update` for every running physics scene.
    pub fn step_physics(&mut self, s: &mut dyn Script, dt: f32) -> Result<()> {
        let worlds: Vec<NodeId> = self.physics.worlds.keys().copied().collect();
        for w in worlds {
            if !self.graph.contains(w) || !self.graph.get(w)?.running {
                continue;
            }
            let world = self.physics.worlds[&w].clone();
            if !world.auto_step {
                continue;
            }
            let dt = dt * world.speed;
            // Bodies of running nodes in this scene.
            let mut members: Vec<(ObjId, NodeId)> = Vec::new();
            for (&n, &b) in &self.physics.by_node {
                if self.graph.contains(n) && self.graph.get(n)?.running && self.world_of(n) == Some(w) && self.physics.bodies.get(&b).is_some_and(|x| x.enabled) {
                    members.push((b, n));
                }
            }
            // Integrate dynamic bodies into their nodes.
            for (b, n) in &members {
                let body = self.physics.bodies.get_mut(b).expect("member body");
                if !body.dynamic {
                    continue;
                }
                if body.gravity {
                    body.velocity = body.velocity + world.gravity * dt;
                }
                let l = body.velocity.length();
                if l > body.velocity_limit {
                    body.velocity = body.velocity * (body.velocity_limit / l);
                }
                let (v, av, rot) = (body.velocity, body.angular_velocity, body.rotation_enabled);
                if v.is_zero() && av == 0. {
                    continue;
                }
                let parent = self.graph.get(*n)?.parent;
                let world_pos = self.graph.convert_to_world_space_ar(*n, Vec2::ZERO)?;
                let target = world_pos + v * dt;
                let (from, to) = match parent {
                    Some(p) => (self.graph.convert_to_node_space(p, world_pos)?, self.graph.convert_to_node_space(p, target)?),
                    None => (world_pos, target),
                };
                let pos = self.graph.get(*n)?.position + (to - from);
                self.graph.set_position(*n, pos)?;
                if rot && av != 0. {
                    let r = self.graph.get(*n)?.rotation() - av.to_degrees() * dt;
                    self.graph.set_rotation(*n, r)?;
                }
            }
            // Contacts.
            let mut shapes: Vec<(ObjId, ObjId, WorldShape)> = Vec::new();
            for (b, n) in &members {
                let m = self.body_matrix(*n)?;
                for sh in &self.physics.bodies[b].shapes {
                    if let Some(shape) = self.physics.shapes.get(sh) {
                        shapes.push((*b, *sh, self.world_shape(&m, shape)));
                    }
                }
            }
            let mut now: BTreeMap<(ObjId, ObjId), (ObjId, ObjId, Vec2, f32)> = BTreeMap::new();
            for i in 0..shapes.len() {
                for j in i + 1..shapes.len() {
                    if shapes[i].0 == shapes[j].0 {
                        continue;
                    }
                    let a_dyn = self.physics.bodies[&shapes[i].0].dynamic;
                    let b_dyn = self.physics.bodies[&shapes[j].0].dynamic;
                    if !a_dyn && !b_dyn {
                        continue;
                    }
                    if let Some((n, depth)) = overlap(&shapes[i].2, &shapes[j].2) {
                        // Keyed by ordered shape ids; the normal points from
                        // the first body to the second.
                        let (key, bodies, n) = if shapes[i].1 <= shapes[j].1 {
                            ((shapes[i].1, shapes[j].1), (shapes[i].0, shapes[j].0), n)
                        } else {
                            ((shapes[j].1, shapes[i].1), (shapes[j].0, shapes[i].0), Vec2::new(-n.x, -n.y))
                        };
                        now.insert(key, (bodies.0, bodies.1, n, depth));
                    }
                }
            }
            let old = self.physics.worlds[&w].contacts.clone();
            let mut next: BTreeMap<(ObjId, ObjId), (bool, bool)> = BTreeMap::new();
            for pair in now.keys() {
                if let Some(n) = old.get(pair) {
                    next.insert(*pair, *n);
                    continue;
                }
                let (sa, sb) = (&self.physics.shapes[&pair.0], &self.physics.shapes[&pair.1]);
                let notify = (sa.category & sb.contact_test) != 0 && (sa.contact_test & sb.category) != 0;
                let mut collide = if sa.group != 0 && sa.group == sb.group {
                    sa.group > 0
                } else {
                    (sa.category & sb.collision) != 0 && (sb.category & sa.collision) != 0
                };
                if notify {
                    collide &= self.contact_event(s, w, *pair, super::events::handler::PHYSICS_CONTACT_BEGIN)?;
                }
                next.insert(*pair, (notify, collide));
            }
            for (pair, (notify, _)) in &old {
                if !now.contains_key(pair) && *notify && self.physics.shapes.contains_key(&pair.0) && self.physics.shapes.contains_key(&pair.1) {
                    self.contact_event(s, w, *pair, super::events::handler::PHYSICS_CONTACT_SEPERATE)?;
                }
            }
            // Collision response between colliding pairs.
            for (pair, (ba, bb, n, depth)) in &now {
                if !next.get(pair).is_some_and(|x| x.1) {
                    continue;
                }
                self.resolve(*pair, *ba, *bb, *n, *depth)?;
            }
            if let Some(world) = self.physics.worlds.get_mut(&w) {
                world.contacts = next;
            }
        }
        Ok(())
    }

    /// Separates two colliding bodies along `n` (from `a` to `b`) by their
    /// inverse masses and applies the restitution impulse (elasticities
    /// multiply, as in Chipmunk).
    fn resolve(&mut self, (sa, sb): (ObjId, ObjId), a: ObjId, b: ObjId, n: Vec2, depth: f32) -> Result<()> {
        let inv = |rt: &Runtime, id: ObjId| rt.physics.bodies.get(&id).filter(|x| x.dynamic).map_or(0., |x| 1. / x.mass.max(1.0e-6));
        let (ia, ib) = (inv(self, a), inv(self, b));
        let total = ia + ib;
        if total <= 0. {
            return Ok(());
        }
        let e = self.physics.shapes.get(&sa).map_or(0.5, |x| x.restitution) * self.physics.shapes.get(&sb).map_or(0.5, |x| x.restitution);
        for (body, share, sign) in [(a, ia / total, -1.), (b, ib / total, 1.)] {
            if share <= 0. {
                continue;
            }
            let Some(node) = self.physics.bodies.get(&body).and_then(|x| x.node) else { continue };
            let push = n * (depth * share * sign);
            let parent = self.graph.get(node)?.parent;
            let world = self.graph.convert_to_world_space_ar(node, Vec2::ZERO)?;
            let (from, to) = match parent {
                Some(p) => (self.graph.convert_to_node_space(p, world)?, self.graph.convert_to_node_space(p, world + push)?),
                None => (world, world + push),
            };
            let pos = self.graph.get(node)?.position + (to - from);
            self.graph.set_position(node, pos)?;
        }
        let va = self.physics.bodies.get(&a).map_or(Vec2::ZERO, |x| x.velocity);
        let vb = self.physics.bodies.get(&b).map_or(Vec2::ZERO, |x| x.velocity);
        let rel = vb - va;
        let vn = rel.x * n.x + rel.y * n.y;
        if vn < 0. {
            let j = -(1. + e) * vn / total;
            if let Some(x) = self.physics.bodies.get_mut(&a) {
                x.velocity = x.velocity - n * (j * ia);
            }
            if let Some(x) = self.physics.bodies.get_mut(&b) {
                x.velocity = x.velocity + n * (j * ib);
            }
        }
        Ok(())
    }

    /// Runs the contact listeners; for "begin" the answer is false when any
    /// handler returned false.
    fn contact_event(&mut self, s: &mut dyn Script, world: NodeId, (a, b): (ObjId, ObjId), phase: i64) -> Result<bool> {
        let contact = self.new_object("PhysicsContact", Obj::Contact(a, b));
        let mut accepted = true;
        let order: Vec<u32> = self.events.listeners.iter().filter(|(_, l)| l.kind == super::events::Kind::PhysicsContact && l.registered && l.enabled && !l.paused).map(|(i, _)| *i).collect();
        for id in order {
            let Some(l) = self.events.listeners.get(&id).cloned() else { continue };
            if let Some(n) = l.node
                && self.world_of(n) != Some(world)
            {
                continue;
            }
            if let Some(h) = l.handlers.get(&phase).copied() {
                let r = s.call(self, h, vec![Arg::Obj(contact)])?;
                if phase == super::events::handler::PHYSICS_CONTACT_BEGIN && matches!(r.first(), Some(Arg::Bool(false)) | Some(Arg::Nil) | None) {
                    accepted = false;
                }
            }
        }
        Ok(accepted)
    }

    pub fn body(&self, id: ObjId) -> Result<&Body> {
        self.physics.bodies.get(&id).ok_or_else(|| anyhow::anyhow!("{} is not a PhysicsBody", self.class_of(id)))
    }
    pub fn body_mut(&mut self, id: ObjId) -> Result<&mut Body> {
        let class = self.class_of(id);
        self.physics.bodies.get_mut(&id).ok_or_else(|| anyhow::anyhow!("{class} is not a PhysicsBody"))
    }
    pub fn shape_mut(&mut self, id: ObjId) -> Result<&mut Shape> {
        let class = self.class_of(id);
        self.physics.shapes.get_mut(&id).ok_or_else(|| anyhow::anyhow!("{class} is not a PhysicsShape"))
    }

    pub fn new_body(&mut self, shapes: Vec<Shape>) -> ObjId {
        let body = self.new_object("PhysicsBody", Obj::Body);
        let mut ids = Vec::new();
        for mut sh in shapes {
            sh.body = Some(body);
            let class = match sh.geometry {
                Geometry::Circle { .. } => "PhysicsShapeCircle",
                Geometry::Polygon { .. } => "PhysicsShapePolygon",
                Geometry::Segment { .. } => "PhysicsShapeEdgeSegment",
            };
            let id = self.new_object(class, Obj::Shape);
            self.physics.shapes.insert(id, sh);
            ids.push(id);
        }
        self.physics.bodies.insert(body, Body { shapes: ids, ..Default::default() });
        body
    }

    pub fn new_shape(&mut self, class: &'static str, sh: Shape) -> ObjId {
        let id = self.new_object(class, Obj::Shape);
        self.physics.shapes.insert(id, sh);
        id
    }

    /// `Node::setPhysicsBody`.
    pub fn set_physics_body(&mut self, node: NodeId, body: Option<ObjId>) -> Result<()> {
        if let Some(old) = self.physics.by_node.remove(&node)
            && let Some(b) = self.physics.bodies.get_mut(&old)
        {
            b.node = None;
        }
        if let Some(b) = body {
            self.body_mut(b)?.node = Some(node);
            self.physics.by_node.insert(node, b);
        }
        Ok(())
    }

    /// `Scene::createWithPhysics`.
    pub fn add_world(&mut self, scene: NodeId) {
        self.physics.worlds.insert(scene, World::default());
    }

    pub fn is_scene_with_world(&self, n: NodeId) -> bool {
        matches!(self.ext.get(&n).map(|e| &e.content), Some(Content::Plain)) && self.physics.worlds.contains_key(&n)
    }
}
