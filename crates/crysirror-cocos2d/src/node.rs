// SPDX-License-Identifier: MPL-2.0
//! The cocos2d scene graph: `Node` state and the semantics of cocos2d-x
//! 3.17.2 `2d/CCNode.cpp` (MIT, see ../SOURCE.md) over an arena.
//!
//! * Children are kept in insertion order and sorted lazily by local Z,
//!   then order of arrival (`sortNodes`). `addChild` and `reorderChild`
//!   assign a new global order of arrival; `insertChild` alone does not.
//! * `node_to_parent` is `getNodeToParentTransform`: translation · rotation
//!   (quaternion from X/Y/Z rotation, separate Z_X/Z_Y skew-rotation) ·
//!   scale · skew, then the anchor offset. Position is moved by the anchor
//!   when `ignoreAnchorPointForPosition` is set.
//! * Displayed colour and opacity cascade only through nodes that enable
//!   the cascade (`updateDisplayedOpacity`/`updateDisplayedColor`).
use crate::math::{Mat4, Quaternion, Rect, Size, Vec2, degrees_to_radians};
use anyhow::{Context, Result, bail, ensure};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(u32);

impl NodeId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// `Node::INVALID_TAG`.
pub const INVALID_TAG: i32 = -1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color3B {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color3B {
    pub const WHITE: Color3B = Color3B { r: 255, g: 255, b: 255 };
}

#[derive(Clone, Debug)]
pub struct Node {
    pub parent: Option<NodeId>,
    children: Vec<NodeId>,
    reorder_dirty: bool,
    pub tag: i32,
    pub name: String,
    pub local_z: i32,
    pub global_z: f32,
    order_of_arrival: u32,
    pub position: Vec2,
    pub position_z: f32,
    pub rotation_x: f32,
    pub rotation_y: f32,
    rotation_z_x: f32,
    rotation_z_y: f32,
    quat: Quaternion,
    pub scale_x: f32,
    pub scale_y: f32,
    pub scale_z: f32,
    pub skew_x: f32,
    pub skew_y: f32,
    anchor: Vec2,
    anchor_points: Vec2,
    content_size: Size,
    pub ignore_anchor_for_position: bool,
    pub visible: bool,
    real_opacity: u8,
    displayed_opacity: u8,
    real_color: Color3B,
    displayed_color: Color3B,
    cascade_opacity: bool,
    cascade_color: bool,
    pub running: bool,
    /// The class that created the node (`cc.Sprite`, ...).
    pub kind: &'static str,
    pub additional: Option<Mat4>,
    /// The sprite frame object a sprite displays (`Animate` reads and
    /// replaces it).
    pub frame: Option<u32>,
}

impl Node {
    fn new(kind: &'static str) -> Self {
        Self {
            parent: None,
            children: Vec::new(),
            reorder_dirty: false,
            tag: INVALID_TAG,
            name: String::new(),
            local_z: 0,
            global_z: 0.,
            order_of_arrival: 0,
            position: Vec2::ZERO,
            position_z: 0.,
            rotation_x: 0.,
            rotation_y: 0.,
            rotation_z_x: 0.,
            rotation_z_y: 0.,
            quat: Quaternion::default(),
            scale_x: 1.,
            scale_y: 1.,
            scale_z: 1.,
            skew_x: 0.,
            skew_y: 0.,
            anchor: Vec2::ZERO,
            anchor_points: Vec2::ZERO,
            content_size: Size::ZERO,
            ignore_anchor_for_position: false,
            visible: true,
            real_opacity: 255,
            displayed_opacity: 255,
            real_color: Color3B::WHITE,
            displayed_color: Color3B::WHITE,
            cascade_opacity: false,
            cascade_color: false,
            running: false,
            kind,
            additional: None,
            frame: None,
        }
    }

    pub fn anchor_point(&self) -> Vec2 {
        self.anchor
    }
    pub fn anchor_in_points(&self) -> Vec2 {
        self.anchor_points
    }
    pub fn content_size(&self) -> Size {
        self.content_size
    }
    pub fn opacity(&self) -> u8 {
        self.real_opacity
    }
    pub fn displayed_opacity(&self) -> u8 {
        self.displayed_opacity
    }
    pub fn color(&self) -> Color3B {
        self.real_color
    }
    pub fn displayed_color(&self) -> Color3B {
        self.displayed_color
    }
    pub fn cascade_opacity(&self) -> bool {
        self.cascade_opacity
    }
    pub fn cascade_color(&self) -> bool {
        self.cascade_color
    }
    /// `getRotation` (asserts equal Z_X/Z_Y upstream; returns Z_X).
    pub fn rotation(&self) -> f32 {
        self.rotation_z_x
    }
    pub fn rotation_skew(&self) -> (f32, f32) {
        (self.rotation_z_x, self.rotation_z_y)
    }
    pub fn order_of_arrival(&self) -> u32 {
        self.order_of_arrival
    }

    fn update_quat(&mut self) {
        let hx = degrees_to_radians(self.rotation_x / 2.);
        let hy = degrees_to_radians(self.rotation_y / 2.);
        let hz = if self.rotation_z_x == self.rotation_z_y { -degrees_to_radians(self.rotation_z_x / 2.) } else { 0. };
        let (cx, sx, cy, sy, cz, sz) = (hx.cos(), hx.sin(), hy.cos(), hy.sin(), hz.cos(), hz.sin());
        self.quat = Quaternion {
            x: sx * cy * cz - cx * sy * sz,
            y: cx * sy * cz + sx * cy * sz,
            z: cx * cy * sz - sx * sy * cz,
            w: cx * cy * cz + sx * sy * sz,
        };
    }

    /// `getNodeToParentTransform` without the additional transform cache.
    pub fn node_to_parent(&self) -> Mat4 {
        let (mut x, mut y) = (self.position.x, self.position.y);
        if self.ignore_anchor_for_position {
            x += self.anchor_points.x;
            y += self.anchor_points.y;
        }
        let mut t = Mat4::rotation(self.quat);
        if self.rotation_z_x != self.rotation_z_y {
            let (rx, ry) = (-degrees_to_radians(self.rotation_z_x), -degrees_to_radians(self.rotation_z_y));
            let (cx, sx, cy, sy) = (rx.cos(), rx.sin(), ry.cos(), ry.sin());
            let m = t.m;
            t.m[0] = cy * m[0] - sx * m[1];
            t.m[4] = cy * m[4] - sx * m[5];
            t.m[8] = cy * m[8] - sx * m[9];
            t.m[1] = sy * m[0] + cx * m[1];
            t.m[5] = sy * m[4] + cx * m[5];
            t.m[9] = sy * m[8] + cx * m[9];
        }
        let mut t = Mat4::translation(x, y, self.position_z) * t;
        for (axis, s) in [self.scale_x, self.scale_y, self.scale_z].into_iter().enumerate() {
            if s != 1. {
                for k in 0..3 {
                    t.m[axis * 4 + k] *= s;
                }
            }
        }
        if self.skew_x != 0. || self.skew_y != 0. {
            let skew = Mat4 {
                m: [
                    1., degrees_to_radians(self.skew_y).tan(), 0., 0.,
                    degrees_to_radians(self.skew_x).tan(), 1., 0., 0.,
                    0., 0., 1., 0.,
                    0., 0., 0., 1.,
                ],
            };
            t = t * skew;
        }
        let a = self.anchor_points;
        if !a.is_zero() {
            t.m[12] += t.m[0] * -a.x + t.m[4] * -a.y;
            t.m[13] += t.m[1] * -a.x + t.m[5] * -a.y;
            t.m[14] += t.m[2] * -a.x + t.m[6] * -a.y;
        }
        match self.additional {
            Some(extra) => t * extra,
            None => t,
        }
    }
}

/// All nodes of one director. Freed slots are reused; a `NodeId` is valid
/// until `destroy` releases its subtree.
#[derive(Default)]
pub struct Graph {
    nodes: Vec<Option<Node>>,
    free: Vec<u32>,
    arrival: u32,
}

impl Graph {
    pub fn create(&mut self, kind: &'static str) -> NodeId {
        let node = Node::new(kind);
        match self.free.pop() {
            Some(i) => {
                self.nodes[i as usize] = Some(node);
                NodeId(i)
            }
            None => {
                self.nodes.push(Some(node));
                NodeId(self.nodes.len() as u32 - 1)
            }
        }
    }

    pub fn get(&self, id: NodeId) -> Result<&Node> {
        self.nodes.get(id.index()).and_then(Option::as_ref).context("released cocos2d node")
    }
    pub fn get_mut(&mut self, id: NodeId) -> Result<&mut Node> {
        self.nodes.get_mut(id.index()).and_then(Option::as_mut).context("released cocos2d node")
    }
    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.get(id.index()).is_some_and(Option::is_some)
    }

    fn next_arrival(&mut self) -> u32 {
        self.arrival = self.arrival.wrapping_add(1);
        self.arrival
    }

    /// `addChild(child, localZOrder, tag/name)`.
    pub fn add_child(&mut self, parent: NodeId, child: NodeId, z: i32, tag: Option<i32>, name: Option<&str>) -> Result<()> {
        self.insert(parent, child, z, tag, name, true)
    }

    /// `addChild` without the running-flag propagation: a host that sends
    /// `onEnter` itself sets the flags as it walks.
    pub fn attach(&mut self, parent: NodeId, child: NodeId, z: i32, tag: Option<i32>, name: Option<&str>) -> Result<()> {
        self.insert(parent, child, z, tag, name, false)
    }

    /// Releases one node: its children stay alive, detached.
    pub fn free(&mut self, id: NodeId) -> Result<()> {
        if let Some(parent) = self.get(id)?.parent
            && self.contains(parent)
        {
            self.get_mut(parent)?.children.retain(|c| *c != id);
        }
        let node = self.nodes[id.index()].take().context("released cocos2d node")?;
        for c in node.children {
            if let Some(Some(n)) = self.nodes.get_mut(c.index()) {
                n.parent = None;
            }
        }
        self.free.push(id.0);
        Ok(())
    }

    /// Detaches `child` without touching the running flags.
    pub fn detach(&mut self, child: NodeId) -> Result<()> {
        let Some(parent) = self.get(child)?.parent else { return Ok(()) };
        self.get_mut(parent)?.children.retain(|c| *c != child);
        self.get_mut(child)?.parent = None;
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.nodes.iter().filter(|n| n.is_some()).count()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn insert(&mut self, parent: NodeId, child: NodeId, z: i32, tag: Option<i32>, name: Option<&str>, propagate: bool) -> Result<()> {
        ensure!(parent != child, "cocos2d node added to itself");
        ensure!(self.get(child)?.parent.is_none(), "child already added. It can't be added again");
        let mut up = Some(parent);
        while let Some(p) = up {
            ensure!(p != child, "cocos2d node added below its own subtree");
            up = self.get(p)?.parent;
        }
        let arrival = self.next_arrival();
        let p = self.get_mut(parent)?;
        p.children.push(child);
        p.reorder_dirty = true;
        let running = p.running;
        let c = self.get_mut(child)?;
        c.local_z = z;
        if let Some(tag) = tag {
            c.tag = tag;
        }
        if let Some(name) = name {
            c.name = name.to_owned();
        }
        c.parent = Some(parent);
        c.order_of_arrival = arrival;
        if running && propagate {
            self.set_running(child, true)?;
        }
        if self.get(parent)?.cascade_color {
            self.update_cascade_color(child)?;
        }
        if self.get(parent)?.cascade_opacity {
            self.update_cascade_opacity(child)?;
        }
        Ok(())
    }

    /// `removeFromParent`: detaches without releasing the subtree.
    pub fn remove_from_parent(&mut self, child: NodeId) -> Result<()> {
        let Some(parent) = self.get(child)?.parent else { return Ok(()) };
        self.get_mut(parent)?.children.retain(|c| *c != child);
        if self.get(child)?.running {
            self.set_running(child, false)?;
        }
        self.get_mut(child)?.parent = None;
        Ok(())
    }

    /// Release a detached subtree (the last reference went away).
    pub fn destroy(&mut self, id: NodeId) -> Result<()> {
        self.remove_from_parent(id)?;
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let node = self.nodes[n.index()].take().context("released cocos2d node")?;
            stack.extend(node.children);
            self.free.push(n.0);
        }
        Ok(())
    }

    pub fn reorder_child(&mut self, child: NodeId, z: i32) -> Result<()> {
        let parent = self.get(child)?.parent.context("reorderChild of a node without parent")?;
        let arrival = self.next_arrival();
        self.get_mut(parent)?.reorder_dirty = true;
        let c = self.get_mut(child)?;
        c.order_of_arrival = arrival;
        c.local_z = z;
        Ok(())
    }

    /// `setLocalZOrder`.
    pub fn set_local_z(&mut self, id: NodeId, z: i32) -> Result<()> {
        if self.get(id)?.local_z == z {
            return Ok(());
        }
        if self.get(id)?.parent.is_some() {
            self.reorder_child(id, z)
        } else {
            self.get_mut(id)?.local_z = z;
            Ok(())
        }
    }

    /// Children in insertion order (`getChildren` before sorting).
    pub fn children(&self, id: NodeId) -> Result<&[NodeId]> {
        Ok(&self.get(id)?.children)
    }

    /// `sortAllChildren`: stable by (local Z, order of arrival).
    pub fn sort_children(&mut self, id: NodeId) -> Result<&[NodeId]> {
        if self.get(id)?.reorder_dirty {
            let mut children = std::mem::take(&mut self.get_mut(id)?.children);
            let mut keys = Vec::with_capacity(children.len());
            for c in &children {
                let n = self.get(*c)?;
                keys.push((n.local_z, n.order_of_arrival));
            }
            let mut order: Vec<usize> = (0..children.len()).collect();
            order.sort_by_key(|&i| keys[i]);
            children = order.into_iter().map(|i| children[i]).collect();
            let node = self.get_mut(id)?;
            node.children = children;
            node.reorder_dirty = false;
        }
        Ok(&self.get(id)?.children)
    }

    pub fn child_by_tag(&self, id: NodeId, tag: i32) -> Result<Option<NodeId>> {
        for c in self.children(id)? {
            if self.get(*c)?.tag == tag {
                return Ok(Some(*c));
            }
        }
        Ok(None)
    }

    pub fn child_by_name(&self, id: NodeId, name: &str) -> Result<Option<NodeId>> {
        for c in self.children(id)? {
            if self.get(*c)?.name == name {
                return Ok(Some(*c));
            }
        }
        Ok(None)
    }

    /// onEnter/onExit propagation of the running flag.
    pub fn set_running(&mut self, id: NodeId, running: bool) -> Result<()> {
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let node = self.get_mut(n)?;
            node.running = running;
            stack.extend(node.children.iter().copied());
        }
        Ok(())
    }

    pub fn set_position(&mut self, id: NodeId, p: Vec2) -> Result<()> {
        self.get_mut(id)?.position = p;
        Ok(())
    }

    /// `setRotation`: both Z angles.
    pub fn set_rotation(&mut self, id: NodeId, degrees: f32) -> Result<()> {
        let n = self.get_mut(id)?;
        n.rotation_z_x = degrees;
        n.rotation_z_y = degrees;
        n.update_quat();
        Ok(())
    }
    pub fn set_rotation_skew(&mut self, id: NodeId, x: f32, y: f32) -> Result<()> {
        let n = self.get_mut(id)?;
        n.rotation_z_x = x;
        n.rotation_z_y = y;
        n.update_quat();
        Ok(())
    }
    /// `setRotation3D`: X and Y degrees, Z as both Z angles.
    pub fn set_rotation_3d(&mut self, id: NodeId, [x, y, z]: [f32; 3]) -> Result<()> {
        let n = self.get_mut(id)?;
        n.rotation_x = x;
        n.rotation_y = y;
        n.rotation_z_x = z;
        n.rotation_z_y = z;
        n.update_quat();
        Ok(())
    }

    /// `setAnchorPoint` keeps the anchor in points in step with the size.
    pub fn set_anchor_point(&mut self, id: NodeId, a: Vec2) -> Result<()> {
        let n = self.get_mut(id)?;
        if n.anchor != a {
            n.anchor = a;
            n.anchor_points = Vec2::new(n.content_size.width * a.x, n.content_size.height * a.y);
        }
        Ok(())
    }
    pub fn set_content_size(&mut self, id: NodeId, s: Size) -> Result<()> {
        let n = self.get_mut(id)?;
        if n.content_size != s {
            n.content_size = s;
            n.anchor_points = Vec2::new(s.width * n.anchor.x, s.height * n.anchor.y);
        }
        Ok(())
    }

    /// `getParentToNodeTransform` chains up to (excluding) `ancestor`.
    pub fn node_to_ancestor(&self, id: NodeId, ancestor: Option<NodeId>) -> Result<Mat4> {
        let mut t = self.get(id)?.node_to_parent();
        let mut p = self.get(id)?.parent;
        while let Some(n) = p {
            if Some(n) == ancestor {
                break;
            }
            t = self.get(n)?.node_to_parent() * t;
            p = self.get(n)?.parent;
        }
        Ok(t)
    }
    pub fn node_to_world(&self, id: NodeId) -> Result<Mat4> {
        self.node_to_ancestor(id, None)
    }
    pub fn convert_to_world_space(&self, id: NodeId, p: Vec2) -> Result<Vec2> {
        Ok(self.node_to_world(id)?.transform_point(p))
    }
    pub fn convert_to_node_space(&self, id: NodeId, p: Vec2) -> Result<Vec2> {
        Ok(self.node_to_world(id)?.inverse().transform_point(p))
    }
    /// `convertToWorldSpaceAR`/`convertToNodeSpaceAR` offset by the anchor.
    pub fn convert_to_world_space_ar(&self, id: NodeId, p: Vec2) -> Result<Vec2> {
        self.convert_to_world_space(id, p + self.get(id)?.anchor_points)
    }
    pub fn convert_to_node_space_ar(&self, id: NodeId, p: Vec2) -> Result<Vec2> {
        Ok(self.convert_to_node_space(id, p)? - self.get(id)?.anchor_points)
    }
    /// `getBoundingBox`: the content rectangle in parent space.
    pub fn bounding_box(&self, id: NodeId) -> Result<Rect> {
        let n = self.get(id)?;
        Ok(Rect::new(0., 0., n.content_size.width, n.content_size.height).apply(&n.node_to_parent()))
    }

    pub fn set_opacity(&mut self, id: NodeId, opacity: u8) -> Result<()> {
        let n = self.get_mut(id)?;
        n.real_opacity = opacity;
        n.displayed_opacity = opacity;
        self.update_cascade_opacity(id)
    }
    pub fn set_color(&mut self, id: NodeId, color: Color3B) -> Result<()> {
        let n = self.get_mut(id)?;
        n.real_color = color;
        n.displayed_color = color;
        self.update_cascade_color(id)
    }

    fn parent_cascade<T>(&self, id: NodeId, enabled: fn(&Node) -> bool, value: fn(&Node) -> T, default: T) -> Result<T> {
        Ok(match self.get(id)?.parent {
            Some(p) if enabled(self.get(p)?) => value(self.get(p)?),
            _ => default,
        })
    }

    /// `updateCascadeOpacity`.
    pub fn update_cascade_opacity(&mut self, id: NodeId) -> Result<()> {
        let parent = self.parent_cascade(id, |n| n.cascade_opacity, |n| n.displayed_opacity, 255)?;
        self.update_displayed_opacity(id, parent)
    }
    pub fn update_displayed_opacity(&mut self, id: NodeId, parent: u8) -> Result<()> {
        let n = self.get_mut(id)?;
        // GLubyte = _realOpacity * parentOpacity / 255.0 truncates.
        n.displayed_opacity = (f64::from(n.real_opacity) * f64::from(parent) / 255.0) as u8;
        if n.cascade_opacity {
            let (shown, children) = (n.displayed_opacity, n.children.clone());
            for c in children {
                self.update_displayed_opacity(c, shown)?;
            }
        }
        Ok(())
    }
    pub fn set_cascade_opacity(&mut self, id: NodeId, enabled: bool) -> Result<()> {
        let n = self.get_mut(id)?;
        if n.cascade_opacity == enabled {
            return Ok(());
        }
        n.cascade_opacity = enabled;
        if enabled {
            self.update_cascade_opacity(id)
        } else {
            n.displayed_opacity = n.real_opacity;
            for c in n.children.clone() {
                self.update_displayed_opacity(c, 255)?;
            }
            Ok(())
        }
    }

    pub fn update_cascade_color(&mut self, id: NodeId) -> Result<()> {
        let parent = self.parent_cascade(id, |n| n.cascade_color, |n| n.displayed_color, Color3B::WHITE)?;
        self.update_displayed_color(id, parent)
    }
    pub fn update_displayed_color(&mut self, id: NodeId, parent: Color3B) -> Result<()> {
        let n = self.get_mut(id)?;
        let mix = |a: u8, b: u8| (f64::from(a) * f64::from(b) / 255.0) as u8;
        n.displayed_color = Color3B { r: mix(n.real_color.r, parent.r), g: mix(n.real_color.g, parent.g), b: mix(n.real_color.b, parent.b) };
        if n.cascade_color {
            let (shown, children) = (n.displayed_color, n.children.clone());
            for c in children {
                self.update_displayed_color(c, shown)?;
            }
        }
        Ok(())
    }
    pub fn set_cascade_color(&mut self, id: NodeId, enabled: bool) -> Result<()> {
        let n = self.get_mut(id)?;
        if n.cascade_color == enabled {
            return Ok(());
        }
        n.cascade_color = enabled;
        if enabled {
            self.update_cascade_color(id)
        } else {
            n.displayed_color = n.real_color;
            for c in n.children.clone() {
                self.update_displayed_color(c, Color3B::WHITE)?;
            }
            Ok(())
        }
    }

    /// The subtree in visit order: children with negative local Z, the node,
    /// then the rest (`Node::visit`). Invisible nodes are skipped whole.
    pub fn visit_order(&mut self, root: NodeId) -> Result<Vec<NodeId>> {
        let mut out = Vec::new();
        self.visit_into(root, &mut out)?;
        Ok(out)
    }
    fn visit_into(&mut self, id: NodeId, out: &mut Vec<NodeId>) -> Result<()> {
        if !self.get(id)?.visible {
            return Ok(());
        }
        let children = self.sort_children(id)?.to_vec();
        let split = children.iter().position(|c| self.nodes[c.index()].as_ref().is_some_and(|n| n.local_z >= 0)).unwrap_or(children.len());
        for c in &children[..split] {
            self.visit_into(*c, out)?;
        }
        out.push(id);
        for c in &children[split..] {
            self.visit_into(*c, out)?;
        }
        Ok(())
    }

    pub fn require_kind(&self, id: NodeId, kinds: &[&str]) -> Result<()> {
        let kind = self.get(id)?.kind;
        if !kinds.contains(&kind) {
            bail!("cocos2d {kind} is not one of {kinds:?}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec2, b: Vec2) -> bool {
        (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3
    }

    #[test]
    fn children_sort_by_z_then_arrival_and_visit_negative_first() -> Result<()> {
        let mut g = Graph::default();
        let root = g.create("cc.Node");
        let [a, b, c] = [g.create("cc.Node"), g.create("cc.Node"), g.create("cc.Node")];
        g.add_child(root, a, 1, None, None)?;
        g.add_child(root, b, -1, Some(7), None)?;
        g.add_child(root, c, 1, None, Some("c"))?;
        assert_eq!(g.sort_children(root)?, [b, a, c]);
        g.reorder_child(a, 1)?; // a new arrival puts a after c at equal Z
        assert_eq!(g.sort_children(root)?, [b, c, a]);
        assert_eq!(g.visit_order(root)?, [b, root, c, a]);
        assert_eq!(g.child_by_tag(root, 7)?, Some(b));
        assert_eq!(g.child_by_name(root, "c")?, Some(c));
        assert!(g.add_child(a, root, 0, None, None).is_err());
        Ok(())
    }

    #[test]
    fn transform_follows_anchor_rotation_scale_and_skew() -> Result<()> {
        let mut g = Graph::default();
        let parent = g.create("cc.Node");
        let n = g.create("cc.Node");
        g.add_child(parent, n, 0, None, None)?;
        g.set_position(parent, Vec2::new(100., 50.))?;
        g.set_content_size(n, Size::new(40., 20.))?;
        g.set_anchor_point(n, Vec2::new(0.5, 0.5))?;
        g.set_position(n, Vec2::new(10., 0.))?;
        // The anchor maps onto the position.
        assert!(close(g.convert_to_world_space(n, Vec2::new(20., 10.))?, Vec2::new(110., 50.)));
        g.set_rotation(n, 90.)?; // clockwise in cocos2d
        assert!(close(g.convert_to_world_space(n, Vec2::new(40., 10.))?, Vec2::new(110., 30.)));
        g.set_rotation(n, 0.)?;
        g.get_mut(n)?.scale_x = 2.;
        assert!(close(g.convert_to_world_space(n, Vec2::new(40., 10.))?, Vec2::new(150., 50.)));
        let back = g.convert_to_node_space(n, Vec2::new(150., 50.))?;
        assert!(close(back, Vec2::new(40., 10.)));
        g.get_mut(n)?.scale_x = 1.;
        g.get_mut(n)?.skew_x = 45.;
        assert!(close(g.convert_to_world_space(n, Vec2::new(20., 20.))?, Vec2::new(120., 60.)));
        g.get_mut(n)?.ignore_anchor_for_position = true;
        g.get_mut(n)?.skew_x = 0.;
        assert!(close(g.convert_to_world_space(n, Vec2::ZERO)?, Vec2::new(110., 50.)));
        Ok(())
    }

    #[test]
    fn opacity_and_colour_cascade_only_through_enabled_nodes() -> Result<()> {
        let mut g = Graph::default();
        let p = g.create("cc.Node");
        let c = g.create("cc.Node");
        g.add_child(p, c, 0, None, None)?;
        g.set_opacity(c, 200)?;
        g.set_opacity(p, 128)?;
        assert_eq!(g.get(c)?.displayed_opacity(), 200);
        g.set_cascade_opacity(p, true)?;
        assert_eq!(g.get(c)?.displayed_opacity(), 100); // 200 * 128 / 255
        g.set_cascade_color(p, true)?;
        g.set_color(p, Color3B { r: 255, g: 0, b: 128 })?;
        assert_eq!(g.get(c)?.displayed_color(), Color3B { r: 255, g: 0, b: 128 });
        g.set_cascade_opacity(p, false)?;
        assert_eq!(g.get(c)?.displayed_opacity(), 200);
        g.destroy(p)?;
        assert!(!g.contains(c));
        Ok(())
    }
}
