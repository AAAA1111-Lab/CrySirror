// SPDX-License-Identifier: MPL-2.0
//! `kag.tag_three.js` and `ThreeModel` (5.00 and later): the 3D scene of
//! `[3d_init]` drawn through the engine's World.
//!
//! The VM keeps the three.js scene graph (objects, parents, Euler
//! transforms, `ThreeModel.visible`, material opacity) and sends the World
//! world-space entities: glTF files as they are, primitives, OBJ/MTL and
//! three.js JSON models as GLB built by the shared `interchange::three`
//! importer. The `three_canvas` element is painted as a `world_view` layer
//! inside its game layer, so layers beneath show through it as through the
//! transparent WebGL canvas.
//!
//! Release differences (three.js r117 in 5.00–5.15, r132 from 5.20):
//! * 5.00–5.15: ambient 1 and a directional light 1 from above, primitives
//!   are `MeshStandardMaterial`, objects join the scene in `[3d_show]`,
//!   fades and `[3d_anim]` use jQuery easing per axis.
//! * 5.20: ambient light only, primitives are `MeshBasicMaterial`,
//!   `[3d_show]` fades in over 500 ms by default.
//! * 6.00: ambient and a directional light from (20, 100, 20),
//!   `material_type`, a `root_group`, sRGB output, glTF models scaled to a
//!   5-unit diagonal, anime.js `[3d_anim]` with loops and directions.
//! Without colour management (≤ 5.20) shaded values are written unencoded.
use crate::dom::{Id, Kind, Position};
use crate::three_world::{material_kind, parse_repeat, pick_bounds, pick_from_model, pick_from_scene, placeholder_json, raptex_events, side_of};
use crate::vm::{Pm, Vm, g};
use anyhow::Result;
use crysirror_asset::interchange::three as tj;
use crysirror_asset::shapes;
use glam::{Mat4, Quat, Vec3};
use serde_json::Value as J;
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::sync::Arc;

/// The `src` of the `three_canvas` element (painted as the World).
pub const CANVAS_SRC: &str = "three:canvas";

/// Tags of `kag.tag_three.js`.
pub fn owns(name: &str) -> bool {
    name.starts_with("3d_") || name.starts_with("obj_model_") || name.starts_with("fps_control_")
}

pub type V3 = [f64; 3];

/// `pm.next == "true"`; tags of releases without a `next` parameter
/// always continue.
pub fn next_of(pm: &Pm) -> bool {
    pm.get("next").is_none_or(|v| v == "true")
}

/// `$.three_pos`: "x,y,z" or one value for all three (`parseFloat`).
pub fn three_pos(s: &str) -> V3 {
    let f = |p: &str| crate::dom::parse_float(p.trim()).unwrap_or(f64::NAN);
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() == 1 {
        let v = f(parts[0]);
        [v, v, v]
    } else {
        [f(parts[0]), parts.get(1).map_or(f64::NAN, |p| f(p)), parts.get(2).map_or(f64::NAN, |p| f(p))]
    }
}

/// A `$.convertColor`ed colour as `THREE.Color` reads it (hex, CSS).
pub fn css_color3(s: &str) -> Option<[f32; 3]> {
    three_color(s).or_else(|| crate::dom::parse_color(s.trim()).map(|c| [c[0] as f32 / 255., c[1] as f32 / 255., c[2] as f32 / 255.]))
}

/// `parseInt(hex)` of a three.js colour (`0xRRGGBB`, decimal).
pub fn three_color(s: &str) -> Option<[f32; 3]> {
    let s = s.trim().to_lowercase();
    let v = if let Some(h) = s.strip_prefix("0x") {
        u32::from_str_radix(h.get(..h.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(h.len()))?, 16).ok()?
    } else if let Some(h) = s.strip_prefix('#') {
        u32::from_str_radix(h, 16).ok()?
    } else {
        s.get(..s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len()))?.parse().ok()?
    };
    Some([((v >> 16) & 255) as f32 / 255., ((v >> 8) & 255) as f32 / 255., (v & 255) as f32 / 255.])
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Gyro {
    pub pm: Pm,
    pub x: f64,
    pub y: f64,
    pub enable: i32,
    pub mode: u8,
    /// Camera rotation/position when the gyro started (mouse mode).
    pub base: [f64; 4],
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Fps {
    pub active: bool,
    pub movement_speed: f64,
    pub move_forward: bool,
    pub move_backward: bool,
    pub rotate_left: bool,
    pub rotate_right: bool,
    pub move_up: bool,
    pub move_down: bool,
    pub memory_pos: V3,
    pub ground: String,
    pub is_fps_studio: bool,
    pub camera_pos_y: f64,
    pub stop_eye_move: bool,
    pub enable_move_updown: bool,
    pub move_trans_control: bool,
    /// `[3d_fps_control]` attached the key handlers.
    pub keys: bool,
}

impl Default for Fps {
    fn default() -> Self {
        Fps {
            active: false,
            movement_speed: 300.,
            move_forward: false,
            move_backward: false,
            rotate_left: false,
            rotate_right: false,
            move_up: false,
            move_down: false,
            memory_pos: [0.; 3],
            ground: String::new(),
            is_fps_studio: false,
            camera_pos_y: 40.,
            stop_eye_move: false,
            enable_move_updown: true,
            move_trans_control: false,
            keys: false,
        }
    }
}

/// `tmp.three.stat`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Stat3 {
    pub is_load: bool,
    pub canvas_show: bool,
    pub start_event: bool,
    pub scene_pm: Pm,
    pub init_pm: Pm,
    pub gyro: Gyro,
    pub fps: Fps,
}

impl Default for Stat3 {
    fn default() -> Self {
        Stat3 { is_load: false, canvas_show: false, start_event: true, scene_pm: Pm::new(), init_pm: Pm::new(), gyro: Gyro { enable: -1, ..Default::default() }, fps: Fps::default() }
    }
}

/// Where an object hangs in the scene graph.
#[derive(Clone, Debug, PartialEq)]
pub enum Parent {
    None,
    Scene,
    Root,
    Obj(String),
}

/// A picking triangle list in the object's own space.
#[derive(Clone, Debug)]
pub struct PickNode {
    pub matrix: Mat4,
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub faces: crysirror_scene::raycast::Faces,
    pub uuid: String,
    pub event_name: Option<String>,
    pub mode: Option<String>,
    pub parent_visible: bool,
}

/// Geometry the World draws for an object.
#[derive(Clone, Debug)]
pub enum Source {
    /// A glTF/GLB file of the game (client asset path).
    File(String),
    /// A scene built here, uploaded as GLB.
    Built(Arc<tj::Scene>),
}

#[derive(Clone, Debug)]
pub struct Asset {
    pub source: Source,
    pub pick: Arc<Vec<PickNode>>,
    pub clips: Vec<String>,
    /// A glTF file's geometry, skins and clips (picking in the current pose).
    pub model: Option<Arc<crysirror_asset::pbr::PbrModel>>,
}

#[derive(Clone, Debug)]
pub enum Body {
    Camera,
    Group,
    Mesh(Asset),
    /// A `THREE.Sprite`: a unit quad facing the camera.
    Sprite(Asset),
    Point { color: [f32; 3], power: f64, distance: f64, decay: f64, helper: bool },
    Spot { color: [f32; 3], power: f64, distance: f64, angle: f64, penumbra: f64, decay: f64, target: String, helper: bool },
    /// WebGL line segments (`GridHelper`, `AxesHelper`): positions and
    /// linear colours, pairs.
    Lines { positions: Vec<[f32; 3]>, colors: Vec<[f32; 4]> },
}

/// `ThreeModel.mixer`: the playing clip (seconds) and its fade-in.
#[derive(Clone, Debug)]
pub struct Mixer {
    pub clip: String,
    pub time: f64,
    pub weight: f64,
    pub fade: f64,
}

/// A `ThreeModel.toAnim` tween of one property set.
#[derive(Clone, Debug)]
pub struct Tween3 {
    /// 0 position, 1 rotation, 2 scale.
    pub prop: usize,
    pub from: V3,
    pub to: V3,
    pub start: u64,
    pub duration: f64,
    pub easing: crate::css::Timing,
    /// Passes left (anime `remaining`; `u32::MAX` for `loop: true`).
    pub passes: u32,
    pub reversed: bool,
    pub alternate: bool,
    /// anime.js rounds to 1/1000; jQuery steps do not.
    pub round: bool,
    pub done: Vec<Done3>,
}

#[derive(Clone, Debug)]
pub struct Fade3 {
    pub from: f64,
    pub to: f64,
    pub start: u64,
    pub duration: f64,
    pub easing: crate::anim::Easing,
    pub done: Vec<Done3>,
}

/// Work to run when a 3D tween or fade ends.
#[derive(Clone, Debug, PartialEq)]
pub enum Done3 {
    Next,
    /// Decrement a counter; at zero run its work.
    Count(u32),
    /// Leave the scene (`three.scene.remove(model)`).
    SceneRemove(String),
    /// `[3d_anim callback=…]`.
    Callback(String),
}

#[derive(Clone, Debug)]
pub struct Obj {
    pub name: String,
    pub pm: Pm,
    pub body: Body,
    pub pos: V3,
    pub rot: V3,
    pub scale: V3,
    /// Euler order YXZ (the camera) instead of XYZ.
    pub yxz: bool,
    /// `ThreeModel.visible`.
    pub visible: bool,
    /// `Object3D.visible`.
    pub object_visible: bool,
    /// Material opacity (`ThreeModel.opacity`).
    pub opacity: f64,
    pub tone_mapped: bool,
    pub parent: Parent,
    /// `userData.name` of its nodes.
    pub user_name: String,
    pub uuid: String,
    pub mixer: Option<Mixer>,
    pub tweens: Vec<Tween3>,
    pub fade: Option<Fade3>,
    /// `[3d_video_play]`: the playing video and the material it replaced.
    pub video: Option<u32>,
}

impl Obj {
    pub fn new(name: &str, pm: Pm, body: Body) -> Self {
        Obj {
            name: name.to_string(),
            pm,
            body,
            pos: [0.; 3],
            rot: [0.; 3],
            scale: [1.; 3],
            yxz: false,
            visible: false,
            object_visible: true,
            opacity: 1.,
            tone_mapped: true,
            parent: Parent::None,
            user_name: name.to_string(),
            uuid: String::new(),
            mixer: None,
            tweens: Vec::new(),
            fade: None,
            video: None,
        }
    }

    pub fn quat(&self) -> Quat {
        let r = self.rot.map(|v| v as f32);
        let (x, y, z) = (Quat::from_rotation_x(r[0]), Quat::from_rotation_y(r[1]), Quat::from_rotation_z(r[2]));
        if self.yxz { y * x * z } else { x * y * z }
    }

