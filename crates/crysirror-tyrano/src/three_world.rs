// SPDX-License-Identifier: MPL-2.0
//! The 3D scene per frame: `updateFrame` (mixers, tweens, fades) and the
//! World commands that draw it (entities, lights, camera, environment);
//! picking geometry for `Raycaster`.
use crate::three::{Body, Done3, Obj, Parent, PickNode, Source, Three, V3};
use crate::vm::{Pm, Vm, g};
use crysirror_asset::interchange::three as tj;
use crysirror_scene::raycast::Faces;
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde_json::{Value as J, json};

/// Entity ids of the scene lights.
const AMBIENT_ENTITY: u32 = 1;
const DIRECTIONAL_ENTITY: u32 = 2;
/// Object entities start here.
const FIRST_ENTITY: u32 = 0x100;

/// World commands, GLB uploads and released uploads of one frame.
#[derive(Default)]
pub struct ThreeOut {
    pub world: Vec<J>,
    pub uploads: Vec<(u32, Vec<u8>)>,
    pub releases: Vec<u32>,
}

/// `GridHelper(size, divisions, centre colour, grid colour)` (r132).
pub fn grid_helper(size: f32, divisions: u32, center: [f32; 3], grid: [f32; 3]) -> Body {
    let step = size / divisions as f32;
    let half = size / 2.;
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    for i in 0..=divisions {
        let k = -half + i as f32 * step;
        positions.extend([[-half, 0., k], [half, 0., k], [k, 0., -half], [k, 0., half]]);
        let c = if i == divisions / 2 { center } else { grid };
        colors.extend([[c[0], c[1], c[2], 1.]; 4]);
    }
    Body::Lines { positions, colors }
}

/// `AxesHelper(size)`: x red, y green, z blue, each fading toward its end.
pub fn axes_helper(size: f32) -> Body {
    let positions = vec![[0., 0., 0.], [size, 0., 0.], [0., 0., 0.], [0., size, 0.], [0., 0., 0.], [0., 0., size]];
    let colors = vec![[1., 0., 0., 1.], [1., 0.6, 0., 1.], [0., 1., 0., 1.], [0.6, 1., 0., 1.], [0., 0., 1., 1.], [0., 0.6, 1., 1.]];
    Body::Lines { positions, colors }
}

/// `PointLightHelper(light, 50)`: the edges of a `SphereGeometry(50, 4, 2)`
/// wireframe in the light's colour.
fn point_light_helper(color: [f32; 3]) -> (Vec<[f32; 3]>, Vec<[f32; 4]>) {
    let s = crysirror_asset::shapes::sphere_geometry(50., [4., 2.], [0., 2. * std::f64::consts::PI], [0., std::f64::consts::PI], false);
    let mut positions = Vec::new();
    for t in s.indices.chunks_exact(3) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            positions.push(s.positions[a as usize]);
            positions.push(s.positions[b as usize]);
        }
    }
    let colors = vec![[color[0], color[1], color[2], 1.]; positions.len()];
    (positions, colors)
}

/// `SpotLightHelper`: five rays and a 32-segment rim at z = 1, scaled to
/// the cone (`distance || 1000`, width `length·tan(angle)`).
fn spot_light_helper(color: [f32; 3], distance: f64, angle: f64) -> (Vec<[f32; 3]>, Vec<[f32; 4]>) {
    let len = if distance > 0. { distance } else { 1000. } as f32;
    let w = len * (angle as f32).tan();
    let mut p: Vec<[f32; 3]> = vec![[0., 0., 0.], [0., 0., 1.], [0., 0., 0.], [1., 0., 1.], [0., 0., 0.], [-1., 0., 1.], [0., 0., 0.], [0., 1., 1.], [0., 0., 0.], [0., -1., 1.]];
    for i in 0..32 {
        let (a, b) = (i as f32 / 32. * std::f32::consts::TAU, (i + 1) as f32 / 32. * std::f32::consts::TAU);
        p.push([a.cos(), a.sin(), 1.]);
        p.push([b.cos(), b.sin(), 1.]);
    }
    // The cone points down −z here (`look_rotation` turns −z to the target).
    let positions = p.iter().map(|v| [v[0] * w, v[1] * w, -v[2] * len]).collect::<Vec<_>>();
    let colors = vec![[color[0], color[1], color[2], 1.]; positions.len()];
    (positions, colors)
}

/// The asset placeholder of an upload (the adapter puts the host path).
pub fn upload_ref(id: u32) -> String {
    format!("\u{1}upload:{id}")
}

pub fn material_kind(s: &str) -> tj::Kind {
    match s {
        "normal" => tj::Kind::Normal,
        "lambert" => tj::Kind::Lambert,
        "phong" => tj::Kind::Phong,
        "toon" => tj::Kind::Toon,
        "standard" => tj::Kind::Standard,
        _ => tj::Kind::Basic,
    }
}

