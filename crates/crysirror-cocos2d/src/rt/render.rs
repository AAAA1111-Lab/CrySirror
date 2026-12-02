// SPDX-License-Identifier: MPL-2.0
//! The visit (3.x `Node::visit`/`draw`) as CrySirror retained layers.
//!
//! The root group maps GL points (bottom-left origin, y up) onto the
//! canvas: the design-resolution scale, the viewport offset and a vertical
//! flip. Every visible node is a group layer whose local matrix is
//! `getNodeToParentTransform`; children with negative local Z precede the
//! node's own content, the rest follow (painter order). Content layers
//! carry the node's displayed colour and opacity (the cascades are
//! already resolved by the graph): sprites are image quads with the
//! upstream texture coordinates, colour layers solid fills, labels glyph
//! runs, tile layers one quad per tile and particle systems one quad per
//! live particle. A transition draws its outgoing and incoming scenes in
//! its own order with the effect's group opacity and colour overlay.
use super::draw;
use super::sprite::{self, Quad};
use super::{Content, Runtime};
use crate::math::{Mat4, Vec2};
use crate::node::NodeId;
use anyhow::Result;
use serde_json::{Value as J, json};

pub struct Builder<'a> {
    rt: &'a mut Runtime,
    next: u32,
    order: i32,
    pub out: Vec<J>,
}

fn col(a: [f32; 6]) -> [f32; 16] {
    [a[0], a[1], 0., 0., a[2], a[3], 0., 0., 0., 0., 1., 0., a[4], a[5], 0., 1.]
}

fn det2(m: &[f32; 16]) -> f32 {
    m[0] * m[5] - m[1] * m[4]
}

fn affine2(m: &Mat4) -> [f32; 16] {
    // A 2D layer pose: depth terms of 3D rotations are dropped.
    let m = m.m;
    [m[0], m[1], 0., 0., m[4], m[5], 0., 0., 0., 0., 1., 0., m[12], m[13], 0., 1.]
}

impl<'a> Builder<'a> {
    pub fn new(rt: &'a mut Runtime) -> Self {
        Builder { rt, next: 1, order: 0, out: Vec::new() }
    }

    fn put(&mut self, mut layer: J) -> u32 {
        let id = self.next;
        self.next += 1;
        self.order += 1;
        layer["id"] = json!(id);
        layer["order"] = json!([0, self.order]);
        self.out.push(json!({"op": "put", "layer": layer}));
        id
    }

    fn group(&mut self, parent: Option<u32>, matrix: Option<[f32; 16]>, opacity: u8) -> u32 {
        let mut l = json!({"rect": [0., 0., 1.0e-3, 1.0e-3], "paint": {"kind": "group"}, "opacity": opacity});
        if let Some(p) = parent {
            l["parent"] = json!(p);
        }
        if let Some(m) = matrix {
            l["transform"] = json!({"local_matrix": m});
        }
        self.put(l)
    }

    /// The frame: the running scene and the notification node.
    pub fn frame(mut self, canvas: [f32; 2]) -> Result<Vec<J>> {
        let d = &self.rt.director;
        let root = [d.scale.x, 0., 0., -d.scale.y, d.viewport.origin.x, canvas[1] - d.viewport.origin.y];
        let root = self.group(None, Some(col(root)), 255);
        if let Some(scene) = self.rt.director.running {
            self.visit(scene, root, 255)?;
        }
        if let Some(n) = self.rt.director.notification {
            self.visit(n, root, 255)?;
        }
        Ok(self.out)
    }