    pub fn local(&self) -> Mat4 {
        let f = |v: V3| Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32);
        Mat4::from_scale_rotation_translation(f(self.scale), self.quat(), f(self.pos))
    }

    pub fn get(&self, prop: usize) -> V3 {
        match prop {
            0 => self.pos,
            1 => self.rot,
            _ => self.scale,
        }
    }

    pub fn set(&mut self, prop: usize, v: V3) {
        match prop {
            0 => self.pos = v,
            1 => self.rot = v,
            _ => self.scale = v,
        }
    }

    pub fn asset(&self) -> Option<&Asset> {
        match &self.body {
            Body::Mesh(a) | Body::Sprite(a) => Some(a),
            _ => None,
        }
    }
}

/// Euler angles (three.js `setFromRotationMatrix`) of a rotation.
pub fn euler_of(q: Quat, yxz: bool) -> V3 {
    let m = Mat4::from_quat(q);
    let e = |r: usize, c: usize| m.col(c - 1)[r - 1] as f64;
    let clamp = |v: f64| v.clamp(-1., 1.);
    if yxz {
        let x = (-clamp(e(2, 3))).asin();
        if e(2, 3).abs() < 0.9999999 { [x, e(1, 3).atan2(e(3, 3)), e(2, 1).atan2(e(2, 2))] } else { [x, (-e(3, 1)).atan2(e(1, 1)), 0.] }
    } else {
        let y = clamp(e(1, 3)).asin();
        if e(1, 3).abs() < 0.9999999 { [(-e(2, 3)).atan2(e(3, 3)), y, (-e(1, 2)).atan2(e(1, 1))] } else { [e(3, 2).atan2(e(2, 2)), y, 0.] }
    }
}

/// `Matrix4.lookAt(eye, target, up)` as a rotation.
pub fn look_rotation(eye: Vec3, target: Vec3, up: Vec3) -> Quat {
    let mut z = eye - target;
    if z.length_squared() == 0. {
        z.z = 1.;
    }
    z = z.normalize();
    let mut x = up.cross(z);
    if x.length_squared() == 0. {
        if up.z.abs() == 1. { z.x += 0.0001 } else { z.z += 0.0001 }
        z = z.normalize();
        x = up.cross(z);
    }
    x = x.normalize();
    let y = z.cross(x);
    Quat::from_mat3(&glam::Mat3::from_cols(x, y, z))
}

/// What the World was last sent for an object.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sent {
    pub entity: u32,
    pub asset: String,
    pub transform: String,
    pub animation: String,
    pub visible: bool,
    pub light: String,
    pub material: String,
}

/// `tmp.three`.
#[derive(Default)]
pub struct Three {
    pub stat: Stat3,
    pub evt: BTreeMap<String, Pm>,
    /// `three.models` keys in creation order.
    pub models: Vec<String>,
    pub objs: BTreeMap<String, Obj>,
    /// `three.groups`: object keys per group (collision targets).
    pub groups: BTreeMap<String, Vec<String>>,
    pub canvas: Option<Id>,
    pub target_layer: Option<Id>,
    /// Scene lights: ambient intensity, directional (intensity, position).
    pub ambient: f64,
    pub directional: Option<(f64, V3)>,
    pub material_type: Option<tj::Kind>,
    pub fog: Option<([f32; 3], f64, f64)>,
    pub tonemap: Option<(String, f64)>,
    pub env_dirty: bool,
    pub near_far: [f64; 2],
    /// The window's inner size, for `clientX / innerWidth` (None: the game
    /// frame is the window).
    pub window: Option<[f32; 2]>,
    /// An orthographic camera's `[left, right, top, bottom]`.
    pub ortho: Option<[f64; 4]>,
    /// Uploads of this frame and paths to release.
    pub uploads: Vec<(u32, Vec<u8>)>,
    pub releases: Vec<u32>,
    pub world: Vec<J>,
    pub sent: BTreeMap<String, Sent>,
    /// Built scenes uploaded: object key → (upload id, scene identity).
    pub built: BTreeMap<String, (u32, usize)>,
    pub next_id: u32,
    pub clones: u32,
    pub frame_skip: u32,
    pub frames: u32,
    /// Mouse state for 3D events and the debug controls.
    pub hold: Option<(String, String, [f32; 2], u64)>,
    pub drag: Option<crate::three_input::Drag>,
    pub debug_camera: Option<crate::three_input::DebugCamera>,
    pub orbit: Option<crate::three_input::Orbit>,
    /// `[3d_debug]`'s `TransformControls` (keys stay bound after it closes).
    pub gizmo: Option<crate::three_input::Gizmo>,
    pub gizmo_keys: bool,
    pub reported: std::collections::BTreeSet<String>,
    pub sounds: BTreeMap<String, crate::three_input::Sound3>,
    /// The environment and scene lights are in the World; the camera sent.
    pub env_sent: bool,
    pub camera_sent: String,
    /// `[3d_gyro]` listens to mouse moves (never removed upstream).
    pub gyro_listening: bool,
    /// `setTimeout`s re-enabling events and first-person moves.
    pub start_event_at: Option<u64>,
    pub fps_resume_at: Option<u64>,
    /// Video textures: media id → (model, surface, looping).
    pub videos: BTreeMap<u32, (String, Option<String>, bool)>,
    /// Last listener-frame position sent per positional sound channel.
    pub sound_mix: BTreeMap<u32, [f32; 3]>,
    /// Shared counters of tweens/fades (`Done3::Count`).
    pub counters: BTreeMap<u32, (u32, Vec<Done3>)>,
    /// The stats.js frame-rate panel.
    pub stats: Option<crate::three_input::Stats>,
    /// Pending `[3d_text_new]` rasterization.
    pub text_job: Option<(Box<dyn crysirror_core::image_processing::ImageProcess>, Pm, [u32; 2])>,
}

impl Three {
    pub fn obj(&self, name: &str) -> Option<&Obj> {
        self.objs.get(name)
    }

    pub fn is_model(&self, name: &str) -> bool {
        self.models.iter().any(|m| m == name) && self.objs.contains_key(name)
    }

    /// The world matrix of an object (parents first).
    pub fn world_matrix(&self, key: &str) -> Mat4 {
        let mut m = Mat4::IDENTITY;
        let mut cur = self.objs.get(key);
        let mut guard = 0;
        while let Some(o) = cur {
            m = o.local() * m;
            guard += 1;
            cur = match &o.parent {
                Parent::Obj(p) if guard < 64 => self.objs.get(p),
                _ => None,
            };
        }
        m
    }

    /// The object hangs under the scene (directly or through groups).
    pub fn attached(&self, key: &str) -> bool {
        let mut cur = self.objs.get(key);
        let mut guard = 0;
        while let Some(o) = cur {
            guard += 1;
            match &o.parent {
                Parent::Scene | Parent::Root => return true,
                Parent::Obj(p) if guard < 64 => cur = self.objs.get(p),
                _ => return false,
            }
        }
        false
    }

    /// The object and its ancestors have `visible` set.
    pub fn shown(&self, key: &str) -> bool {
        let mut cur = self.objs.get(key);
        let mut guard = 0;
        while let Some(o) = cur {
            if !o.object_visible {
                return false;
            }
            guard += 1;
            cur = match &o.parent {
                Parent::Obj(p) if guard < 64 => self.objs.get(p),
                _ => None,
            };
        }
        true
    }

    pub fn camera(&self) -> Option<&Obj> {
        self.objs.get("camera").filter(|o| matches!(o.body, Body::Camera))
    }

    pub fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }
}

/// Image bytes and whether three.js samples them linearly.
pub struct TextureFile {
    pub bytes: Vec<u8>,
    pub size: [u32; 2],
}

impl Vm {
    fn v6(&self) -> bool {
        self.profile.at_least(6, 0)
    }

    fn v520(&self) -> bool {
        self.profile.at_least(5, 20)
    }

    /// Report once per message.
    pub fn three_report(&mut self, msg: String) {
        if self.three.reported.insert(msg.clone()) {
            self.error(msg);
        }
    }

    /// `$.checkThreeModel`.
    pub(crate) fn check_model(&mut self, name: &str) -> bool {
        if self.three.is_model(name) {
            return true;
        }
        if self.v6() || self.profile.at_least(5, 15) {
            self.error(format!("3D model {name} is not defined (undefined_3d_model)"));
        } else {
            self.error(format!("model「{name}」は未定義です。宣言してください。"));
        }
        false
    }

    /// The bytes of a data URI or game file (`./data/…`).
    pub(crate) fn read_url(&mut self, url: &str) -> Result<Vec<u8>> {
        if url.starts_with("data:") {
            return tj::data_uri(url);
        }
        if crate::files::is_http(url) {
            anyhow::bail!("{url}: network resources are not read");
        }
        let rel = url.trim_start_matches("./");
        self.files.read(rel)
    }

    /// A texture URL as the tags build it: data URI, URL, or
    /// `./data/others/3d/<folder>/<name>`.
    pub(crate) fn texture_url(folder: &str, name: &str) -> String {
        if name.starts_with("data:") || crate::files::is_http(name) {
            name.to_string()
        } else {
            format!("./data/others/3d/{folder}/{name}")
        }
    }

    // -----------------------------------------------------------------
    // Dispatch.