/// `side` (front/back/double), else `doubleside=true`.
pub fn side_of(pm: &Pm, with_side: bool) -> Option<tj::Side> {
    if with_side && !g(pm, "side").is_empty() {
        return match g(pm, "side") {
            "front" => Some(tj::Side::Front),
            "back" => Some(tj::Side::Back),
            "double" => Some(tj::Side::Double),
            _ => None,
        };
    }
    (g(pm, "doubleside") == "true").then_some(tj::Side::Double)
}

/// `texture_repeat` "x,y" (`parseInt`).
pub fn parse_repeat(r: &str) -> [f32; 2] {
    let v: Vec<f32> = r.split(',').map(|p| crate::dom::parse_int(p).map_or(f32::NAN, |i| i as f32)).collect();
    [v.first().copied().unwrap_or(f32::NAN), v.get(1).copied().unwrap_or(f32::NAN)]
}

pub fn base64_of(bytes: &[u8]) -> String {
    base64(bytes)
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A PNG `data:` URI of RGBA pixels.
pub fn png_data_uri(width: u32, height: u32, rgba: Vec<u8>) -> String {
    let s = crysirror_image::ImageSurface { width, height, rgba };
    format!("data:image/png;base64,{}", base64(&crysirror_image::encode_png(&s).unwrap_or_default()))
}

/// The block `[3d_model_new]` shows for a JSON model it cannot read: a
/// 100-unit box in a group, its texture a flat #D98D85.
pub fn placeholder_json() -> J {
    let img = png_data_uri(5, 5, [0xd9, 0x8d, 0x85, 0xff].repeat(25));
    json!({
        "metadata": {"version": 4.5, "type": "Object"},
        "geometries": [{"uuid": "g", "type": "BoxGeometry", "width": 100, "height": 100, "depth": 100, "widthSegments": 1, "heightSegments": 1, "depthSegments": 1}],
        "materials": [{"uuid": "m", "type": "MeshBasicMaterial", "color": 16777215, "map": "t", "transparent": true, "alphaTest": 0.5}],
        "textures": [{"uuid": "t", "image": "i", "repeat": [1, 1], "offset": [0, 0], "encoding": 3001}],
        "images": [{"uuid": "i", "url": img}],
        "object": {"uuid": "r", "type": "Group", "name": "root_group", "matrix": [1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1], "children": [
            {"uuid": "b", "type": "Group", "name": "block1", "userData": {"name": "block1"}, "matrix": [1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1], "children": [
                {"uuid": "o", "type": "Mesh", "name": "obj_block1", "userData": {"name": "obj_block1"}, "matrix": [1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1], "geometry": "g", "material": "m"}]}]}
    })
}

/// Raptex `raptex_event`: rename the objects with events
/// (`name + makeHash(10)`) and collect (new name, event).
pub fn raptex_events(o: &mut J, events: &J, out: &mut Vec<(String, J)>, seq: &mut u32) {
    if let Some(name) = o["name"].as_str().map(String::from)
        && let Some(ev) = events.get(&name).filter(|e| e.is_object())
    {
        *seq += 1;
        let new_name = format!("{name}{:010x}", *seq as u64 * 0x9e37_79b9 % 0xff_ffff_ffff);
        o["name"] = json!(new_name);
        if !o["userData"].is_object() {
            o["userData"] = json!({});
        }
        o["userData"]["name"] = json!(new_name);
        o["userData"]["event_name"] = json!(new_name);
        out.push((new_name, ev.clone()));
    }
    if let Some(children) = o.get_mut("children").and_then(J::as_array_mut) {
        for c in children {
            raptex_events(c, events, out, seq);
        }
    }
}

/// Picking lists of a glTF model (rest pose).
pub fn pick_from_model(m: &crysirror_asset::pbr::PbrModel) -> Vec<PickNode> {
    let mut out = Vec::new();
    let mut stack: Vec<(usize, Mat4)> = m.roots.iter().map(|r| (*r, Mat4::IDENTITY)).collect();
    while let Some((i, parent)) = stack.pop() {
        let n = &m.nodes[i];
        let world = parent * Mat4::from_scale_rotation_translation(n.rest.scale, n.rest.rotation, n.rest.translation);
        if let Some(mesh) = n.mesh.and_then(|k| m.meshes.get(k)) {
            for p in mesh {
                let mat = m.materials.get(p.material);
                let faces = match mat {
                    Some(x) if x.double_sided => Faces::Both,
                    Some(x) if x.raster_queue.is_some_and(|q| q.cull_front) => Faces::Back,
                    _ => Faces::Front,
                };
                out.push(PickNode { matrix: world, positions: p.vertices.iter().map(|v| v.position).collect(), indices: p.indices.clone(), faces, uuid: format!("gltf-{i}"), event_name: None, mode: None, parent_visible: true });
            }
        }
        for c in &n.children {
            stack.push((*c, world));
        }
    }
    out
}

/// Picking lists of a built scene (per material group, with its side).
pub fn pick_from_scene(s: &tj::Scene) -> Vec<PickNode> {
    let mut out = Vec::new();
    let mut stack: Vec<(usize, Mat4, bool)> = s.roots.iter().map(|r| (*r, Mat4::IDENTITY, true)).collect();
    while let Some((i, parent, parent_visible)) = stack.pop() {
        let n = &s.nodes[i];
        let world = parent * n.matrix;
        if let Some(mesh) = &n.mesh {
            let groups = if mesh.shape.groups.is_empty() { vec![(0, mesh.shape.indices.len(), 0)] } else { mesh.shape.groups.clone() };
            for (start, count, mi) in groups {
                let Some(Some(m)) = mesh.materials.get(mi) else { continue };
                let faces = match s.materials[*m].side {
                    tj::Side::Front => Faces::Front,
                    tj::Side::Back => Faces::Back,
                    tj::Side::Double => Faces::Both,
                };
                let end = (start + count).min(mesh.shape.indices.len());
                out.push(PickNode {
                    matrix: world,
                    positions: mesh.shape.positions.clone(),
                    indices: mesh.shape.indices[start.min(end)..end].to_vec(),
                    faces,
                    uuid: n.uuid.clone(),
                    event_name: n.user_data["event_name"].as_str().map(String::from),
                    mode: n.user_data["mode"].as_str().map(String::from),
                    parent_visible,
                });
            }
        }
        for c in &n.children {
            stack.push((*c, world, n.visible));
        }
    }
    out
}

/// Picking lists of a glTF model posed by a clip (skinned on the CPU).
pub fn posed_pick(m: &crysirror_asset::pbr::PbrModel, clip: &str, time: f32, weight: f32) -> Vec<PickNode> {
    let Some(c) = m.animations.iter().find(|c| c.name == clip) else { return pick_from_model(m) };
    let local = crysirror_asset::anim::local_pose(m, &[(c, time, weight)]);
    let global = crysirror_asset::anim::global_pose(m, &local);
    let mut out = Vec::new();
    for (i, n) in m.nodes.iter().enumerate() {
        let Some(mesh) = n.mesh.and_then(|k| m.meshes.get(k)) else { continue };
        let palette = n.skin.map(|s| crysirror_asset::anim::palette(m, s, i, &global));
        for p in mesh {
            let positions: Vec<[f32; 3]> = match (&palette, &p.skin_attrs) {
                (Some(pal), Some(attrs)) => p
                    .vertices
                    .iter()
                    .zip(attrs)
                    .map(|(v, (j, w))| {
                        let pos = Vec3::from_array(v.position);
                        let mut acc = Vec3::ZERO;
                        for k in 0..4 {
                            if w[k] > 0. && let Some(mm) = pal.get(j[k] as usize) {
                                acc += mm.transform_point3(pos) * w[k];
                            }
                        }
                        acc.to_array()
                    })
                    .collect(),
                _ => p.vertices.iter().map(|v| v.position).collect(),
            };
            let faces = match m.materials.get(p.material) {
                Some(x) if x.double_sided => Faces::Both,
                Some(x) if x.raster_queue.is_some_and(|q| q.cull_front) => Faces::Back,
                _ => Faces::Front,
            };
            out.push(PickNode { matrix: global[i], positions, indices: p.indices.clone(), faces, uuid: format!("gltf-{i}"), event_name: None, mode: None, parent_visible: true });
        }
    }
    out
}

/// `Box3.setFromObject`: geometry boxes through their matrices.
pub fn pick_bounds(p: &[PickNode]) -> (Vec3, Vec3) {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for n in p {
        if n.positions.is_empty() {
            continue;
        }
        let (mut a, mut b) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for v in &n.positions {
            a = a.min(Vec3::from_array(*v));
            b = b.max(Vec3::from_array(*v));
        }
        for k in 0..8 {
            let c = Vec3::new(if k & 1 == 0 { a.x } else { b.x }, if k & 2 == 0 { a.y } else { b.y }, if k & 4 == 0 { a.z } else { b.z });
            let w = n.matrix.transform_point3(c);
            lo = lo.min(w);
            hi = hi.max(w);
        }
    }
    if lo.x > hi.x { (Vec3::ZERO, Vec3::ZERO) } else { (lo, hi) }
}

/// World transform JSON of a matrix (None when it cannot be drawn).
fn transform_json(m: Mat4) -> Option<J> {
    let (s, r, t) = m.to_scale_rotation_translation();
    if !(s.is_finite() && r.is_finite() && t.is_finite()) || s.abs().min_element() < 1e-6 || t.abs().max_element() > 1e6 || s.abs().max_element() > 1e6 {
        return None;
    }
    let (x, y, z) = r.to_euler(EulerRot::XYZ);
    Some(json!({"translation": t.to_array(), "rotation_degrees": [x.to_degrees(), y.to_degrees(), z.to_degrees()], "scale": s.to_array()}))
}

impl Vm {
    /// `updateFrame` and the model tweens/fades, every host frame.
    pub fn three_step(&mut self, dt: u64) -> anyhow::Result<()> {
        if self.three.objs.is_empty() {
            return Ok(());
        }
        let now = self.now;
        let mut done = Vec::new();
        let seconds = dt as f64 / 1000.;
        let loaded = self.three.stat.is_load;
        for o in self.three.objs.values_mut() {
            // `ThreeModel.update` skips invisible models; the loop runs
            // only while the scene is loaded.
            if loaded
                && o.visible
                && let Some(m) = &mut o.mixer
            {
                m.time += seconds;
                if m.weight < 1. {
                    m.weight = (m.weight + m.fade * seconds).min(1.);
                }
            }
            let mut keep = Vec::new();
            for mut t in std::mem::take(&mut o.tweens) {
                let mut elapsed = now.saturating_sub(t.start) as f64;
                let mut finished = false;
                loop {
                    if t.duration > 0. && elapsed < t.duration {
                        break;
                    }
                    if t.passes != u32::MAX {
                        t.passes = t.passes.saturating_sub(1);
                    }
                    if t.passes == 0 {
                        finished = true;
                        break;
                    }
                    if t.alternate {
                        t.reversed = !t.reversed;
                    }
                    if t.duration <= 0. {
                        finished = true;
                        break;
                    }
                    elapsed -= t.duration;
                    t.start += t.duration as u64;
                }
                let p = if finished { 1. } else { (elapsed / t.duration).clamp(0., 1.) };
                let q = if t.reversed && !finished { 1. - p } else if t.reversed { 0. } else { p };
                let e = t.easing.at(q as f32) as f64;
                let v: V3 = std::array::from_fn(|i| {
                    let x = t.from[i] + e * (t.to[i] - t.from[i]);
                    if t.round { (x * 1000.).round() / 1000. } else { x }
                });
                o.set(t.prop, v);
                if finished {
                    done.extend(t.done.clone());
                } else {
                    keep.push(t);
                }
            }
            o.tweens = keep;
            if let Some(f) = &o.fade {
                let p = if f.duration <= 0. { 1. } else { (now.saturating_sub(f.start) as f64 / f.duration).min(1.) };
                o.opacity = f.from + (f.to - f.from) * f.easing.at(p as f32) as f64;
                if p >= 1. {
                    let f = o.fade.take().unwrap();
                    o.visible = f.to > 0.;
                    done.extend(f.done);
                }
            }
        }
        for d in done {
            self.three_done(d);
        }
        if loaded {
            self.three_input_step(dt)?;
        }
        Ok(())
    }

    pub fn three_done(&mut self, d: Done3) {
        match d {
            Done3::Next => self.next(),
            Done3::Count(c) => {
                let Some(e) = self.three.counters.get_mut(&c) else { return };
                e.0 = e.0.saturating_sub(1);
                if e.0 == 0 {
                    let (_, then) = self.three.counters.remove(&c).unwrap();
                    for t in then {
                        self.three_done(t);
                    }
                }
            }
            Done3::SceneRemove(name) => {
                if let Some(o) = self.three.objs.get_mut(&name)
                    && o.parent == Parent::Scene
                {
                    o.parent = Parent::None;
                }
            }
            // A string callback is not a function: nothing runs.
            Done3::Callback(_) => {}
        }
    }

    /// The camera's world rotation and position.
    pub fn camera_pose(&self) -> Option<(Vec3, Quat)> {
        self.three.camera()?;
        let m = self.three.world_matrix("camera");
        let (_, r, t) = m.to_scale_rotation_translation();
        Some((t, r))
    }

    /// The World commands of this frame.
    pub fn three_frame(&mut self) -> ThreeOut {
        let mut out = ThreeOut::default();
        let t = &mut self.three;
        let live = t.stat.is_load && t.canvas.is_some_and(|c| self.dom.alive(c));
        if !live {
            for (_, s) in std::mem::take(&mut t.sent) {
                out.world.push(json!({"op": "despawn", "id": s.entity}));
            }
            for (_, (id, _)) in std::mem::take(&mut t.built) {
                out.releases.push(id);
            }
            if t.env_sent {
                t.env_sent = false;
                out.world.push(json!({"op": "despawn", "id": AMBIENT_ENTITY}));
                out.world.push(json!({"op": "despawn", "id": DIRECTIONAL_ENTITY}));
            }
            return out;
        }
        // `fps_rate`: draw one frame in rate + 1.
        if t.frame_skip > 0 {
            t.frames += 1;
            if t.frames <= t.frame_skip {
                return out;
            }
            t.frames = 0;
        }
        let v6 = self.profile.at_least(6, 0);
        let v520 = self.profile.at_least(5, 20);
        self.stats_frame();
        let t = &mut self.three;
        if t.env_dirty || !t.env_sent {
            t.env_dirty = false;
            out.world.extend(self.environment(v6, v520));
            self.three.env_sent = true;
        }
        let t = &mut self.three;
        if let Some((eye, rot)) = {
            let m = t.world_matrix("camera");
            let (_, r, p) = m.to_scale_rotation_translation();
            t.camera().map(|_| (p, r))
        } {
            let fwd = rot * Vec3::NEG_Z;
            let up = rot * Vec3::Y;
            let [near, far] = t.near_far;
            let mut cam = json!({"op": "set_camera", "camera": {"eye": eye.to_array(), "target": (eye + fwd * 10.).to_array(), "up": up.to_array(), "fov_y_degrees": 45., "near": near.clamp(1e-3, 1e5), "far": far.clamp(near.clamp(1e-3, 1e5) + 1., 1e6)}});
            if let Some(o) = t.ortho {
                cam["camera"]["orthographic"] = json!(o);
            }
            let s = cam.to_string();
            if eye.is_finite() && fwd.is_finite() && t.camera_sent != s {
                t.camera_sent = s;
                out.world.push(cam);
            }
        }
        let camera_rot = self.camera_pose().map_or(Quat::IDENTITY, |c| c.1);
        let keys: Vec<String> = self.three.objs.keys().cloned().collect();
        let mut seen = std::collections::BTreeSet::new();
        for k in keys {
            let t = &self.three;
            let o = &t.objs[&k];
            let attached = t.attached(&k);
            if !attached {
                continue;
            }
            let drawn = t.shown(&k);
            let world = t.world_matrix(&k);
            match &o.body {
                Body::Mesh(a) | Body::Sprite(a) => {
                    let sprite = matches!(o.body, Body::Sprite(_));
                    let asset = match &a.source {
                        Source::File(p) => p.clone(),
                        Source::Built(s) => {
                            let ident = std::sync::Arc::as_ptr(s) as usize;
                            let cur = self.three.built.get(&k).copied();
                            let id = match cur {
                                Some((id, i)) if i == ident => id,
                                _ => {
                                    let doc = if s.srgb_output == v6 {
                                        s.to_document("CrySirror TyranoScript 3D")
                                    } else {
                                        let mut scene = (**s).clone();
                                        scene.srgb_output = v6;
                                        scene.to_document("CrySirror TyranoScript 3D")
                                    }
                                    .and_then(|d| d.to_glb());
                                    let glb = match doc {
                                        Ok(b) => b,
                                        Err(e) => {
                                            self.three_report(format!("3D model {k}: {e:#}"));
                                            continue;
                                        }
                                    };
                                    let id = self.three.id();
                                    if let Some((old, _)) = self.three.built.insert(k.clone(), (id, ident)) {
                                        out.releases.push(old);
                                    }
                                    out.uploads.push((id, glb));
                                    id
                                }
                            };
                            crate::three_world::upload_ref(id)
                        }
                    };
                    let t = &self.three;
                    let o = &t.objs[&k];
                    let matrix = if sprite {
                        let (s, _, p) = world.to_scale_rotation_translation();
                        Mat4::from_scale_rotation_translation(Vec3::new(s.x, s.y, 1.), camera_rot, p)
                    } else {
                        world
                    };
                    let transform = transform_json(matrix);
                    let mut anim = json!({"opacity": o.opacity.clamp(0., 1.), "tone_mapped": o.tone_mapped});
                    if let Some(m) = &o.mixer {
                        anim["layers"] = json!([{"clip": m.clip, "time": m.time, "speed": 0., "weight": m.weight.clamp(0., 1.), "target_weight": m.weight.clamp(0., 1.), "looping": true}]);
                    }
                    if !o.opacity.is_finite() {
                        anim["opacity"] = json!(0.);
                    }
                    let visible = drawn && transform.is_some() && o.opacity.is_finite() && o.opacity > 0.;
                    // `[3d_video_play]`: a material over the playing video.
                    let material = o.video.and_then(|id| t.videos.get(&id)).and_then(|v| v.1.clone()).map(|surface| {
                        let mut m = tj::Material::new(t.material_type.filter(|_| v6).unwrap_or(tj::Kind::Basic));
                        m.alpha_test = 0.5;
                        m.transparent = true;
                        m.map = Some(tj::Texture::new(0));
                        let mut e = m.to_engine_for(v6);
                        // Without an encoding three.js samples the video linearly (5.20).
                        e.base_color_linear = !v6;
                        let mut j = serde_json::to_value(&e).unwrap_or(J::Null);
                        j["base_color_texture"] = json!(surface);
                        j
                    });
                    let mat_s = material.as_ref().map(|m| m.to_string()).unwrap_or_default();
                    let entity_key = k.clone();
                    seen.insert(entity_key.clone());
                    let prev = self.three.sent.get(&entity_key).cloned();
                    let respawn = prev.as_ref().is_none_or(|p| p.asset != asset);
                    let entity = match &prev {
                        Some(p) if !respawn => p.entity,
                        _ => {
                            if let Some(p) = &prev {
                                out.world.push(json!({"op": "despawn", "id": p.entity}));
                            }
                            FIRST_ENTITY + self.three.id()
                        }
                    };
                    let tj_s = transform.as_ref().map(|t| t.to_string()).unwrap_or_default();
                    let an_s = anim.to_string();
                    let mut sent = prev.filter(|_| !respawn).unwrap_or_default();
                    if respawn {
                        let mut e = json!({"id": entity, "name": k.replace('\u{1}', ""), "geometry": {"kind": "scene", "asset": asset}, "visible": visible, "animation": anim});
                        if let Some(t) = &transform {
                            e["transform"] = t.clone();
                        }
                        out.world.push(json!({"op": "spawn", "entity": e}));
                        sent = crate::three::Sent { entity, asset: asset.clone(), transform: tj_s.clone(), animation: an_s.clone(), visible, light: String::new(), material: String::new() };
                    }
                    if sent.material != mat_s {
                        out.world.push(json!({"op": "set_material", "id": entity, "material": material}));
                        sent.material = mat_s;
                    }
                    if !respawn {
                        if transform.is_some() && sent.transform != tj_s {
                            out.world.push(json!({"op": "set_transform", "id": entity, "transform": transform.unwrap()}));
                            sent.transform = tj_s;
                        }
                        if sent.animation != an_s {
                            out.world.push(json!({"op": "set_animation", "id": entity, "animation": anim}));
                            sent.animation = an_s;
                        }
                        if sent.visible != visible {
                            out.world.push(json!({"op": "set_visible", "id": entity, "visible": visible}));
                            sent.visible = visible;
                        }
                    }
                    self.three.sent.insert(entity_key, sent);
                }
                Body::Point { .. } | Body::Spot { .. } => {
                    // `scene.add(helper)`: the light's helper follows it.
                    let helper = match &self.three.objs[&k].body {
                        Body::Point { color, helper: true, .. } => Some((point_light_helper(*color), None)),
                        Body::Spot { color, distance, angle, target, helper: true, .. } => Some((spot_light_helper(*color, *distance, *angle), Some(target.clone()))),
                        _ => None,
                    };
                    if let Some(((positions, colors), target)) = helper {
                        let (_, _, p) = world.to_scale_rotation_translation();
                        let rot = match target {
                            Some(t) => {
                                let to = if self.three.objs.contains_key(&t) { self.three.world_matrix(&t).w_axis.truncate() } else { Vec3::ZERO };
                                crate::three::look_rotation(p, to, Vec3::Y)
                            }
                            None => Quat::IDENTITY,
                        };
                        let key = format!("{k}\u{1}helper");
                        seen.insert(key.clone());
                        let lines = json!({"kind": "lines", "positions": positions, "colors": colors});
                        out.world.extend(self.three.line_entity(&key, lines, transform_json(Mat4::from_rotation_translation(rot, p)), true));
                    }
                    let light = self.light_json(&k, world);
                    let t = &mut self.three;
                    seen.insert(k.clone());
                    let (s, _, p) = world.to_scale_rotation_translation();
                    let _ = s;
                    let rot = match &t.objs[&k].body {
                        Body::Spot { target, .. } => {
                            let to = if t.objs.contains_key(target) { t.world_matrix(target).w_axis.truncate() } else { Vec3::ZERO };
                            crate::three::look_rotation(p, to, Vec3::Y)
                        }
                        _ => Quat::IDENTITY,
                    };
                    let transform = transform_json(Mat4::from_rotation_translation(rot, p));
                    let light = if drawn { light } else { J::Null };
                    let ls = light.to_string();
                    let ts = transform.as_ref().map(|t| t.to_string()).unwrap_or_default();
                    let prev = t.sent.get(&k).cloned();
                    let entity = prev.as_ref().map_or_else(|| FIRST_ENTITY + t.id(), |p| p.entity);
                    let mut sent = prev.clone().unwrap_or_default();
                    if prev.is_none() {
                        let mut e = json!({"id": entity, "name": k, "light": light});
                        if let Some(tr) = &transform {
                            e["transform"] = tr.clone();
                        }
                        out.world.push(json!({"op": "spawn", "entity": e}));
                        sent = crate::three::Sent { entity, asset: String::new(), transform: ts, animation: String::new(), visible: true, light: ls, material: String::new() };
                    } else {
                        if transform.is_some() && sent.transform != ts {
                            out.world.push(json!({"op": "set_transform", "id": entity, "transform": transform.unwrap()}));
                            sent.transform = ts;
                        }
                        if sent.light != ls {
                            out.world.push(json!({"op": "set_light", "id": entity, "light": light}));
                            sent.light = ls;
                        }
                    }
                    t.sent.insert(k, sent);
                }
                Body::Lines { positions, colors } => {
                    let lines = json!({"kind": "lines", "positions": positions, "colors": colors});
                    let transform = transform_json(world);
                    let visible = drawn && transform.is_some();
                    let key = k.clone();
                    seen.insert(key.clone());
                    out.world.extend(self.three.line_entity(&key, lines, transform, visible));
                }
                Body::Camera | Body::Group => {}
            }
        }
        if let Some((positions, colors)) = self.gizmo_lines().filter(|l| !l.0.is_empty()) {
            let key = "\u{1}gizmo".to_string();
            seen.insert(key.clone());
            let lines = json!({"kind": "lines", "positions": positions, "colors": colors, "overlay": true});
            out.world.extend(self.three.line_entity(&key, lines, Some(json!({})), true));
        }
        let gone: Vec<String> = self.three.sent.keys().filter(|k| !seen.contains(*k)).cloned().collect();
        for k in gone {
            let s = self.three.sent.remove(&k).unwrap();
            out.world.push(json!({"op": "despawn", "id": s.entity}));
            if let Some((id, _)) = self.three.built.remove(&k) {
                out.releases.push(id);
            }
        }
        // Built scenes of objects that are gone.
        let stale: Vec<String> = self.three.built.keys().filter(|k| !self.three.objs.contains_key(*k)).cloned().collect();
        for k in stale {
            out.releases.push(self.three.built.remove(&k).unwrap().0);
        }
        out
    }

    /// A light entity's spec (three.js legacy units: illuminance π·I).
    fn light_json(&self, key: &str, _world: Mat4) -> J {
        let pi = std::f64::consts::PI;
        match &self.three.objs[key].body {
            Body::Point { color, power, distance, decay, .. } => {
                let range = if *distance > 0. { *distance } else { 1e5 };
                json!({"shape": {"kind": "point"}, "color": color, "intensity": pi * power, "falloff": {"kind": "linear", "exponent": decay}, "range": range.clamp(0.01, 1e5)})
            }
            Body::Spot { color, power, distance, angle, penumbra, decay, .. } => {
                let range = if *distance > 0. { *distance } else { 1e5 };
                let outer = angle.to_degrees().min(89.);
                json!({"shape": {"kind": "spot", "inner_degrees": (outer * (1. - penumbra.clamp(0., 1.))).max(0.), "outer_degrees": outer}, "color": color, "intensity": pi * power, "falloff": {"kind": "linear", "exponent": decay}, "range": range.clamp(0.01, 1e5)})
            }
            _ => J::Null,
        }
    }

    /// `set_environment` and the scene lights.
    fn environment(&mut self, v6: bool, v520: bool) -> Vec<J> {
        let t = &self.three;
        let (tonemap, exposure) = match &t.tonemap {
            None => ("none", 0.),
            Some((name, e)) => {
                let stops = if e.is_finite() && *e > 0. { e.log2() } else { 0. };
                match name.as_str() {
                    "No" => ("none", 0.),
                    "Linear" => ("none", stops),
                    "Reinhard" => ("reinhard", stops),
                    "Cineon" => ("cineon", stops),
                    "ACESFilmic" => ("aces_fitted", stops),
                    _ => ("unknown", 0.),
                }
            }
        };
        let fog = t.fog.map(|(c, near, far)| json!({"color": c, "model": "smoothstep", "start_distance": if near.is_finite() { near.clamp(0., 1e6) } else { 0. }, "end_distance": if far.is_finite() { far.clamp(-1e6, 1e6) } else { 0. }, "max_opacity": 1., "density": 0., "sun_scattering": 0.}));
        let env = json!({
            "show_sky": false,
            "intensity": 0.,
            "sun": null,
            "tonemap": if tonemap == "unknown" { "none" } else { tonemap },
            "exposure": exposure,
            "output_transfer": if v6 { "srgb" } else { "none" },
            "bloom": 0.,
            "ambient_occlusion": 0.,
            "temporal_aa": false,
            "fog": fog,
        });
        let pi = std::f64::consts::PI;
        let ambient = if t.ambient.is_finite() { t.ambient.max(0.) } else { 0. };
        let mut out = vec![json!({"op": "set_environment", "environment": env})];
        let amb = json!({"shape": {"kind": "ambient"}, "color": [1., 1., 1.], "intensity": pi * ambient, "range": 1e5});
        let dir = t.directional.map(|(i, p)| {
            let d = Vec3::new(-p[0] as f32, -p[1] as f32, -p[2] as f32).normalize();
            let rot = Quat::from_rotation_arc(Vec3::NEG_Z, d);
            (json!({"shape": {"kind": "directional"}, "color": [1., 1., 1.], "intensity": pi * i.max(0.), "range": 1e5}), rot)
        });
        if !t.env_sent {
            out.push(json!({"op": "spawn", "entity": {"id": AMBIENT_ENTITY, "name": "three_ambient", "light": amb}}));
            let (light, rot) = dir.clone().unwrap_or((J::Null, Quat::IDENTITY));
            let (x, y, z) = rot.to_euler(EulerRot::XYZ);
            out.push(json!({"op": "spawn", "entity": {"id": DIRECTIONAL_ENTITY, "name": "three_directional", "light": light, "transform": {"rotation_degrees": [x.to_degrees(), y.to_degrees(), z.to_degrees()]}}}));
        } else {
            out.push(json!({"op": "set_light", "id": AMBIENT_ENTITY, "light": amb}));
            out.push(json!({"op": "set_light", "id": DIRECTIONAL_ENTITY, "light": dir.map_or(J::Null, |d| d.0)}));
        }
        let _ = v520;
        if tonemap == "unknown" {
            let name = t.tonemap.as_ref().map(|t| t.0.clone()).unwrap_or_default();
            self.three_report(format!("[3d_scene tonemap={name}] is not a three.js tone mapping this port knows (drawn without)"));
        }
        out
    }

    /// World-space ray of a canvas point (`Raycaster.setFromCamera`).
    pub fn camera_ray(&self, ndc: [f32; 2]) -> Option<(Vec3, Vec3)> {
        let (eye, rot) = self.camera_pose()?;
        if let Some([l, r, t, b]) = self.three.ortho {
            // Orthographic: from the near plane along the view axis.
            let x = l + (ndc[0] as f64 + 1.) / 2. * (r - l);
            let y = b + (ndc[1] as f64 + 1.) / 2. * (t - b);
            let near = self.three.near_far[0] as f32;
            let origin = eye + rot * Vec3::new(x as f32, y as f32, -near);
            return Some((origin, rot * Vec3::NEG_Z));
        }
        let [w, h] = self.size;
        let aspect = w / h;
        let tan = (45f32.to_radians() / 2.).tan();
        let dir = rot * Vec3::new(ndc[0] * tan * aspect, ndc[1] * tan, -1.).normalize();
        Some((eye, dir))
    }

    /// Every hit of a ray on the scene graph, nearest first: (distance,
    /// object key, picking node).
    pub fn three_intersect(&self, origin: Vec3, dir: Vec3, far: f32, only: Option<&[String]>) -> Vec<(f32, String, PickNode)> {
        let t = &self.three;
        let mut hits = Vec::new();
        for (k, o) in &t.objs {
            if let Some(list) = only {
                // `intersectObjects(group, true)`: listed objects and
                // their descendants.
                let mut cur = Some(k.clone());
                let mut inside = false;
                while let Some(c) = cur {
                    if list.contains(&c) {
                        inside = true;
                        break;
                    }
                    cur = match &t.objs.get(&c).map(|o| &o.parent) {
                        Some(Parent::Obj(p)) => Some(p.clone()),
                        _ => None,
                    };
                }
                if !inside {
                    continue;
                }
            } else if !t.attached(k) {
                continue;
            }
            let Some(a) = o.asset() else { continue };
            let world = t.world_matrix(k);
            let world = if matches!(o.body, Body::Sprite(_)) {
                let (s, _, p) = world.to_scale_rotation_translation();
                let rot = self.camera_pose().map_or(Quat::IDENTITY, |c| c.1);
                Mat4::from_scale_rotation_translation(Vec3::new(s.x, s.y, 1.), rot, p)
            } else {
                world
            };
            // A playing glTF model is picked in its current pose.
            let posed = match (&a.model, &o.mixer) {
                (Some(m), Some(mx)) => Some(posed_pick(m, &mx.clip, mx.time as f32, mx.weight as f32)),
                _ => None,
            };
            for n in posed.as_deref().unwrap_or(a.pick.as_slice()) {
                let faces = if matches!(o.body, Body::Sprite(_)) { Faces::Both } else { n.faces };
                for h in crysirror_scene::raycast::triangles(origin, dir, &n.positions, &n.indices, world * n.matrix, faces, 0., far) {
                    hits.push((h.distance, k.clone(), n.clone()));
                }
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        hits
    }

    /// `userData.name` of an object's nodes.
    pub fn user_name(&self, key: &str) -> String {
        self.three.objs.get(key).map_or_else(String::new, |o: &Obj| o.user_name.clone())
    }
}

impl Three {
    /// Spawn or update a line entity.
    pub fn line_entity(&mut self, key: &str, lines: J, transform: Option<J>, visible: bool) -> Vec<J> {
        let mut out = Vec::new();
        let ls = lines.to_string();
        let ts = transform.as_ref().map(|t| t.to_string()).unwrap_or_default();
        let prev = self.sent.get(key).cloned();
        if prev.as_ref().is_none_or(|p| p.asset != ls) {
            if let Some(p) = &prev {
                out.push(json!({"op": "despawn", "id": p.entity}));
            }
            let entity = FIRST_ENTITY + self.id();
            let mut e = json!({"id": entity, "name": key.replace('\u{1}', ""), "geometry": lines, "visible": visible});
            if let Some(t) = transform {
                e["transform"] = t;
            }
            out.push(json!({"op": "spawn", "entity": e}));
            self.sent.insert(key.to_string(), crate::three::Sent { entity, asset: ls, transform: ts, visible, ..Default::default() });
            return out;
        }
        let mut s = prev.unwrap();
        if transform.is_some() && s.transform != ts {
            out.push(json!({"op": "set_transform", "id": s.entity, "transform": transform.unwrap()}));
            s.transform = ts;
        }
        if s.visible != visible {
            out.push(json!({"op": "set_visible", "id": s.entity, "visible": visible}));
            s.visible = visible;
        }
        self.sent.insert(key.to_string(), s);
        out
    }

    /// Despawn everything (a restarted game page).
    pub fn reset_out(&mut self) -> ThreeOut {
        let mut out = ThreeOut::default();
        for (_, s) in std::mem::take(&mut self.sent) {
            out.world.push(json!({"op": "despawn", "id": s.entity}));
        }
        for (_, (id, _)) in std::mem::take(&mut self.built) {
            out.releases.push(id);
        }
        out
    }
}