    fn visit(&mut self, n: NodeId, parent: u32, opacity: u8) -> Result<()> {
        if !self.rt.graph.contains(n) || !self.rt.graph.get(n)?.visible {
            return Ok(());
        }
        let m = affine2(&self.rt.graph.get(n)?.node_to_parent());
        if det2(&m).abs() < 1.0e-12 || m.iter().any(|v| !v.is_finite()) {
            return Ok(());
        }
        let id = self.group(Some(parent), Some(m), opacity);
        if let Some(c) = self.clip_rect(n)?
            && let Some(op) = self.out.last_mut()
        {
            op["layer"]["clip"] = json!(c);
        }
        if let Some(t) = self.rt.transition_of_pub(n) {
            return self.transition(n, id, t);
        }
        let children = self.rt.graph.sort_children(n)?.to_vec();
        let split = children.iter().position(|c| self.rt.graph.get(*c).is_ok_and(|x| x.local_z >= 0)).unwrap_or(children.len());
        for c in &children[..split] {
            self.visit(*c, id, 255)?;
        }
        self.content(n, id)?;
        for c in &children[split..] {
            self.visit(*c, id, 255)?;
        }
        Ok(())
    }

    fn transition(&mut self, n: NodeId, id: u32, (in_scene, out_scene): (NodeId, NodeId)) -> Result<()> {
        let Content::Transition(t) = &self.rt.ext(n)?.content else { return Ok(()) };
        let (on_top, out_alpha, in_alpha, overlay) = (t.in_on_top, t.out_alpha, t.in_alpha, t.overlay);
        if on_top {
            self.visit(out_scene, id, out_alpha)?;
            self.visit(in_scene, id, in_alpha)?;
        } else {
            self.visit(in_scene, id, in_alpha)?;
            self.visit(out_scene, id, out_alpha)?;
        }
        if let Some(c) = overlay {
            let s = self.rt.director.win_size();
            self.put(json!({"parent": id, "rect": [0., 0., s.width, s.height], "paint": {"kind": "solid", "color": [c[0], c[1], c[2], 255]}, "opacity": c[3]}));
        }
        Ok(())
    }

    fn tint(&self, n: NodeId) -> Result<([u8; 4], u8)> {
        let node = self.rt.graph.get(n)?;
        let c = node.displayed_color();
        Ok(([c.r, c.g, c.b, 255], node.displayed_opacity()))
    }

    fn quad(&mut self, parent: u32, asset: &str, q: &Quad, tint: [u8; 4], opacity: u8, additive: bool) {
        if asset.is_empty() || q.size.width <= 0. || q.size.height <= 0. {
            return;
        }
        let mut l = json!({
            "parent": parent,
            "rect": [0., 0., q.size.width, q.size.height],
            "paint": {"kind": "image", "asset": asset, "tint": tint},
            "opacity": opacity,
            "uv": q.uv,
            "transform": {"local_matrix": col(q.matrix)},
        });
        if additive {
            l["blend"] = json!("add");
        }
        self.put(l);
    }

    /// The sprite's batch node draws additively.
    fn batch_additive(&self, n: NodeId) -> bool {
        self.rt.graph.get(n).ok().and_then(|x| x.parent).and_then(|p| self.rt.ext.get(&p)).is_some_and(|e| e.batch_additive)
    }

    fn mesh(&mut self, parent: u32, tris: &[draw::Tri], opacity: u8) {
        if let Some((paint, rect, m)) = draw::mesh_layer(tris, None) {
            self.put(json!({"parent": parent, "rect": rect, "paint": paint, "opacity": opacity, "transform": {"local_matrix": m}}));
        }
    }