    pub fn exec_three(&mut self, name: &str, pm: Pm) -> Result<()> {
        // Every tag but `3d_init` works on the initialized scene (upstream
        // reads `three.scene`, which is undefined before it and throws).
        if name != "3d_init" && !self.three.stat.is_load && !matches!(name, "3d_close" | "3d_event_start" | "3d_event_stop" | "3d_event" | "3d_event_delete" | "fps_control_start" | "fps_control_stop") && self.three.camera().is_none() {
            self.error(format!("[{name}] before [3d_init]: the 3D scene does not exist"));
            return Ok(());
        }
        match name {
            "3d_init" => self.tag_3d_init(pm),
            "3d_model_new" => self.tag_3d_model_new(pm)?,
            "3d_cylinder_new" => {
                let mut pm = pm;
                for (a, k) in [("arg1", "width"), ("arg2", "width"), ("arg3", "height"), ("arg4", "segment")] {
                    let v = g(&pm, k).to_string();
                    pm.insert(a.into(), v);
                }
                self.start_tag("obj_model_new", pm)?;
            }
            "3d_sphere_new" => {
                let mut pm = pm;
                for (a, k) in [("arg1", "radius"), ("arg2", "width"), ("arg3", "height")] {
                    let v = g(&pm, k).to_string();
                    pm.insert(a.into(), v);
                }
                self.start_tag("obj_model_new", pm)?;
            }
            "3d_box_new" => {
                let mut pm = pm;
                for (a, k) in [("arg1", "width"), ("arg2", "height"), ("arg3", "depth")] {
                    let v = g(&pm, k).to_string();
                    pm.insert(a.into(), v);
                }
                self.start_tag("obj_model_new", pm)?;
            }
            "3d_image_new" => self.tag_3d_image_new(pm)?,
            "obj_model_new" => self.tag_obj_model_new(pm)?,
            "obj_model_mod" => self.tag_obj_model_mod(pm)?,
            "3d_model_mod" => {
                if self.check_model(g(&pm, "name")) {
                    self.set_trs(g(&pm, "name"), &pm);
                    if next_of(&pm) {
                        self.next();
                    }
                }
            }
            "3d_sprite_new" => self.tag_3d_sprite_new(pm)?,
            "3d_sprite_mod" => self.tag_3d_sprite_mod(pm)?,
            "3d_show" => self.tag_3d_show(pm),
            "3d_hide" => self.tag_3d_hide(pm),
            "3d_hide_all" => self.tag_3d_hide_all(pm),
            "3d_delete" => self.tag_3d_delete(pm),
            "3d_delete_all" => self.tag_3d_delete_all(),
            "3d_canvas_show" | "3d_canvas_hide" => {
                let show = name == "3d_canvas_show";
                self.three.stat.canvas_show = show;
                let t = crate::dom::parse_int(g(&pm, "time")).unwrap_or(1000).max(0) as u64;
                if let Some(c) = self.three.canvas.filter(|c| self.dom.alive(*c)) {
                    self.jq_fade(c, show, t, vec![crate::anim::Done::Next]);
                } else {
                    // `j_canvas` is gone after [3d_close]: jQuery on nothing.
                    self.error(format!("[{name}] without the 3D canvas"));
                }
            }
            "3d_close" => {
                self.three.stat.is_load = false;
                self.three.stat.canvas_show = false;
                if let Some(c) = self.three.canvas.take().filter(|c| self.dom.alive(*c)) {
                    self.dom.remove(c);
                }
                self.next();
            }
            "3d_anim" => self.tag_3d_anim(pm),
            "3d_anim_stop" => {
                let n = g(&pm, "name").to_string();
                if self.check_model(&n) {
                    let finish = !self.v520() && g(&pm, "finish") == "true";
                    if let Some(o) = self.three.objs.get_mut(&n) {
                        if finish {
                            for t in std::mem::take(&mut o.tweens) {
                                o.set(t.prop, t.to);
                            }
                        } else {
                            o.tweens.clear();
                        }
                    }
                    if g(&pm, "next") != "false" {
                        self.next();
                    }
                }
            }
            "3d_scene" => self.tag_3d_scene(pm),
            "3d_camera" => self.tag_3d_camera(pm),
            "3d_motion" => {
                let n = g(&pm, "name").to_string();
                if self.check_model(&n) {
                    self.set_motion(&n, g(&pm, "motion"));
                    self.next();
                }
            }
            "3d_new_group" => {
                let n = g(&pm, "name").to_string();
                self.new_model(&n, pm.clone(), Body::Group, [0.; 3], [0.; 3], [1.; 3]);
                self.next();
            }
            "3d_add_group" => self.tag_3d_add_group(pm),
            "3d_clone" => self.tag_3d_clone(pm),
            "3d_event" => {
                self.three.stat.start_event = true;
                let mut pm = pm;
                if self.v6() && g(&pm, "distance").is_empty() {
                    let d = self.cfg("3D_event_trigger_distance");
                    if !d.is_empty() {
                        pm.insert("distance".into(), d);
                    }
                }
                let key = if g(&pm, "mode") == "contextmenu" { format!("{}contextmenu", g(&pm, "name")) } else { g(&pm, "name").to_string() };
                self.three.evt.insert(key, pm);
                self.next();
            }
            "3d_event_delete" => {
                self.three.evt.remove(g(&pm, "name"));
                self.next();
            }
            "3d_event_start" | "3d_event_stop" => {
                self.three.stat.start_event = name == "3d_event_start";
                self.next();
            }
            "3d_point_light_new" | "3d_spot_light_new" => self.tag_light_new(name, pm),
            "3d_bg360" => self.tag_3d_bg360(pm)?,
            "3d_text_new" | "3d_text_mod" | "3d_text_new_old" | "3d_text_mod_old" => self.tag_3d_text(name, pm)?,
            "3d_gyro" | "3d_gyro_stop" | "3d_debug_camera" | "3d_debug" | "3d_debug_bk" | "fps_control_start" | "fps_control_stop" | "3d_fps_control" => self.exec_three_input(name, pm)?,
            "3d_sound" | "3d_sound_play" | "3d_sound_stop" | "3d_video_play" | "3d_bg360_video" => self.exec_three_media(name, pm)?,
            "3d_html_new" => {
                // A fixed demo of four embedded YouTube players.
                self.three_report("[3d_html_new] embeds web pages (CSS3DRenderer iframes); there is no browser to show them".into());
                self.next();
            }
            "3d_helper" => {
                // `GridHelper(4000, 40, 0x888888, 0x444444)` named "Grid" and
                // `AxesHelper(500)` named "AxesHelper", in the root group.
                let parent = if self.v6() { Parent::Root } else { Parent::Scene };
                for (name, body) in [("Grid", crate::three_world::grid_helper(4000., 40, [0x88 as f32 / 255.; 3], [0x44 as f32 / 255.; 3])), ("AxesHelper", crate::three_world::axes_helper(500.))] {
                    let key = format!("\u{1}{name}");
                    let mut o = Obj::new(&key, Pm::new(), body);
                    o.user_name = name.to_string();
                    o.visible = true;
                    o.parent = parent.clone();
                    self.three.objs.insert(key, o);
                }
                if g(&pm, "next") != "false" {
                    self.next();
                }
            }
            _ => self.unimplemented(name),
        }
        Ok(())
    }

    /// jQuery `fadeIn`/`fadeOut` of an element.
    fn jq_fade(&mut self, el: Id, show: bool, ms: u64, mut done: Vec<crate::anim::Done>) {
        use crate::anim::{Done, Easing, Prop};
        if show {
            let st = self.dom.style(el);
            if !st.display {
                st.display = true;
                st.opacity = 0.;
            }
            self.animate(el, vec![(Prop::Opacity, 1.)], ms, Easing::Swing, done);
        } else {
            done.insert(0, Done::Hide(el));
            self.animate(el, vec![(Prop::Opacity, 0.)], ms, Easing::Swing, done);
        }
    }

    // -----------------------------------------------------------------
    // Saves.

    /// `three_save`: stat, events and each model's `toSaveObj()`.
    pub fn three_save(&self) -> J {
        let t = &self.three;
        let models: Vec<J> = t
            .models
            .iter()
            .filter_map(|k| t.objs.get(k))
            .map(|o| {
                serde_json::json!({
                    "name": o.name,
                    "pos": format!("{},{},{}", o.pos[0], o.pos[1], o.pos[2]),
                    "rot": format!("{},{},{}", o.rot[0], o.rot[1], o.rot[2]),
                    "scale": format!("{},{},{}", o.scale[0], o.scale[1], o.scale[2]),
                    "pm": o.pm,
                    "visible": o.visible,
                })
            })
            .collect();
        serde_json::json!({"stat": serde_json::to_value(&t.stat).unwrap_or(J::Null), "evt": t.evt, "models": models})
    }

    /// `loadGameData`'s 3D part: close, init again with the saved
    /// parameters, the scene, then each model's tag (`_load`, `next=false`).
    pub fn three_restore(&mut self, save: &J) -> Result<()> {
        // The saved layers' canvas is dropped (`$(".three_canvas").remove()`).
        let stale: Vec<Id> = self.dom.descendants(self.dom.root).into_iter().filter(|n| matches!(&self.dom.node(*n).kind, Kind::Img(s) if s == CANVAS_SRC)).collect();
        for c in stale {
            if self.dom.alive(c) {
                self.dom.remove(c);
            }
        }
        self.three.canvas = None;
        let Ok(stat) = serde_json::from_value::<Stat3>(save["stat"].clone()) else { return Ok(()) };
        if !stat.is_load {
            return Ok(());
        }
        let pending = self.pending;
        let wait = self.wait.clone();
        self.three.stat.is_load = false;
        let mut init = stat.init_pm.clone();
        init.insert("next".into(), "false".into());
        self.start_tag("3d_init", init)?;
        let mut scene = stat.scene_pm.clone();
        scene.insert("next".into(), "false".into());
        self.start_tag("3d_scene", scene)?;
        for m in save["models"].as_array().into_iter().flatten() {
            let name = m["name"].as_str().unwrap_or_default().to_string();
            let mut pm: Pm = serde_json::from_value(m["pm"].clone()).unwrap_or_default();
            for k in ["pos", "rot", "scale"] {
                pm.insert(k.into(), m[k].as_str().unwrap_or_default().into());
            }
            pm.insert("_load".into(), "true".into());
            // `obj.pm.visible = this.visible` (a boolean).
            pm.remove("visible");
            pm.insert("_visible_bool".into(), m["visible"].as_bool().unwrap_or(false).to_string());
            pm.insert("next".into(), "false".into());
            let tag = if name == "camera" { "3d_camera".to_string() } else { pm.get("_tag").cloned().unwrap_or_default() };
            if tag.is_empty() || !self.profile.tag(&tag).is_some() {
                self.error(format!("3D model {name}: no tag to restore it ({tag})"));
                continue;
            }
            self.start_tag(&tag, pm)?;
        }
        if let Some(c) = self.three.canvas {
            self.dom.style(c).display = stat.canvas_show;
        }
        self.three.stat = stat;
        self.three.evt = serde_json::from_value(save["evt"].clone()).unwrap_or_default();
        // The replayed tags do not continue the scenario.
        self.pending = pending;
        self.wait = wait;
        Ok(())
    }

    // -----------------------------------------------------------------
    // Scene.

    fn tag_3d_init(&mut self, pm: Pm) {
        let v6 = self.v6();
        if self.three.canvas.is_some_and(|c| self.dom.alive(c)) {
            // A second scene is not created.
            self.next();
            return;
        }
        let page = if g(&pm, "page").is_empty() { "fore" } else { g(&pm, "page") };
        let Some(layer) = self.layer(g(&pm, "layer"), page) else {
            self.error(format!("[3d_init] layer {} does not exist", g(&pm, "layer")));
            return;
        };
        let [w, h] = self.size;
        let c = self.dom.create(Kind::Img(CANVAS_SRC.into()));
        self.dom.node_mut(c).attrs.insert("tag".into(), "canvas".into());
        self.dom.node_mut(c).attrs.insert("id".into(), "three".into());
        self.dom.add_class(c, "three_canvas");
        {
            let st = self.dom.style(c);
            st.position = Some(Position::Absolute);
            st.width = Some(w);
            st.height = Some(h);
        }
        self.dom.append(layer, c);
        self.dom.style(layer).display = true;
        // `new THREE[camera + "Camera"](45, aspect, near, far)`: for an
        // OrthographicCamera these are left, right, top, bottom (near 0.1,
        // far 2000 by default).
        self.three.ortho = match g(&pm, "camera") {
            "Perspective" => None,
            "Orthographic" => {
                let n = |k: &str| crate::dom::parse_float(g(&pm, k)).unwrap_or(f64::NAN);
                Some([45., (w / h) as f64, n("near"), n("far")])
            }
            other => {
                // `THREE[other]` is not a constructor.
                self.error(format!("[3d_init camera={other}]: TypeError (THREE.{other}Camera is not a constructor)"));
                return;
            }
        };
        if !g(&pm, "xr").is_empty() {
            self.three_report(format!("[3d_init xr={}]: there is no VR/AR device (drawn as a plain scene)", g(&pm, "xr")));
        }
        if g(&pm, "stats") == "true" || (v6 && g(&pm, "stats").is_empty() && self.cfg("3D_display_stats") == "true") {
            self.stats_panel();
        }
        // The previous scene's objects leave it ([3d_close] dropped it).
        for o in self.three.objs.values_mut() {
            if matches!(o.parent, Parent::Scene | Parent::Root) {
                o.parent = Parent::None;
            }
        }
        let (near, far) = if self.three.ortho.is_some() {
            (0.1, 2000.)
        } else {
            (crate::dom::parse_float(g(&pm, "near")).unwrap_or(1.), crate::dom::parse_float(g(&pm, "far")).unwrap_or(5000.))
        };
        self.three.near_far = [near, far];
        let mut cam = Obj::new("camera", pm.clone(), Body::Camera);
        cam.yxz = true;
        cam.pos = [0., 0., 1000.];
        self.three.objs.insert("camera".into(), cam);
        if !self.three.models.iter().any(|m| m == "camera") {
            self.three.models.push("camera".into());
        }
        let num = |k: &str, d: f64| crate::dom::parse_float(g(&pm, k)).unwrap_or(d);
        if v6 {
            self.three.ambient = num("ambient_light", 1.);
            self.three.directional = Some((num("directional_light", 0.), [20., 100., 20.]));
            self.three.material_type = Some(material_kind(g(&pm, "material_type")));
        } else if self.v520() {
            self.three.ambient = num("ambient_light", 1.);
            self.three.directional = None;
        } else {
            self.three.ambient = 1.;
            self.three.directional = Some((1., [0., 1., 0.]));
        }
        self.three.fog = None;
        self.three.tonemap = None;
        self.three.env_dirty = true;
        let rate = if v6 && g(&pm, "fps_rate").is_empty() {
            self.cfg("3D_fps_rate_pc")
        } else {
            g(&pm, "fps_rate").to_string()
        };
        self.three.frame_skip = crate::dom::parse_int(&rate).unwrap_or(0).max(0) as u32;
        if g(&pm, "studio") == "true" {
            self.three.stat.fps.is_fps_studio = true;
        }
        self.three.stat.is_load = true;
        self.three.stat.canvas_show = true;
        self.three.stat.init_pm = pm.clone();
        self.three.groups.clear();
        self.three.groups.insert("default".into(), Vec::new());
        self.three.canvas = Some(c);
        self.three.target_layer = Some(layer);
        if next_of(&pm) {
            self.next();
        }
    }

    fn tag_3d_scene(&mut self, pm: Pm) {
        if !g(&pm, "light_amb").is_empty() {
            self.three.stat.scene_pm.insert("light_amb".into(), g(&pm, "light_amb").into());
            self.three.ambient = crate::dom::parse_float(g(&pm, "light_amb")).unwrap_or(f64::NAN);
        }
        if !g(&pm, "tonemap").is_empty() {
            self.three.stat.scene_pm.insert("tonemap".into(), g(&pm, "tonemap").into());
            let e = crate::dom::parse_float(g(&pm, "tonemap_value")).unwrap_or(f64::NAN);
            self.three.tonemap = Some((g(&pm, "tonemap").to_string(), e));
        }
        match g(&pm, "fog") {
            "" => {}
            "true" => {
                for k in ["fog", "fog_color", "fog_range"] {
                    self.three.stat.scene_pm.insert(k.into(), g(&pm, k).into());
                }
                let r: Vec<f64> = g(&pm, "fog_range").split(',').map(|v| crate::dom::parse_float(v).unwrap_or(f64::NAN)).collect();
                let color = three_color(g(&pm, "fog_color")).unwrap_or([0.; 3]);
                self.three.fog = Some((color, r.first().copied().unwrap_or(f64::NAN), r.get(1).copied().unwrap_or(f64::NAN)));
            }
            _ => match &mut self.three.fog {
                Some(f) => {
                    f.1 = 0.1;
                    f.2 = 0.;
                }
                None => {
                    // `scene.fog.near` of no fog.
                    self.error("[3d_scene fog=false] without a fog: TypeError (scene.fog is null)");
                    return;
                }
            },
        }
        self.three.env_dirty = true;
        if next_of(&pm) {
            self.next();
        }
    }

    fn tag_3d_camera(&mut self, pm: Pm) {
        let lookat = g(&pm, "lookat").to_string();
        let target = if lookat.is_empty() { None } else { Some(self.look_point(&lookat)) };
        let Some(cam) = self.three.objs.get_mut("camera") else { return };
        if !g(&pm, "pos").is_empty() {
            cam.pos = three_pos(g(&pm, "pos"));
        }
        if !g(&pm, "rot").is_empty() {
            cam.rot = three_pos(g(&pm, "rot"));
        }
        if let Some(t) = target {
            let eye = Vec3::new(cam.pos[0] as f32, cam.pos[1] as f32, cam.pos[2] as f32);
            cam.rot = euler_of(look_rotation(eye, t, Vec3::Y), true);
        }
        if next_of(&pm) {
            self.next();
        }
    }

    /// A model's position or "x,y,z".
    fn look_point(&self, s: &str) -> Vec3 {
        let p = match self.three.objs.get(s).filter(|_| self.three.is_model(s)) {
            Some(o) => o.pos,
            None => three_pos(s),
        };
        Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
    }

    // -----------------------------------------------------------------
    // ThreeModel.

    /// `new ThreeModel({name, model, pm}, three)`.
    pub(crate) fn new_model(&mut self, name: &str, pm: Pm, body: Body, pos: V3, rot: V3, scale: V3) {
        let mut o = Obj::new(name, pm.clone(), body);
        o.pos = pos;
        o.rot = rot;
        o.scale = scale;
        o.uuid = format!("{:08x}-three", self.three.id());
        // `pm.visible`: 6.00 compares with the string "true"; earlier
        // releases with `true` (a restored boolean, or the string "1").
        let shown = if self.v6() {
            g(&pm, "visible") == "true" && !pm.contains_key("_visible_bool")
        } else {
            pm.get("_visible_bool").is_some_and(|b| b == "true") || g(&pm, "visible").trim() == "1"
        };
        if shown {
            o.visible = true;
            if self.v520() {
                o.opacity = if self.v6() { 1. } else { crate::dom::parse_float(g(&pm, "opacity")).unwrap_or(1.) };
                o.parent = Parent::Scene;
            } else {
                o.opacity = 1.;
            }
        } else {
            o.visible = false;
            o.opacity = 0.;
        }
        if let Some(old) = self.three.objs.insert(name.to_string(), o) {
            // A model created again under a name keeps nothing of the old.
            let _ = old;
        }
        if !self.three.models.iter().any(|m| m == name) {
            self.three.models.push(name.to_string());
        }
    }

    /// `pos`/`rot`/`scale` of a tag onto a model (`setPosition` …).
    pub(crate) fn set_trs(&mut self, name: &str, pm: &Pm) {
        let Some(o) = self.three.objs.get_mut(name) else { return };
        if !g(pm, "pos").is_empty() {
            o.pos = three_pos(g(pm, "pos"));
        }
        if !g(pm, "scale").is_empty() {
            o.scale = three_pos(g(pm, "scale"));
        }
        if !g(pm, "rot").is_empty() {
            o.rot = three_pos(g(pm, "rot"));
        }
    }

    /// `ThreeModel.setMotion`: a new mixer fading the clip in over 0.5 s.
    pub(crate) fn set_motion(&mut self, name: &str, motion: &str) {
        let Some(o) = self.three.objs.get_mut(name) else { return };
        let Some(a) = o.asset() else {
            self.error(format!("[3d_motion] {name} has no animations"));
            return;
        };
        if !a.clips.iter().any(|c| c == motion) {
            // `mixer.clipAction(undefined)` throws.
            self.error(format!("[3d_motion] {name} has no motion {motion}"));
            return;
        }
        o.mixer = Some(Mixer { clip: motion.to_string(), time: 0., weight: 0., fade: 2. });
    }

    // -----------------------------------------------------------------
    // Models.