    /// A `ClippingNode`'s clip: its stencil's bounds in the node's space
    /// (rectangular stencils clip exactly; others by their bounds).
    fn clip_rect(&mut self, n: NodeId) -> Result<Option<[f32; 4]>> {
        let Content::Clip { stencil: Some(st), inverted, .. } = self.rt.ext(n)?.content.clone() else { return Ok(None) };
        if !self.rt.graph.contains(st) {
            return Ok(None);
        }
        if inverted {
            self.rt.warn_once("inverted ClippingNode is drawn unclipped");
            return Ok(None);
        }
        let local = match &self.rt.ext(st)?.content {
            Content::Draw(tris) if !tris.is_empty() => {
                let xs = tris.iter().flat_map(|t| t.p).map(|p| p.x);
                let ys = tris.iter().flat_map(|t| t.p).map(|p| p.y);
                let (x0, x1) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max));
                let (y0, y1) = (ys.clone().fold(f32::MAX, f32::min), ys.fold(f32::MIN, f32::max));
                if tris.len() != 2 {
                    self.rt.warn_once("ClippingNode with a non-rectangular stencil clips to its bounds");
                }
                crate::math::Rect::new(x0, y0, x1 - x0, y1 - y0)
            }
            _ => {
                let s = self.rt.graph.get(st)?.content_size();
                if matches!(self.rt.ext(st)?.content, Content::Sprite(_)) {
                    self.rt.warn_once("ClippingNode with a sprite stencil clips to its bounds");
                }
                crate::math::Rect::new(0., 0., s.width, s.height)
            }
        };
        let r = local.apply(&self.rt.graph.get(st)?.node_to_parent());
        Ok(Some([r.origin.x, r.origin.y, r.size.width.max(0.), r.size.height.max(0.)]))
    }

    fn content(&mut self, n: NodeId, id: u32) -> Result<()> {
        let content = self.rt.ext(n)?.content.clone();
        match content {
            Content::Sprite(sp) if sp.nine.is_some() => {
                if let Some((tex, quads)) = sprite::nine_geometry(self.rt, n)? {
                    let asset = self.rt.texture(tex)?.asset.clone();
                    let (tint, opacity) = self.tint(n)?;
                    for q in &quads {
                        self.quad(id, &asset, q, tint, opacity, sp.additive || self.batch_additive(n));
                    }
                }
            }
            Content::Sprite(sp) => {
                if let Some((tex, q)) = sprite::geometry(self.rt, n)? {
                    let asset = self.rt.texture(tex)?.asset.clone();
                    let (tint, opacity) = self.tint(n)?;
                    self.quad(id, &asset, &q, tint, opacity, sp.additive || self.batch_additive(n));
                }
            }
            Content::Color(gradient) => {
                let size = self.rt.graph.get(n)?.content_size();
                let (tint, opacity) = self.tint(n)?;
                if size.width > 0. && size.height > 0. {
                    match gradient.and_then(|g| draw::gradient_corners(tint, g.start[3], g.end, g.end[3], opacity, g.vector, g.compressed)) {
                        Some([bl, br, tl, tr]) => {
                            let (w, hh) = (size.width, size.height);
                            let tris = [
                                draw::Tri { p: [Vec2::new(0., 0.), Vec2::new(w, 0.), Vec2::new(w, hh)], c: [bl, br, tr] },
                                draw::Tri { p: [Vec2::new(0., 0.), Vec2::new(w, hh), Vec2::new(0., hh)], c: [bl, tr, tl] },
                            ];
                            self.mesh(id, &tris, 255);
                        }
                        None => {
                            self.put(json!({"parent": id, "rect": [0., 0., size.width, size.height], "paint": {"kind": "solid", "color": tint}, "opacity": opacity}));
                        }
                    }
                }
            }
            Content::Label(label) => {
                let Some(layout) = &label.layout else { return Ok(()) };
                if layout.glyphs.is_empty() {
                    return Ok(());
                }
                let (tint, opacity) = self.tint(n)?;
                let color = if label.legacy {
                    tint
                } else {
                    let t = label.text_color;
                    [((t[0] as u32 * tint[0] as u32) / 255) as u8, ((t[1] as u32 * tint[1] as u32) / 255) as u8, ((t[2] as u32 * tint[2] as u32) / 255) as u8, 255]
                };
                let h = layout.size.height;
                let flip = col([1., 0., 0., -1., 0., h]);
                let w = layout.size.width.max(1.0e-3);
                if let Some((sc, off)) = label.shadow {
                    let mut run = super::label::glyph_run(layout, [sc[0], sc[1], sc[2], 255], None);
                    run["glyphs"].as_array_mut().into_iter().flatten().for_each(|g| {
                        if let Some(b) = g["baseline"].as_array().cloned() {
                            g["baseline"] = json!([b[0].as_f64().unwrap_or(0.) + off[0] as f64, b[1].as_f64().unwrap_or(0.) - off[1] as f64]);
                        }
                    });
                    let a = ((sc[3] as u32 * opacity as u32) / 255) as u8;
                    self.put(json!({"parent": id, "rect": [0., 0., w, h.max(1.0e-3)], "paint": run, "opacity": a, "transform": {"local_matrix": flip}}));
                }
                let run = super::label::glyph_run(layout, color, label.outline);
                self.put(json!({"parent": id, "rect": [0., 0., w, h.max(1.0e-3)], "paint": run, "opacity": opacity, "transform": {"local_matrix": flip}}));
            }
            Content::Tiles(layer) => {
                let Some(ts) = layer.tileset.clone() else { return Ok(()) };
                let asset = self.rt.texture(ts.texture)?.asset.clone();
                let (tint, opacity) = self.tint(n)?;
                let s = self.rt.content_scale();
                let (aw, ah) = (ts.image_px[0].max(1) as f32, ts.image_px[1].max(1) as f32);
                for y in 0..layer.rows {
                    for x in 0..layer.cols {
                        let gid = layer.gid(x, y);
                        if gid == 0 {
                            continue;
                        }
                        let Some(r) = layer.tile_rect(gid, s) else { continue };
                        let p = layer.position_at(x, y) + Vec2::new(ts.offset.x, -ts.offset.y);
                        let (tw, th) = (r[2] / s, r[3] / s);
                        let mut m = [1., 0., 0., -1., p.x, p.y + th];
                        if gid & super::tmx::FLIP_D != 0 {
                            m = [0., -1., -1., 0., p.x + tw, p.y + th];
                        }
                        if gid & super::tmx::FLIP_H != 0 {
                            m = [-m[0], m[1], -m[2], m[3], 2. * p.x + tw - m[4], m[5]];
                        }
                        if gid & super::tmx::FLIP_V != 0 {
                            m = [m[0], -m[1], m[2], -m[3], m[4], 2. * p.y + th - m[5]];
                        }
                        let q = Quad { size: crate::math::Size::new(tw, th), uv: [r[0] / aw, r[1] / ah, (r[0] + r[2]) / aw, (r[1] + r[3]) / ah], matrix: m };
                        self.quad(id, &asset, &q, tint, opacity, false);
                    }
                }
            }
            Content::Particles(sys) => {
                let Some(tex) = sys.texture else { return Ok(()) };
                let t = self.rt.texture(tex)?.clone();
                if t.asset.is_empty() {
                    return Ok(());
                }
                let opacity = self.rt.graph.get(n)?.displayed_opacity();
                let position = self.rt.graph.get(n)?.position;
                let world = self.rt.graph.convert_to_world_space(n, Vec2::ZERO)?;
                let uv = match sys.texture_rect {
                    Some(r) => [r[0] / t.pixels[0].max(1) as f32, r[1] / t.pixels[1].max(1) as f32, (r[0] + r[2]) / t.pixels[0].max(1) as f32, (r[1] + r[3]) / t.pixels[1].max(1) as f32],
                    None => [0., 0., 1., 1.],
                };
                for p in &sys.particles {
                    if p.size <= 0. {
                        continue;
                    }
                    let pos = sys.draw_pos(p, world, position);
                    let half = p.size / 2.;
                    let r = -p.rotation.to_radians();
                    let (c, s) = (r.cos(), r.sin());
                    // Leaf (u, v) y-down -> centred (u - h, h - v) -> rotated -> pos.
                    let m = [c, s, s, -c, pos.x - half * c - half * s, pos.y - half * s + half * c];
                    let col4 = p.color.map(|v| (v.clamp(0., 1.) * 255.) as u8);
                    let a = ((col4[3] as u32 * opacity as u32) / 255) as u8;
                    let q = Quad { size: crate::math::Size::new(p.size, p.size), uv, matrix: m };
                    self.quad(id, &t.asset, &q, [col4[0], col4[1], col4[2], 255], a, sys.additive);
                }
            }
            Content::Draw(tris) => {
                let opacity = self.rt.graph.get(n)?.displayed_opacity();
                self.mesh(id, &tris, opacity);
            }
            Content::Clip { .. } => {}
            Content::Progress(p) => {
                if let Some(sp) = p.sprite.filter(|s| self.rt.graph.contains(*s))
                    && let Some((tex, mut q)) = sprite::geometry(self.rt, sp)?
                {
                    let asset = self.rt.texture(tex)?.asset.clone();
                    let (tint, opacity) = self.tint(sp)?;
                    if p.kind == 1 && !sprite_rotated(self.rt, sp) {
                        // Bar: shrink the quad and its texture span along the change rate.
                        let f = (p.percentage / 100.).clamp(0., 1.);
                        let (fx, fy) = (if p.bar_rate.x > 0. { f } else { 1. }, if p.bar_rate.y > 0. { f } else { 1. });
                        let (w, h) = (q.size.width, q.size.height);
                        let (ox, oy) = ((w - w * fx) * p.midpoint.x, (h - h * fy) * (1. - p.midpoint.y));
                        let du = q.uv[2] - q.uv[0];
                        let dv = q.uv[3] - q.uv[1];
                        q.uv = [q.uv[0] + du * ox / w, q.uv[1] + dv * oy / h, q.uv[0] + du * (ox + w * fx) / w, q.uv[1] + dv * (oy + h * fy) / h];
                        q.matrix[4] += q.matrix[0] * ox + q.matrix[2] * oy;
                        q.matrix[5] += q.matrix[1] * ox + q.matrix[3] * oy;
                        q.size = crate::math::Size::new(w * fx, h * fy);
                    } else if p.kind == 0 {
                        // Radial: the sector over the sprite's quad, mapped
                        // through the quad's own placement.
                        let (w, hq) = (q.size.width, q.size.height);
                        let m = q.matrix;
                        let sector = draw::radial_sector(w, hq, p.midpoint, p.percentage / 100., p.reverse);
                        // Sector points are y-up in a w x h box; the quad
                        // matrix takes y-down region coordinates.
                        let tris: Vec<([Vec2; 3], [[f32; 2]; 3])> = sector.iter().map(|t| {
                            let place = |v: Vec2| { let (u, d) = (v.x, hq - v.y); Vec2::new(m[0] * u + m[2] * d + m[4], m[1] * u + m[3] * d + m[5]) };
                            let uv = |v: Vec2| [q.uv[0] + (q.uv[2] - q.uv[0]) * v.x / w, q.uv[1] + (q.uv[3] - q.uv[1]) * (hq - v.y) / hq];
                            ([place(t[0]), place(t[1]), place(t[2])], [uv(t[0]), uv(t[1]), uv(t[2])])
                        }).collect();
                        if let Some((paint, rect, mtx)) = draw::textured_layer(&asset, &tris, tint) {
                            self.put(json!({"parent": id, "rect": rect, "paint": paint, "opacity": opacity, "transform": {"local_matrix": mtx}}));
                        }
                        return Ok(());
                    }
                    self.quad(id, &asset, &q, tint, opacity, false);
                }
            }
            Content::Plain | Content::Menu(_) | Content::MenuItem(_) | Content::Transition(_) | Content::Map => {}
        }
        Ok(())
    }
}

fn sprite_rotated(rt: &Runtime, n: NodeId) -> bool {
    rt.sprite(n).is_ok_and(|s| s.rotated)
}