    fn tag_3d_model_new(&mut self, pm: Pm) -> Result<()> {
        let folder = if g(&pm, "folder").is_empty() { "others/3d/model".to_string() } else { g(&pm, "folder").to_string() };
        let storage = g(&pm, "storage").to_string();
        let url = if crate::files::is_http(&storage) { storage.clone() } else { format!("./data/{folder}/{storage}") };
        let ext = storage.rsplit('.').next().unwrap_or("").to_lowercase();
        let name = g(&pm, "name").to_string();
        match ext.as_str() {
            "gltf" | "glb" => {
                let rel = url.trim_start_matches("./").to_string();
                let Some(path) = self.files.resolve(&rel) else {
                    // The loader never calls back: the tag does not continue.
                    self.error(format!("[3d_model_new] {url} does not exist (GLTFLoader error)"));
                    return Ok(());
                };
                let bytes = self.files.read(&rel)?;
                let dir = rel.rsplit_once('/').map_or(String::new(), |(d, _)| d.to_string());
                let files = self.files.clone();
                let model = crysirror_asset::pbr::load_geometry(&bytes, |p| files.read(&crate::files::normalize(&format!("{dir}/{p}"))));
                let model = match model {
                    Ok(m) => m,
                    Err(e) => {
                        self.error(format!("[3d_model_new] {url}: {e:#}"));
                        return Ok(());
                    }
                };
                let pick = Arc::new(pick_from_model(&model));
                let clips: Vec<String> = model.animations.iter().map(|c| c.name.clone()).collect();
                let pos = three_pos(g(&pm, "pos"));
                let mut scale = three_pos(g(&pm, "scale"));
                let rot = three_pos(g(&pm, "rot"));
                if self.v6() {
                    // `Box3().setFromObject(model)`: a 5-unit diagonal.
                    let (lo, hi) = pick_bounds(&pick);
                    let size = (hi - lo).length() as f64;
                    let k = 5. / size;
                    scale = scale.map(|v| v * k);
                }
                let mixer = if clips.is_empty() || (self.v6() && g(&pm, "motion") == "none") {
                    None
                } else {
                    let m = g(&pm, "motion");
                    let clip = clips.iter().find(|c| !m.is_empty() && *c == m).unwrap_or(&clips[0]).clone();
                    Some(Mixer { clip, time: 0., weight: 1., fade: 0. })
                };
                let tone = g(&pm, "tonemap") == "true";
                if self.v6() && g(&pm, "update") == "true" {
                    // Raptex: replace `obj_<name>` inside the group `<name>`,
                    // placed by the group's transform.
                    self.eval_script("alert(\"akan\")");
                    let key = format!("obj_{name}");
                    let Some(group) = self.three.objs.get(&name).filter(|_| self.three.is_model(&name) && self.three.is_model(&key)).cloned() else {
                        self.error(format!("[3d_model_new update=true] {name} or {key} is not defined (TypeError)"));
                        return Ok(());
                    };
                    let mut del = Pm::new();
                    del.insert("name".into(), key.clone());
                    del.insert("next".into(), "false".into());
                    self.start_tag("3d_delete", del)?;
                    let mut p2 = pm.clone();
                    p2.insert("visible".into(), "true".into());
                    p2.remove("_visible_bool");
                    let scale = [scale[0] * group.scale[0], scale[1] * group.scale[1], scale[2] * group.scale[2]];
                    self.new_model(&key, p2, Body::Mesh(Asset { source: Source::File(path), pick, clips, model: Some(Arc::new(model)) }), group.pos, group.rot, scale);
                    if let Some(o) = self.three.objs.get_mut(&key) {
                        o.mixer = mixer;
                    }
                    if let Some(o) = self.three.objs.get_mut(&name) {
                        o.tone_mapped = tone;
                    }
                    if next_of(&pm) {
                        self.next();
                    }
                    return Ok(());
                }
                self.new_model(&name, pm.clone(), Body::Mesh(Asset { source: Source::File(path), pick, clips, model: Some(Arc::new(model)) }), pos, rot, scale);
                if let Some(o) = self.three.objs.get_mut(&name) {
                    o.mixer = mixer;
                    o.tone_mapped = tone;
                }
                if next_of(&pm) {
                    self.next();
                }
            }
            "obj" => {
                let mtl_url = url.replacen(".obj", ".mtl", 1);
                let mtl = match self.read_url(&mtl_url) {
                    Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                    Err(e) => {
                        // MTLLoader fails: the tag never continues.
                        self.error(format!("[3d_model_new] {mtl_url}: {e:#}"));
                        return Ok(());
                    }
                };
                let text = match self.read_url(&url) {
                    Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                    Err(e) => {
                        self.error(format!("[3d_model_new] {url}: {e:#}"));
                        return Ok(());
                    }
                };
                let base = mtl_url.rsplit_once('/').map_or(String::new(), |(d, _)| format!("{d}/"));
                let mut read = |p: &str| -> Result<Vec<u8>> { self.read_url(&format!("{base}{p}")) };
                let scene = tj::parse_obj(&text, Some(&mtl), &mut read)?;
                self.built_model(&name, pm.clone(), scene, false)?;
                if let Some(o) = self.three.objs.get_mut(&name) {
                    o.tone_mapped = g(&pm, "tonemap") == "true";
                }
                if next_of(&pm) {
                    self.next();
                }
            }
            "json" => {
                let json = match self.read_url(&url).ok().and_then(|b| serde_json::from_slice::<J>(&b).ok()) {
                    Some(j) => j,
                    None => {
                        // A load failure shows upstream's placeholder block.
                        self.error(format!("[3d_model_new] {url} could not be read; the placeholder block is shown"));
                        placeholder_json()
                    }
                };
                self.json_model(&name, pm.clone(), json)?;
                if next_of(&pm) {
                    self.next();
                }
            }
            _ => self.error(format!("unsupported_extensions: {ext}")),
        }
        Ok(())
    }

    /// A three.js JSON model (`ObjectLoader.parse`), with `update` texture
    /// and visibility rewrites and Raptex events.
    fn json_model(&mut self, name: &str, pm: Pm, mut json: J) -> Result<()> {
        if !g(&pm, "update").is_empty() {
            match serde_json::from_str::<J>(g(&pm, "update")) {
                Ok(u) => self.json_update(&mut json, &u),
                Err(e) => {
                    // `JSON.parse` throws: the loader callback stops.
                    self.error(format!("[3d_model_new update]: {e}"));
                    return Ok(());
                }
            }
        }
        if let Some(events) = json.get("raptex_event").cloned() {
            let mut names = Vec::new();
            raptex_events(&mut json["object"], &events, &mut names, &mut self.three.clones);
            for (new_name, ev) in names {
                let distance = ev["distance"].as_f64().map(|d| d.to_string()).or_else(|| ev["distance"].as_str().map(String::from)).unwrap_or_else(|| {
                    let d = self.cfg("3D_event_trigger_distance");
                    if d.is_empty() { "1500".into() } else { d }
                });
                let storage = format!("load_event_{new_name}");
                let mut e = Pm::new();
                e.insert("mode".into(), ev["trigger"].as_str().unwrap_or_default().into());
                e.insert("type".into(), "jump".into());
                e.insert("storage".into(), storage.clone());
                e.insert("distance".into(), distance);
                self.three.evt.insert(new_name, e);
                let text = ev["scenario"].as_str().unwrap_or_default().to_string();
                let s = Arc::new(self.parser.parse(&text));
                self.scenarios.insert(storage, s);
            }
        }
        let mut read = |p: &str| -> Result<Vec<u8>> { self.read_url(p) };
        let scene = tj::parse_object_json(&json, &mut read)?;
        // `ObjectLoader` returns the root object itself.
        self.built_model(name, pm, scene, true)
    }

    /// `set_texture_update`: per object name, `visible` false hides it,
    /// `userData` merges (its `uuid` renames the object), and the images of
    /// its material's map take `texture[name].image` (read as a data URL)
    /// and `repeat_x`/`repeat_y`.
    fn json_update(&mut self, json: &mut J, update: &J) {
        let textures_u = update["texture"].clone();
        let visible_u = update["visible"].clone();
        let data_u = update["userData"].clone();
        fn walk(o: &mut J, out: &mut Vec<(String, Option<String>)>, visible_u: &J, data_u: &J) {
            let name = o["name"].as_str().unwrap_or_default().to_string();
            if visible_u.get(&name) == Some(&J::Bool(false)) {
                o["visible"] = J::Bool(false);
            }
            if let Some(d) = data_u.get(&name).and_then(J::as_object) {
                if !o["userData"].is_object() {
                    o["userData"] = serde_json::json!({});
                }
                for (k, v) in d {
                    o["userData"][k] = v.clone();
                }
                if let Some(u) = o["userData"]["uuid"].as_str().map(String::from) {
                    o["uuid"] = J::String(u);
                }
            }
            out.push((name, o["material"].as_str().map(String::from)));
            if let Some(children) = o.get_mut("children").and_then(J::as_array_mut) {
                for c in children {
                    walk(c, out, visible_u, data_u);
                }
            }
        }
        let mut objects = Vec::new();
        walk(&mut json["object"], &mut objects, &visible_u, &data_u);
        for (name, material) in objects {
            let Some(material) = material else { continue };
            let map = json["materials"].as_array().into_iter().flatten().find(|m| m["uuid"] == material.as_str() && !m["map"].is_null()).map(|m| m["map"].clone());
            let Some(map) = map else { continue };
            let image = json["textures"].as_array().into_iter().flatten().find(|t| t["uuid"] == map).map(|t| t["image"].clone());
            if let Some(image) = image
                && let Some(images) = json["images"].as_array_mut()
            {
                for i in images.iter_mut().filter(|i| i["uuid"] == image) {
                    i["name"] = J::String(name.clone());
                }
            }
            let names: Vec<(String, String)> = json["images"].as_array().into_iter().flatten().map(|i| (i["uuid"].as_str().unwrap_or_default().to_string(), i["name"].as_str().unwrap_or_default().to_string())).collect();
            for (uuid, iname) in names {
                let Some(t) = textures_u.get(&iname) else { continue };
                if let Some(url) = t["image"].as_str() {
                    match self.read_url(url) {
                        Ok(bytes) => {
                            let uri = format!("data:image/png;base64,{}", crate::three_world::base64_of(&bytes));
                            if let Some(images) = json["images"].as_array_mut() {
                                for i in images.iter_mut().filter(|i| i["uuid"] == uuid.as_str()) {
                                    i["url"] = J::String(uri.clone());
                                }
                            }
                        }
                        Err(e) => self.error(format!("[3d_model_new update] texture {url}: {e:#}")),
                    }
                }
                let num = |v: &J| v.as_str().and_then(crate::dom::parse_int).or_else(|| v.as_i64()).map(|i| i as f64);
                if let (Some(x), Some(y)) = (num(&t["repeat_x"]), num(&t["repeat_y"]))
                    && let Some(textures) = json["textures"].as_array_mut()
                {
                    for tx in textures.iter_mut().filter(|tx| tx["image"] == uuid.as_str()) {
                        tx["repeat"] = serde_json::json!([x, y]);
                    }
                }
            }
        }
    }

    /// Register a built scene as a model.
    fn built_model(&mut self, name: &str, pm: Pm, scene: tj::Scene, root_transform: bool) -> Result<()> {
        for d in &scene.dropped {
            self.three_report(format!("3D model {name}: {d}"));
        }
        let mut scene = scene;
        // A JSON root carries its own matrix; the tag's pos/rot/scale
        // replace it (`model.position.set …`).
        if root_transform && let Some(&r) = scene.roots.first() {
            scene.nodes[r].matrix = Mat4::IDENTITY;
        }
        let pick = Arc::new(pick_from_scene(&scene));
        let pos = three_pos(g(&pm, "pos"));
        let scale = three_pos(g(&pm, "scale"));
        let rot = three_pos(g(&pm, "rot"));
        self.new_model(name, pm, Body::Mesh(Asset { source: Source::Built(Arc::new(scene)), pick, clips: Vec::new(), model: None }), pos, rot, scale);
        Ok(())
    }

    /// The material kind primitives use in this release.
    fn primitive_kind(&self, pm: &Pm) -> tj::Kind {
        if self.v6() {
            if !g(pm, "material_type").is_empty() {
                material_kind(g(pm, "material_type"))
            } else {
                self.three.material_type.unwrap_or(tj::Kind::Basic)
            }
        } else if self.v520() {
            tj::Kind::Basic
        } else {
            tj::Kind::Standard
        }
    }

    /// A texture image for a three.js material.
    pub(crate) fn texture_image(&mut self, url: &str, scene: &mut tj::Scene, linear: bool) -> Option<usize> {
        match self.read_url(url) {
            Ok(bytes) => {
                scene.images.push(tj::Image { bytes, linear });
                Some(scene.images.len() - 1)
            }
            Err(e) => {
                // TextureLoader errors leave the map without an image.
                self.error(format!("3D texture {url}: {e:#}"));
                None
            }
        }
    }

    fn tag_obj_model_new(&mut self, pm: Pm) -> Result<()> {
        let v6 = self.v6();
        let v520 = self.v520();
        let mut pm = pm;
        // `if (pm.arg1 == 0) pm.arg1 = 1` (6.00): "" and "0" read as 0.
        if v6 {
            for a in ["arg1", "arg2", "arg3", "arg4"] {
                let v = g(&pm, a).trim().to_string();
                if v.is_empty() || crate::dom::parse_float(&v) == Some(0.) && v.chars().all(|c| c == '0' || c == '.') {
                    pm.insert(a.into(), "1".into());
                }
            }
        }
        let arg = |k: &str| crate::dom::parse_float(g(&pm, k)).unwrap_or(f64::NAN);
        let (a1, a2, a3) = (arg("arg1"), arg("arg2"), arg("arg3"));
        // 6.00 passes a fourth argument; earlier releases three.
        let a4 = if v6 { Some(arg("arg4")) } else { None };
        let legacy = !v520;
        let ty = g(&pm, "type").to_string();
        let shape = match ty.as_str() {
            "BoxGeometry" => shapes::box_geometry(a1, a2, a3, [a4.unwrap_or(1.), 1., 1.]),
            "PlaneGeometry" => shapes::plane_geometry(a1, a2, [a3, a4.unwrap_or(1.)]),
            "SphereGeometry" => {
                let segs = if legacy { [a2, a3] } else { [if a2.is_nan() { 32. } else { a2 }, if a3.is_nan() { 16. } else { a3 }] };
                shapes::sphere_geometry(a1, segs, [a4.unwrap_or(0.), 2. * PI], [0., PI], legacy)
            }
            "CylinderGeometry" => shapes::cylinder_geometry([a1, a2], a3, [a4.unwrap_or(8.), 1.], false, [0., 2. * PI], legacy),
            t => {
                self.error(format!("[obj_model_new type={t}] is not a geometry this port builds"));
                return Ok(());
            }
        };
        let kind = self.primitive_kind(&pm);
        let mut scene = tj::Scene::default();
        let texture = g(&pm, "texture").to_string();
        let mut materials = Vec::new();
        let mut base = tj::Material::new(kind);
        if !texture.is_empty() {
            if ty == "BoxGeometry" && texture.split(',').count() > 1 {
                for (i, t) in texture.split(',').enumerate() {
                    let t = if t.is_empty() && v6 { "_system/green.png" } else { t };
                    let _ = i;
                    let url = if v6 && (texture.starts_with("data:") || crate::files::is_http(&texture)) { texture.clone() } else { Self::texture_url("texture", t) };
                    let mut m = tj::Material::new(if v520 { kind } else { tj::Kind::Standard });
                    if v520 {
                        m.alpha_test = 0.5;
                        m.transparent = true;
                    }
                    // No encoding is set: sampled linearly.
                    m.map = self.texture_image(&url, &mut scene, true).map(tj::Texture::new);
                    materials.push(m);
                }
            } else {
                let url = Self::texture_url("texture", &texture);
                let mut t = self.texture_image(&url, &mut scene, !v6).map(tj::Texture::new);
                if let Some(t) = &mut t
                    && v520
                    && !g(&pm, "texture_repeat").is_empty()
                {
                    let r: Vec<f32> = g(&pm, "texture_repeat").split(',').map(|v| crate::dom::parse_int(v).map_or(f32::NAN, |i| i as f32)).collect();
                    t.repeat = [r[0], r.get(1).copied().unwrap_or(f32::NAN)];
                }
                base.map = t;
                if v520 {
                    base.alpha_test = 0.5;
                    base.transparent = true;
                } else {
                    base.alpha_test = 0.01;
                    base.transparent = true;
                }
                materials.push(base.clone());
            }
        } else {
            base.color = three_color(g(&pm, "color")).unwrap_or([0.; 3]);
            if v520 {
                base.alpha_test = 0.5;
                base.transparent = true;
            }
            materials.push(base.clone());
        }
        let side = side_of(&pm, v6);
        for m in &mut materials {
            if let Some(s) = side {
                m.side = s;
            }
        }
        if !v520 && !g(&pm, "opacity").is_empty() {
            // 5.00–5.15 read `opacity` into the material.
            for m in &mut materials {
                m.opacity = crate::dom::parse_float(g(&pm, "opacity")).unwrap_or(1.) as f32;
            }
        }
        scene.materials = materials;
        let groups: Vec<Option<usize>> = if scene.materials.len() > 1 { (0..scene.materials.len()).map(Some).collect() } else { vec![Some(0); 6] };
        scene.add_mesh(g(&pm, "name"), shape, groups);
        let name = g(&pm, "name").to_string();
        let tone = g(&pm, "tonemap") == "true";
        self.built_model(&name, pm.clone(), scene, false)?;
        if let Some(o) = self.three.objs.get_mut(&name) {
            o.tone_mapped = tone;
        }
        if next_of(&pm) {
            self.next();
        }
        Ok(())
    }

    fn tag_3d_image_new(&mut self, pm: Pm) -> Result<()> {
        let mut pm = pm;
        if g(&pm, "height").is_empty() {
            let url = Self::texture_url("texture", g(&pm, "texture"));
            let Some([w, h]) = self.image_dims(&url) else {
                // `<img>` error: continue without a model.
                self.error(format!("[3d_image_new] {url} could not be loaded"));
                self.next();
                return Ok(());
            };
            let tmp = h / w;
            if w < h && !g(&pm, "width_vertical").is_empty() {
                let wv = g(&pm, "width_vertical").to_string();
                pm.insert("width".into(), wv);
            }
            let width = crate::dom::parse_int(g(&pm, "width")).unwrap_or(0) as f64;
            pm.insert("height".into(), ((width * tmp) as i64).to_string());
        }
        for (a, k) in [("arg1", "width"), ("arg2", "height"), ("arg3", "width_seg"), ("arg4", "height_seg")] {
            let v = g(&pm, k).to_string();
            pm.insert(a.into(), v);
        }
        self.start_tag("obj_model_new", pm)
    }

    /// Natural size of an image URL (`<img>.width/height`).
    pub(crate) fn image_dims(&mut self, url: &str) -> Option<[f64; 2]> {
        if url.starts_with("data:") {
            let b = tj::data_uri(url).ok()?;
            let d = crysirror_image::encoded_dimensions_hint(&b).or_else(|| crysirror_image::decode_standard(&b).ok().map(|s| [s.width, s.height]))?;
            return Some([d[0] as f64, d[1] as f64]);
        }
        let rel = url.trim_start_matches("./");
        self.images.size(rel).map(|[w, h]| [w as f64, h as f64])
    }

    fn tag_3d_sprite_new(&mut self, pm: Pm) -> Result<()> {
        let folder = if g(&pm, "folder").is_empty() { "others/3d/sprite".to_string() } else { g(&pm, "folder").to_string() };
        let storage = g(&pm, "storage").to_string();
        let url = if storage.starts_with("data:") || crate::files::is_http(&storage) { storage.clone() } else { format!("./data/{folder}/{storage}") };
        let Some([w, h]) = self.image_dims(&url) else {
            self.error(format!("[3d_sprite_new] {url} could not be loaded"));
            if next_of(&pm) {
                self.next();
            }
            return Ok(());
        };
        let mut scene = tj::Scene::default();
        let mut m = tj::Material::new(tj::Kind::Sprite);
        m.alpha_test = 0.5;
        m.transparent = true;
        m.map = self.texture_image(&url, &mut scene, !self.v6()).map(tj::Texture::new);
        scene.materials.push(m);
        scene.add_mesh(g(&pm, "name"), shapes::plane_geometry(1., 1., [1., 1.]), vec![Some(0)]);
        let pos = three_pos(g(&pm, "pos"));
        let rot = three_pos(g(&pm, "rot"));
        let scale = if g(&pm, "scale").is_empty() {
            [w.trunc(), h.trunc(), 1.]
        } else {
            let s = three_pos(g(&pm, "scale"));
            if pm.contains_key("_load") { s } else { [w.trunc() * s[0], h.trunc() * s[1], 1.] }
        };
        let pick = Arc::new(pick_from_scene(&scene));
        let name = g(&pm, "name").to_string();
        self.new_model(&name, pm.clone(), Body::Sprite(Asset { source: Source::Built(Arc::new(scene)), pick, clips: Vec::new(), model: None }), pos, rot, scale);
        if let Some(o) = self.three.objs.get_mut(&name) {
            o.tone_mapped = g(&pm, "tonemap") == "true";
        }
        if next_of(&pm) {
            self.next();
        }
        Ok(())
    }

    fn tag_3d_sprite_mod(&mut self, pm: Pm) -> Result<()> {
        let name = g(&pm, "name").to_string();
        if !self.check_model(&name) {
            return Ok(());
        }
        self.set_trs(&name, &pm);
        if !g(&pm, "jname").is_empty() {
            let j = g(&pm, "jname").to_string();
            self.three.objs.get_mut(&name).unwrap().pm.insert("jname".into(), j);
        }
        let texture = if g(&pm, "texture").is_empty() { g(&pm, "storage").to_string() } else { g(&pm, "texture").to_string() };
        if !texture.is_empty() {
            let url = Self::texture_url("sprite", &texture);
            {
                let o = self.three.objs.get_mut(&name).unwrap();
                o.pm.insert("texture".into(), texture.clone());
                o.pm.insert("storage".into(), texture.clone());
            }
            let Some([w, h]) = self.image_dims(&url) else {
                self.error(format!("[3d_sprite_mod] {url} could not be loaded"));
                if next_of(&pm) {
                    self.next();
                }
                return Ok(());
            };
            let reload = g(&pm, "texture_reload") != "false";
            let repeat = (!reload).then(|| g(&pm, "texture_repeat").to_string());
            self.replace_texture(&name, &url, !self.v6(), repeat, reload, Some(tj::Kind::Sprite));
            if reload {
                let o = self.three.objs.get_mut(&name).unwrap();
                o.scale = [o.scale[0], o.scale[0] * h / w, 1.];
            }
            if next_of(&pm) {
                self.next();
            }
        } else if !g(&pm, "texture_repeat").is_empty() {
            let r = g(&pm, "texture_repeat").to_string();
            self.three.objs.get_mut(&name).unwrap().pm.insert("texture_repeat".into(), r.clone());
            self.set_repeat(&name, &r);
        }
        Ok(())
    }

    /// Swap the texture of a built model's materials (`texture_reload`
    /// replaces the material, otherwise only its map).
    fn replace_texture(&mut self, name: &str, url: &str, linear: bool, repeat: Option<String>, reload: bool, kind: Option<tj::Kind>) {
        let Some(scene) = self.three.objs.get(name).and_then(|o| match o.asset().map(|a| &a.source) {
            Some(Source::Built(s)) => Some((**s).clone()),
            _ => None,
        }) else {
            self.error(format!("{name}: the texture of a loaded model is not replaced"));
            return;
        };
        let mut scene = scene;
        let image = self.texture_image(url, &mut scene, linear);
        let kind = kind.unwrap_or_else(|| self.three.material_type.unwrap_or(tj::Kind::Basic));
        for m in &mut scene.materials {
            let old_repeat = m.map.as_ref().map_or([1., 1.], |t| t.repeat);
            let side = m.side;
            if reload {
                *m = tj::Material::new(kind);
                m.alpha_test = 0.5;
                m.transparent = true;
                m.side = side;
            }
            m.map = image.map(|i| {
                let mut t = tj::Texture::new(i);
                if let Some(r) = &repeat {
                    t.repeat = if r.is_empty() { old_repeat.map(|v| v.trunc()) } else { parse_repeat(r) };
                }
                t
            });
        }
        self.set_scene(name, scene);
    }

    fn set_repeat(&mut self, name: &str, r: &str) {
        let Some(Source::Built(s)) = self.three.objs.get(name).and_then(|o| o.asset()).map(|a| a.source.clone()) else { return };
        let mut scene = (*s).clone();
        for m in &mut scene.materials {
            if let Some(t) = &mut m.map {
                t.repeat = parse_repeat(r);
            }
        }
        self.set_scene(name, scene);
    }

    /// Replace a built model's scene (the World gets the new GLB).
    fn set_scene(&mut self, name: &str, scene: tj::Scene) {
        if let Some(o) = self.three.objs.get_mut(name) {
            let pick = Arc::new(pick_from_scene(&scene));
            match &mut o.body {
                Body::Mesh(a) | Body::Sprite(a) => {
                    a.source = Source::Built(Arc::new(scene));
                    a.pick = pick;
                }
                _ => {}
            }
        }
    }

    fn tag_obj_model_mod(&mut self, pm: Pm) -> Result<()> {
        let name = g(&pm, "name").to_string();
        if !self.check_model(&name) {
            return Ok(());
        }
        let v6 = self.v6();
        self.set_trs(&name, &pm);
        if !g(&pm, "jname").is_empty() {
            let j = g(&pm, "jname").to_string();
            self.three.objs.get_mut(&name).unwrap().pm.insert("jname".into(), j);
        }
        let mut folder = "texture".to_string();
        let mut texture = g(&pm, "texture").to_string();
        if !g(&pm, "storage").is_empty() {
            texture = g(&pm, "storage").to_string();
            folder = "sprite".into();
        }
        if !g(&pm, "folder").is_empty() {
            folder = g(&pm, "folder").to_string();
        }
        let kind = if v6 { self.three.material_type.unwrap_or(tj::Kind::Basic) } else { tj::Kind::Basic };
        if !g(&pm, "color").is_empty()
            && let Some(Source::Built(s)) = self.three.objs.get(&name).and_then(|o| o.asset()).map(|a| a.source.clone())
        {
            let mut scene = (*s).clone();
            let mut m = tj::Material::new(kind);
            m.color = three_color(g(&pm, "color")).unwrap_or([0.; 3]);
            m.alpha_test = 0.5;
            m.transparent = true;
            scene.materials = vec![m];
            for n in &mut scene.nodes {
                if let Some(mesh) = &mut n.mesh {
                    mesh.materials = vec![Some(0); mesh.materials.len().max(6)];
                }
            }
            self.set_scene(&name, scene);
            let c = g(&pm, "color").to_string();
            self.three.objs.get_mut(&name).unwrap().pm.insert("color".into(), c);
        }
        let side = if !g(&pm, "side").is_empty() {
            let s = g(&pm, "side").to_string();
            self.three.objs.get_mut(&name).unwrap().pm.insert("side".into(), s);
            side_of(&pm, true)
        } else if !g(&pm, "doubleside").is_empty() {
            let s = g(&pm, "doubleside").to_string();
            self.three.objs.get_mut(&name).unwrap().pm.insert("doubleside".into(), s.clone());
            Some(if s == "true" { tj::Side::Double } else { tj::Side::Front })
        } else {
            None
        };
        if let Some(side) = side
            && let Some(Source::Built(s)) = self.three.objs.get(&name).and_then(|o| o.asset()).map(|a| a.source.clone())
        {
            let mut scene = (*s).clone();
            for m in &mut scene.materials {
                m.side = side;
            }
            self.set_scene(&name, scene);
        }
        let mut next = true;
        if !texture.is_empty() {
            let multi = self.three.objs[&name].pm.get("type").is_some_and(|t| t == "BoxGeometry") && texture.split(',').count() > 1;
            {
                let o = self.three.objs.get_mut(&name).unwrap();
                o.pm.insert("texture".into(), texture.clone());
                o.pm.insert("multi".into(), if multi { "true" } else { "false" }.into());
            }
            if multi {
                if let Some(Source::Built(s)) = self.three.objs.get(&name).and_then(|o| o.asset()).map(|a| a.source.clone()) {
                    let mut scene = (*s).clone();
                    scene.images.clear();
                    scene.materials.clear();
                    for t in texture.split(',') {
                        let url = Self::texture_url("texture", t);
                        let mut m = tj::Material::new(kind);
                        m.alpha_test = 0.5;
                        m.transparent = true;
                        m.map = self.texture_image(&url, &mut scene, !v6).map(tj::Texture::new);
                        scene.materials.push(m);
                    }
                    for n in &mut scene.nodes {
                        if let Some(mesh) = &mut n.mesh {
                            mesh.materials = (0..scene.materials.len()).map(Some).collect();
                        }
                    }
                    self.set_scene(&name, scene);
                }
            } else {
                next = !v6;
                let url = Self::texture_url(&folder, &texture);
                if self.image_dims(&url).is_none() {
                    self.error(format!("[obj_model_mod] {url} could not be loaded"));
                } else {
                    let reload = g(&pm, "texture_reload") != "false";
                    let sphere = self.three.objs[&name].pm.get("_type").is_some_and(|t| t == "sphere");
                    let repeat = (!reload && !sphere).then(|| g(&pm, "texture_repeat").to_string());
                    self.replace_texture(&name, &url, !v6, repeat, reload, Some(kind));
                }
                if next_of(&pm) {
                    self.next();
                }
            }
        } else if !g(&pm, "texture_repeat").is_empty() {
            let r = g(&pm, "texture_repeat").to_string();
            self.three.objs.get_mut(&name).unwrap().pm.insert("texture_repeat".into(), r.clone());
            self.set_repeat(&name, &r);
        }
        if !g(&pm, "visible").is_empty() {
            let v = g(&pm, "visible") == "true";
            let o = self.three.objs.get_mut(&name).unwrap();
            o.opacity = if v { 1. } else { 0. };
            o.visible = v;
            o.object_visible = v;
        }
        if v6 && next_of(&pm) && next {
            self.next();
        } else if !v6 && next {
            self.next();
        }
        Ok(())
    }

    // -----------------------------------------------------------------
    // Showing, hiding, deleting.

    fn tag_3d_show(&mut self, pm: Pm) {
        let name = g(&pm, "name").to_string();
        if !self.check_model(&name) {
            return;
        }
        let v6 = self.v6();
        // `_type: "template"` models show their group's models.
        if self.three.objs[&name].pm.get("_type").is_some_and(|t| t == "template") {
            let members: Vec<String> = self.three.objs.iter().filter(|(_, o)| o.pm.get("group").is_some_and(|g| *g == name)).map(|(k, _)| k.clone()).collect();
            for m in members {
                self.show_model(&m, 1.);
            }
        }
        let mut group = g(&pm, "group").to_string();
        if matches!(self.three.objs[&name].body, Body::Sprite(_)) || g(&pm, "force_sprite") == "true" {
            group = "sprite".into();
        }
        if self.v520() && (!v6 || g(&pm, "collision") == "true") {
            let list = self.three.groups.entry(group).or_default();
            if !list.contains(&name) {
                list.push(name.clone());
            }
        }
        let parent = if !g(&pm, "group_uuid").is_empty() {
            let uuid = g(&pm, "group_uuid");
            match self.three.objs.iter().find(|(_, o)| o.uuid == uuid) {
                Some((k, _)) => Parent::Obj(k.clone()),
                None => {
                    self.error(format!("[3d_show] no object has uuid {uuid}"));
                    return;
                }
            }
        } else if v6 && g(&pm, "scene_add") != "true" {
            Parent::Root
        } else {
            Parent::Scene
        };
        self.three.objs.get_mut(&name).unwrap().parent = parent;
        self.set_trs(&name, &pm);
        // 5.00–5.15 have no `visible` and always fade in.
        let visible = pm.get("visible").is_none_or(|v| v == "true");
        if visible {
            let time = crate::dom::parse_int(g(&pm, "time")).unwrap_or(0);
            if g(&pm, "time") == "0" && self.v520() {
                let op = if v6 { crate::dom::parse_float(g(&pm, "opacity")).unwrap_or(f64::NAN) } else { self.model_pm_opacity(&name) };
                self.show_model(&name, op);
                self.next();
            } else if g(&pm, "wait") == "true" {
                self.fade_model(&name, true, time as f64, vec![Done3::Next]);
            } else {
                self.fade_model(&name, true, time as f64, vec![]);
                self.next();
            }
        } else {
            let o = self.three.objs.get_mut(&name).unwrap();
            o.opacity = 0.;
            o.visible = false;
            o.object_visible = false;
            self.next();
        }
    }

    /// 5.20 `show()`: the model's own `pm.opacity`, else 1.
    fn model_pm_opacity(&self, name: &str) -> f64 {
        match self.three.objs[name].pm.get("opacity").filter(|v| !v.is_empty()) {
            Some(v) => crate::dom::parse_float(v).unwrap_or(f64::NAN),
            None => 1.,
        }
    }

    /// `ThreeModel.show(opacity)`.
    fn show_model(&mut self, name: &str, opacity: f64) {
        if let Some(o) = self.three.objs.get_mut(name) {
            o.opacity = opacity;
            o.visible = true;
            o.object_visible = true;
        }
    }

    /// `ThreeModel.fade(direction, {duration, easing}, cb)`.
    fn fade_model(&mut self, name: &str, fade_in: bool, duration: f64, done: Vec<Done3>) {
        let now = self.now;
        let Some(o) = self.three.objs.get_mut(name) else { return };
        if fade_in {
            o.visible = true;
        }
        let (from, to) = if fade_in { (0., 1.) } else { (1., 0.) };
        o.opacity = from;
        // Upstream's default duration is 1000 when the option is 0.
        let duration = if duration == 0. { 1000. } else { duration };
        o.fade = Some(Fade3 { from, to, start: now, duration, easing: crate::anim::Easing::Linear, done });
    }

    fn tag_3d_hide(&mut self, pm: Pm) {
        let name = g(&pm, "name").to_string();
        if !self.check_model(&name) {
            return;
        }
        let time = crate::dom::parse_int(g(&pm, "time")).unwrap_or(500) as f64;
        if g(&pm, "wait") == "true" {
            self.fade_model(&name, false, time, vec![Done3::Next, Done3::SceneRemove(name.clone())]);
        } else {
            self.fade_model(&name, false, time, vec![Done3::SceneRemove(name.clone())]);
            self.next();
        }
    }

    fn tag_3d_hide_all(&mut self, pm: Pm) {
        let time = crate::dom::parse_int(g(&pm, "time")).unwrap_or(500) as f64;
        let keys: Vec<String> = self.three.models.iter().filter(|k| *k != "camera" && self.three.objs.contains_key(*k)).cloned().collect();
        if keys.is_empty() {
            self.next();
            return;
        }
        let wait = g(&pm, "wait") == "true";
        let counter = self.three.id();
        self.three.counters.insert(counter, (keys.len() as u32, vec![Done3::Next]));
        for k in &keys {
            if wait {
                self.fade_model(k, false, time, vec![Done3::SceneRemove(k.clone()), Done3::Count(counter)]);
            } else {
                self.fade_model(k, false, time, vec![Done3::SceneRemove(k.clone())]);
                // Upstream continues once per model.
                self.next();
            }
        }
    }

    fn tag_3d_delete(&mut self, pm: Pm) {
        let name = g(&pm, "name").to_string();
        if !self.check_model(&name) {
            if self.v6() && next_of(&pm) {
                self.next();
            }
            return;
        }
        self.delete_tree(&name);
        if self.three.objs.get(&name).is_some_and(|o| o.pm.get("_type").is_some_and(|t| t == "template")) {
            let members: Vec<String> = self.three.objs.iter().filter(|(_, o)| o.pm.get("group").is_some_and(|g| *g == name)).map(|(k, _)| k.clone()).collect();
            for m in members {
                self.three.objs.remove(&m);
                self.three.models.retain(|k| *k != m);
            }
        }
        if self.v6() {
            for list in self.three.groups.values_mut() {
                list.retain(|k| *k != name);
            }
        }
        self.three.objs.remove(&name);
        self.three.models.retain(|k| *k != name);
        if next_of(&pm) {
            self.next();
        }
    }

    /// Detach an object and its descendants (`obj.parent.remove(obj)`;
    /// `model.clear()`).
    fn delete_tree(&mut self, name: &str) {
        let children: Vec<String> = self.three.objs.iter().filter(|(_, o)| o.parent == Parent::Obj(name.to_string())).map(|(k, _)| k.clone()).collect();
        for c in children {
            self.delete_tree(&c);
            if let Some(o) = self.three.objs.get_mut(&c) {
                o.parent = Parent::None;
            }
            // Anonymous clones disappear with their parent.
            if !self.three.models.contains(&c) {
                self.three.objs.remove(&c);
            }
        }
        if let Some(o) = self.three.objs.get_mut(name) {
            o.parent = Parent::None;
        }
    }

    fn tag_3d_delete_all(&mut self) {
        let keys: Vec<String> = self.three.models.iter().filter(|k| *k != "camera").cloned().collect();
        for k in keys {
            // Only models found under the root group (6.00) or scene.
            let found = self.three.attached(&k);
            if !found {
                continue;
            }
            self.delete_tree(&k);
            self.three.objs.remove(&k);
            self.three.models.retain(|m| *m != k);
        }
        self.next();
    }

    // -----------------------------------------------------------------
    // Groups and clones.

    fn tag_3d_add_group(&mut self, pm: Pm) {
        let (name, group) = (g(&pm, "name").to_string(), g(&pm, "group").to_string());
        if !self.check_model(&name) || !self.check_model(&group) {
            self.next();
            return;
        }
        let key = if g(&pm, "clone") == "true" { self.clone_obj(&name) } else { name.clone() };
        if !g(&pm, "new_name").is_empty() {
            let n = g(&pm, "new_name").to_string();
            self.three.objs.get_mut(&key).unwrap().user_name = n;
        }
        self.set_trs(&key, &pm);
        self.three.objs.get_mut(&key).unwrap().parent = Parent::Obj(group);
        self.next();
    }

    /// `model.clone()`: an object outside `three.models` (with clones of
    /// its children).
    fn clone_obj(&mut self, key: &str) -> String {
        self.three.clones += 1;
        let new_key = format!("\u{1}clone{}", self.three.clones);
        let mut o = self.three.objs[key].clone();
        o.name = new_key.clone();
        o.parent = Parent::None;
        o.tweens.clear();
        o.fade = None;
        o.uuid = format!("{:08x}-three", self.three.id());
        self.three.objs.insert(new_key.clone(), o);
        let children: Vec<String> = self.three.objs.iter().filter(|(_, o)| o.parent == Parent::Obj(key.to_string())).map(|(k, _)| k.clone()).collect();
        for c in children {
            let ck = self.clone_obj(&c);
            self.three.objs.get_mut(&ck).unwrap().parent = Parent::Obj(new_key.clone());
        }
        new_key
    }

    fn tag_3d_clone(&mut self, pm: Pm) {
        let name = g(&pm, "name").to_string();
        if !self.check_model(&name) {
            return;
        }
        if self.v6() {
            // The 6.00 body assigns to an undeclared `map_type`.
            self.error("[3d_clone]: ReferenceError: map_type is not defined");
            return;
        }
        let key = self.clone_obj(&name);
        self.set_trs(&key, &pm);
        self.three.objs.get_mut(&key).unwrap().parent = Parent::Scene;
        self.next();
    }

    // -----------------------------------------------------------------
    // Tweens.

    fn tag_3d_anim(&mut self, pm: Pm) {
        let name = g(&pm, "name").to_string();
        if !self.check_model(&name) {
            return;
        }
        let v6 = self.v6();
        let mut wait = g(&pm, "wait") == "true";
        let next = next_of(&pm);
        let (passes, alternate) = if v6 {
            let looping = g(&pm, "loop");
            let dir = g(&pm, "direction");
            let lp: Option<u32> = if looping == "true" {
                wait = false;
                None
            } else {
                Some(crate::dom::parse_int(looping).unwrap_or(0).max(0) as u32)
            };
            // anime `remaining`: loop, +1 when reversed or alternate×1.
            let remaining = match lp {
                None => u32::MAX,
                Some(l) => l + u32::from(dir == "reverse" || (dir == "alternate" && l == 1)),
            };
            (remaining.max(1), dir == "alternate")
        } else {
            (1, false)
        };
        let duration = crate::dom::parse_int(g(&pm, "time")).unwrap_or(1000) as f64;
        let easing = if v6 {
            match crate::css::anime_easing(g(&pm, "effect")) {
                Some(t) => t,
                None => {
                    self.error(format!("[3d_anim] effect {} is not an anime.js easing", g(&pm, "effect")));
                    return;
                }
            }
        } else {
            match crate::anim::Easing::parse(g(&pm, "effect")) {
                crate::anim::Easing::Css(t) => t,
                crate::anim::Easing::Named(n) => crate::css::Timing::Penner(n),
                crate::anim::Easing::Linear => crate::css::Timing::Linear,
                crate::anim::Easing::Swing => crate::css::Timing::Bezier(0.25, 0.1, 0.25, 1.),
            }
        };
        let duration = match easing {
            crate::css::Timing::Anime(a) => a.duration(duration),
            _ => duration,
        };
        let mut targets: Vec<(usize, V3)> = Vec::new();
        if !g(&pm, "pos").is_empty() {
            let p = if name == "camera" && !g(&pm, "lookat").is_empty() {
                let v = self.look_point(g(&pm, "lookat"));
                [v.x as f64, v.y as f64, v.z as f64]
            } else {
                three_pos(g(&pm, "pos"))
            };
            targets.push((0, p));
        }
        if !g(&pm, "rot").is_empty() {
            targets.push((1, three_pos(g(&pm, "rot"))));
        }
        if !g(&pm, "scale").is_empty() {
            targets.push((2, three_pos(g(&pm, "scale"))));
        }
        let relative = g(&pm, "relative") == "true";
        let callback = g(&pm, "callback").to_string();
        let counter = self.three.id();
        let mut finish = Vec::new();
        if wait && next {
            finish.push(Done3::Next);
        }
        if !callback.is_empty() {
            finish.push(Done3::Callback(callback));
        }
        self.three.counters.insert(counter, (targets.len() as u32, finish));
        let now = self.now;
        let o = self.three.objs.get_mut(&name).unwrap();
        for (prop, p) in targets {
            let from = o.get(prop);
            // `pos.x || model.x`, except an explicit 0.
            let mut to: V3 = std::array::from_fn(|i| if p[i] == 0. { 0. } else if p[i].is_nan() { from[i] } else { p[i] });
            if relative && v6 {
                to = std::array::from_fn(|i| to[i] + from[i]);
            }
            if v6 {
                // One anime instance per property replaces the previous.
                o.tweens.retain(|t| t.prop != prop);
            }
            o.tweens.push(Tween3 { prop, from, to, start: now, duration, easing, passes, reversed: false, alternate, round: v6, done: vec![Done3::Count(counter)] });
        }
        if !wait && next {
            self.next();
        }
    }
}
