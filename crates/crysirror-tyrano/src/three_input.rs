// SPDX-License-Identifier: MPL-2.0
//! 3D scene input and media: clicks on 3D objects (`initEvent`), the
//! first-person controls (`[3d_fps_control]`), the gyro (mouse on a PC),
//! the debug inspectors, lights, `[3d_bg360]`, text planes, positional
//! sounds and video textures.
use crate::dom::{Action, Id};
use crate::three::{Asset, Body, Obj, Parent, Source, V3, next_of, three_pos};
use crate::three_world::{pick_from_scene, png_data_uri};
use crate::vm::{Pm, Vm, g};
use anyhow::Result;
use crysirror_asset::interchange::three as tj;
use crysirror_asset::shapes;
use crysirror_core::service::buttons as b;
use glam::{Quat, Vec3};
use std::sync::Arc;

/// A drag of `[3d_debug_camera]`/`[3d_debug_bk]` (window mouse handlers).
#[derive(Clone, Debug, Default)]
pub struct Drag {
    pub button: u8,
    pub down: bool,
    pub first: [f32; 2],
    pub first_model: [f64; 3],
    pub spot: [f32; 2],
    pub prev: [f32; 2],
    pub direction: u8,
}

/// `[3d_debug_camera]` / `[3d_debug_bk]`: the inspected model, its panel
/// and handlers (which stay after the panel closes, as upstream's do).
#[derive(Clone, Debug, Default)]
pub struct DebugCamera {
    pub name: String,
    pub rotate: bool,
    pub moving: bool,
    /// `[3d_debug_bk]`: handlers on a full-screen layer.
    pub layer: Option<Id>,
    pub panel: Option<Id>,
    pub field: Option<Id>,
    pub original: [V3; 3],
    pub drag: Drag,
    /// The tag continues when the panel closes.
    pub waiting: bool,
    pub reset_on_close: bool,
}

/// `THREE.OrbitControls` of `[3d_debug]` on the camera.
#[derive(Clone, Debug)]
pub struct Orbit {
    pub target: Vec3,
    pub saved: (Vec3, V3, Vec3),
    /// 0 none, 1 rotate, 2 dolly, 3 pan.
    pub state: u8,
    pub last: [f32; 2],
    pub panel: Option<Id>,
    pub model: String,
    pub reset_on_close: bool,
    pub original: [V3; 3],
    /// `screenSpacePanning` turned off by `G`, or while `F` is held.
    pub world_pan: bool,
    pub hold_world_pan: bool,
}

/// `THREE.TransformControls` on a model: translate (0), rotate (1) or
/// scale (2) handles drawn over everything, dragged along an axis.
#[derive(Clone, Debug)]
pub struct Gizmo {
    pub model: String,
    pub mode: u8,
    pub local: bool,
    pub size: f32,
    pub show: [bool; 3],
    pub enabled: bool,
    /// Snapping (translation 20, rotation 15°, scale 0.1); Shift turns it off.
    pub snap: bool,
    pub hover: Option<usize>,
    /// (axis, start pointer, start value of the mode's property).
    pub drag: Option<(usize, [f32; 2], V3)>,
    pub panel: Option<Id>,
    pub reset_on_close: bool,
    pub original: [V3; 3],
}

/// A `THREE.PositionalAudio`.
#[derive(Clone, Debug)]
pub struct Sound3 {
    pub channel: u32,
    pub file: String,
    /// Attached to a model (`model.add(sound)`), else at `pos`.
    pub target: Option<String>,
    pub pos: V3,
    pub volume: f64,
    pub looping: bool,
    pub ref_distance: f64,
    pub playing: bool,
}

const SOUND_CHANNEL: u32 = 300;

/// stats.js's FPS panel: 80×48, text and a 74-column graph updated each
/// second.
#[derive(Clone, Debug)]
pub struct Stats {
    pub panel: Id,
    pub text: Id,
    pub bars: Vec<Id>,
    pub values: std::collections::VecDeque<f64>,
    pub frames: u32,
    pub prev: u64,
    pub min: f64,
    pub max: f64,
}

impl Vm {
    // -----------------------------------------------------------------
    // Lights, backgrounds, text.

    pub fn tag_light_new(&mut self, name: &str, pm: Pm) {
        let num = |k: &str| crate::dom::parse_float(g(&pm, k)).unwrap_or(f64::NAN);
        let color = crate::three::css_color3(g(&pm, "color")).unwrap_or([1.; 3]);
        let n = g(&pm, "name").to_string();
        let body = if name == "3d_point_light_new" {
            // three.js r132 PointLight(color, intensity, distance, decay).
            Body::Point { color, power: num("power"), distance: num("distance"), decay: num("attenuation"), helper: g(&pm, "helper") == "true" }
        } else {
            // SpotLight(color, power, distance, π/beam_angle, bokeh,
            // attenuation), then penumbra 1 and decay 2.
            let target = g(&pm, "target_name").to_string();
            if !self.three.objs.contains_key(&target) {
                // `light.target = undefined`: the renderer throws each frame.
                self.error(format!("[3d_spot_light_new] target {target} is not in the scene (spot light without a target)"));
            }
            Body::Spot { color, power: num("power"), distance: num("distance"), angle: PI / num("beam_angle"), penumbra: 1., decay: 2., target, helper: g(&pm, "helper") == "true" }
        };
        let pos = three_pos(g(&pm, "pos"));
        let rot = three_pos(g(&pm, "rot"));
        let scale = three_pos(g(&pm, "scale"));
        self.new_model(&n, pm.clone(), body, pos, rot, scale);
        if next_of(&pm) {
            self.next();
        }
    }

    pub fn tag_3d_bg360(&mut self, pm: Pm) -> Result<()> {
        let url = Self::texture_url("texture", g(&pm, "texture"));
        let mut scene = tj::Scene::default();
        let kind = self.three.material_type.unwrap_or(tj::Kind::Basic);
        let mut m = tj::Material::new(if self.profile.at_least(6, 0) { kind } else { tj::Kind::Basic });
        let Some(image) = self.texture_image(&url, &mut scene, false) else {
            // The `<img>` never loads: the tag does not continue.
            return Ok(());
        };
        m.map = Some(tj::Texture::new(image));
        scene.materials.push(m);
        // `SphereGeometry(3500, 32, 16)` mirrored in x (seen from inside).
        let mut shape = shapes::sphere_geometry(3500., [32., 16.], [0., 2. * PI], [0., PI], false);
        mirror_x(&mut shape);
        scene.add_mesh(g(&pm, "name"), shape, vec![Some(0)]);
        let name = g(&pm, "name").to_string();
        let pick = Arc::new(pick_from_scene(&scene));
        self.new_model(&name, pm.clone(), Body::Mesh(Asset { source: Source::Built(Arc::new(scene)), pick, clips: Vec::new(), model: None }), [0.; 3], [0.; 3], [1.; 3]);
        if next_of(&pm) {
            self.next();
        }
        Ok(())
    }

    /// `[3d_text_new]` (6.00: a canvas measured to the text, shown as
    /// `[3d_image_new]`/`[3d_sprite_new]`), `[3d_text_mod]`, and the older
    /// fixed 1500×100 canvas (`_old`, the 5.20 tags).
    pub fn tag_3d_text(&mut self, name: &str, pm: Pm) -> Result<()> {
        let v6 = self.profile.at_least(6, 0);
        let old = name.ends_with("_old") || !v6;
        let modify = name.starts_with("3d_text_mod");
        let mut pm = pm;
        if modify {
            let n = g(&pm, "name").to_string();
            if !self.three.is_model(&n) {
                if v6 && !old {
                    self.next();
                }
                return Ok(());
            }
            if !old {
                // 6.00: delete, create again, show.
                let o = &self.three.objs[&n];
                let (p, r, s) = (o.pos, o.rot, o.scale);
                pm.insert("pos".into(), format!("{},{},{}", p[0], p[1], p[2]));
                pm.insert("rot".into(), format!("{},{},{}", r[0], r[1], r[2]));
                pm.insert("scale".into(), format!("{},{},{}", s[0], s[1], s[2]));
                let mut del = Pm::new();
                del.insert("name".into(), n.clone());
                del.insert("next".into(), "false".into());
                self.start_tag("3d_delete", del)?;
                pm.insert("_then_show".into(), "true".into());
                return self.begin_text(pm, false);
            }
            self.set_trs(&n, &pm);
            let o = self.three.objs.get_mut(&n).unwrap();
            if !g(&pm, "jname").is_empty() {
                o.pm.insert("jname".into(), g(&pm, "jname").into());
            }
            if g(&pm, "size").is_empty() {
                let s = o.pm.get("size").cloned().unwrap_or_default();
                pm.insert("size".into(), s);
            } else {
                o.pm.insert("size".into(), g(&pm, "size").into());
                let t = o.pm.get("text").cloned().unwrap_or_default();
                pm.insert("text".into(), t);
            }
            if g(&pm, "color").is_empty() && g(&pm, "text").is_empty() {
                if next_of(&pm) {
                    self.next();
                }
                return Ok(());
            }
            for k in ["color", "text"] {
                if g(&pm, k).is_empty() {
                    let v = o.pm.get(k).cloned().unwrap_or_default();
                    pm.insert(k.into(), v);
                } else {
                    o.pm.insert(k.into(), g(&pm, k).into());
                }
            }
            let sprite = o.pm.get("sprite").is_some_and(|s| s == "true");
            pm.insert("sprite".into(), if sprite { "true" } else { "false" }.into());
            pm.insert("_modify".into(), "true".into());
            return self.begin_text(pm, true);
        }
        if old && v6 && g(&pm, "sprite") != "true" {
            // `THREE[three.material_type]` reads `three` before its `var`.
            self.error(format!("[{name}]: TypeError (three is undefined) in the plane branch"));
            return Ok(());
        }
        self.begin_text(pm, old)
    }

    /// Start rasterizing a text canvas; the tag continues when it is ready.
    fn begin_text(&mut self, pm: Pm, old: bool) -> Result<()> {
        let text = g(&pm, "text").to_string();
        let size = crate::dom::parse_int(g(&pm, "size")).unwrap_or(42).clamp(1, 512) as f32;
        let face = if old { "sans-serif".to_string() } else { g(&pm, "face").to_string() };
        let alias = self.font_alias(&face);
        let Some(fonts) = self.fonts.clone() else {
            self.error("3D text: no font library");
            return Ok(());
        };
        let Some(images) = self.images.meta.clone() else {
            self.error("3D text: no image service");
            return Ok(());
        };
        let advance = |c: char| fonts.metrics(&alias, size, c).map_or(size * 0.5, |m| m.advance);
        let width = |s: &str| s.chars().map(advance).sum::<f32>();
        let ascent = fonts.metrics(&alias, size, 'M').map_or(size * 0.8, |m| m.ascent);
        let (canvas, origin, lines): ([u32; 2], [f32; 2], Vec<String>) = if old {
            let w = crate::dom::parse_int(g(&pm, "canvas_width")).unwrap_or(1500).max(1) as u32;
            let h = crate::dom::parse_int(g(&pm, "canvas_height")).unwrap_or(100).max(1) as u32;
            // Centred; the baseline at h/2 + ink ascent / 2.
            ([w, h], [(w as f32 - width(&text)) / 2., h as f32 / 2. + ascent * 0.9 / 2.], vec![text.clone()])
        } else {
            let lines: Vec<String> = text.split('\n').map(String::from).collect();
            let w = lines.iter().map(|l| width(l)).fold(0f32, f32::max).ceil().max(1.) as u32;
            let h = lines.len() as u32 * size as u32 + 50;
            // `textBaseline: top`, each line the whole text again, a
            // "line height" of the widest character.
            ([w, h], [0., ascent], lines)
        };
        let line_height = text.chars().map(advance).fold(2f32, f32::max);
        let mut glyphs = Vec::new();
        for (i, _) in lines.iter().enumerate() {
            let mut x = origin[0];
            let y = origin[1] + line_height * i as f32;
            for c in text.chars() {
                let a = advance(c);
                if let Ok(id) = fonts.glyph_id(&alias, c) {
                    glyphs.push(crysirror_core::service::Glyph { glyph_id: id, x_26_6: (x * 64.) as i32, y_26_6: (y * 64.) as i32, advance_26_6: (a * 64.) as i32 });
                }
                x += a;
            }
        }
        let job = images.begin_glyph_image(crysirror_core::image_processing::GlyphImageSpec { font: alias, size: size as u16, canvas: [canvas[0].min(8192), canvas[1].min(8192)], glyphs });
        match job {
            Ok(j) => {
                let mut pm = pm;
                pm.insert("_old".into(), if old { "true" } else { "false" }.into());
                self.three.text_job = Some((j, pm, canvas));
                self.wait = crate::vm::Wait::Time(u64::MAX);
            }
            Err(e) => self.error(format!("3D text: {e}")),
        }
        Ok(())
    }

    /// Finish a text canvas: a plane (or sprite) with its picture.
    fn finish_text(&mut self, rgba: Vec<u8>, pm: Pm, canvas: [u32; 2]) -> Result<()> {
        self.wait = crate::vm::Wait::None;
        let color = crate::three::css_color3(if g(&pm, "color").is_empty() { "black" } else { g(&pm, "color") }).unwrap_or([0.; 3]);
        let mut px = rgba;
        for p in px.chunks_exact_mut(4) {
            let a = p[3];
            p[0] = (color[0] * 255.) as u8;
            p[1] = (color[1] * 255.) as u8;
            p[2] = (color[2] * 255.) as u8;
            p[3] = a;
        }
        let uri = png_data_uri(canvas[0], canvas[1], px);
        let old = g(&pm, "_old") == "true";
        let name = g(&pm, "name").to_string();
        if old {
            let sprite = g(&pm, "sprite") == "true";
            let mut scene = tj::Scene::default();
            let mut m = tj::Material::new(if sprite { tj::Kind::Sprite } else { tj::Kind::Basic });
            m.transparent = true;
            m.alpha_test = if sprite && g(&pm, "_modify") != "true" { 0.01 } else { 0.5 };
            if !sprite {
                m.side = tj::Side::Double;
            }
            scene.images.push(tj::Image { bytes: tj::data_uri(&uri)?, linear: true });
            m.map = Some(tj::Texture::new(0));
            scene.materials.push(m);
            if g(&pm, "_modify") == "true" {
                if let Some(o) = self.three.objs.get_mut(&name)
                    && let Body::Mesh(a) | Body::Sprite(a) = &mut o.body
                    && let Source::Built(s) = &a.source
                {
                    let mut s2 = (**s).clone();
                    s2.images = scene.images;
                    s2.materials = scene.materials;
                    a.pick = Arc::new(pick_from_scene(&s2));
                    a.source = Source::Built(Arc::new(s2));
                }
            } else {
                let w = crate::dom::parse_float(g(&pm, "width")).unwrap_or(f64::NAN);
                let h = crate::dom::parse_float(g(&pm, "height")).unwrap_or(f64::NAN);
                let shape = if sprite { shapes::plane_geometry(1., 1., [1., 1.]) } else { shapes::plane_geometry(w, h, [1., 1.]) };
                scene.add_mesh(&name, shape, vec![Some(0)]);
                let pos = three_pos(g(&pm, "pos"));
                let rot = three_pos(g(&pm, "rot"));
                let s = three_pos(g(&pm, "scale"));
                let scale = [s[0], s[1] * canvas[1] as f64 / canvas[0] as f64, s[2]];
                let pick = Arc::new(pick_from_scene(&scene));
                let asset = Asset { source: Source::Built(Arc::new(scene)), pick, clips: Vec::new(), model: None };
                self.new_model(&name, pm.clone(), if sprite { Body::Sprite(asset) } else { Body::Mesh(asset) }, pos, rot, scale);
            }
            if next_of(&pm) {
                self.next();
            }
            return Ok(());
        }
        let mut p = Pm::new();
        for k in ["name", "pos", "rot", "scale"] {
            p.insert(k.into(), g(&pm, k).into());
        }
        p.insert("texture".into(), uri.clone());
        p.insert("side".into(), "double".into());
        p.insert("width".into(), "300".into());
        p.insert("next".into(), if g(&pm, "_then_show") == "true" || !next_of(&pm) { "false" } else { "true" }.into());
        if g(&pm, "sprite") == "true" {
            p.insert("storage".into(), uri);
            self.start_tag("3d_sprite_new", p)?;
        } else {
            self.start_tag("3d_image_new", p)?;
        }
        // The new model keeps the text tag's parameters.
        if let Some(o) = self.three.objs.get_mut(&name) {
            for (k, v) in &pm {
                if !k.starts_with('_') {
                    o.pm.entry(k.clone()).or_insert_with(|| v.clone());
                }
            }
        }
        if g(&pm, "_then_show") == "true" {
            let mut s = Pm::new();
            s.insert("name".into(), name);
            self.start_tag("3d_show", s)?;
            // `startTags` continues, and `[3d_text_mod]` continued already.
        }
        Ok(())
    }

    // -----------------------------------------------------------------
    // Input tags.

    pub fn exec_three_input(&mut self, name: &str, pm: Pm) -> Result<()> {
        match name {
            "3d_gyro" => {
                let cam = self.three.objs.get("camera").map(|c| (c.rot, c.pos)).unwrap_or_default();
                let gy = &mut self.three.stat.gyro;
                gy.pm = pm.clone();
                gy.base = [cam.0[0], cam.0[1], cam.1[0], cam.1[1]];
                // The first mouse move sets the mode.
                gy.mode = 0;
                self.three.gyro_listening = true;
                if next_of(&pm) {
                    self.next();
                }
            }
            "3d_gyro_stop" => {
                self.three.stat.gyro.mode = 0;
                self.next();
            }
            "3d_debug_camera" | "3d_debug_bk" => {
                let n = g(&pm, "name").to_string();
                let Some(o) = self.three.objs.get(&n) else {
                    self.error(format!("[{name}] {n} is not defined"));
                    return Ok(());
                };
                let original = [o.pos, o.rot, o.scale];
                let bk = name == "3d_debug_bk";
                let panel = self.debug_panel(g(&pm, "button_text"), g(&pm, "menu") == "true", bk, false);
                let layer = bk.then(|| {
                    let l = self.dom.create(crate::dom::Kind::Div);
                    self.dom.add_class(l, "three_debug_layer");
                    let [w, h] = self.size;
                    let st = self.dom.style(l);
                    st.position = Some(crate::dom::Position::Absolute);
                    st.left = Some(0.);
                    st.top = Some(0.);
                    st.width = Some(w);
                    st.height = Some(h);
                    st.z_index = Some(9_999_999);
                    let root = self.dom.root;
                    self.dom.append(root, l);
                    l
                });
                let waiting = bk || g(&pm, "menu_close") != "false";
                if !bk && g(&pm, "menu_close") == "false" {
                    self.dom.style(panel.0).display = false;
                    self.next();
                }
                if self.three.stat.fps.active {
                    self.three.stat.start_event = true;
                    self.stat.is_strong_stop = true;
                }
                self.three.debug_camera = Some(DebugCamera {
                    name: n,
                    rotate: bk || g(&pm, "rotate") == "true",
                    moving: bk || g(&pm, "move") == "true",
                    layer,
                    panel: Some(panel.0),
                    field: panel.1,
                    original,
                    drag: Drag::default(),
                    waiting,
                    reset_on_close: g(&pm, "reset") == "true",
                });
                if bk {
                    self.debug_field_update();
                }
            }
            "3d_debug" => {
                let n = g(&pm, "name").to_string();
                let Some(o) = self.three.objs.get(&n) else {
                    self.error(format!("[3d_debug] {n} is not defined"));
                    return Ok(());
                };
                let original = [o.pos, o.rot, o.scale];
                let panel = self.debug_panel(g(&pm, "button_text"), g(&pm, "menu") == "true", true, true);
                self.three.gizmo = Some(Gizmo { model: n.clone(), mode: 0, local: false, size: 1.5, show: [true; 3], enabled: true, snap: true, hover: None, drag: None, panel: Some(panel.0), reset_on_close: g(&pm, "reset") == "true", original });
                self.three.gizmo_keys = true;
                let cam = self.three.objs.get("camera").cloned();
                let saved = cam.map_or((Vec3::ZERO, [0.; 3], Vec3::ZERO), |c| (Vec3::new(c.pos[0] as f32, c.pos[1] as f32, c.pos[2] as f32), c.rot, Vec3::ZERO));
                let keep = self.three.orbit.as_ref().map(|o| (o.target, o.saved));
                let (target, saved) = keep.unwrap_or((Vec3::ZERO, saved));
                if g(&pm, "orbit") == "true" || self.three.orbit.is_some() {
                    self.three.orbit = Some(Orbit { target, saved, state: 0, last: [0.; 2], panel: None, model: n, reset_on_close: false, original, world_pan: false, hold_world_pan: false });
                }
            }
            "fps_control_start" | "fps_control_stop" => {
                self.three.stat.fps.active = name == "fps_control_start";
                self.next();
            }
            "3d_fps_control" => {
                self.three.stat.fps.keys = true;
                if g(&pm, "joystick") == "true" {
                    self.three_report("[3d_fps_control joystick=true]: the on-screen joystick is not drawn (keys move)".into());
                }
                if !g(&pm, "camera_pos_y").is_empty() {
                    self.three.stat.fps.camera_pos_y = crate::dom::parse_float(g(&pm, "camera_pos_y")).unwrap_or(f64::NAN);
                }
                self.three.stat.fps.active = true;
                self.next();
            }
            _ => self.unimplemented(name),
        }
        Ok(())
    }

    /// The white panel of the inspectors: (panel, text field).
    fn debug_panel(&mut self, text: &str, menu: bool, object: bool, orbit_menu: bool) -> (Id, Option<Id>) {
        let cls = if object { "area_three_debug area_three_debug_object" } else { "area_three_debug" };
        let html = format!("<div class='{cls}' style='position:absolute;padding:10px;opacity:0.8;background-color:white;left:0px;top:0px'><button style='cursor:pointer'><span>{}</span></button></div>", text.replace('&', "&amp;").replace('<', "&lt;"));
        let root = self.dom.root;
        let before = self.dom.node(root).children.len();
        self.append_html(root, &html);
        let panel = self.dom.node(root).children.get(before).copied().unwrap_or(root);
        self.dom.style(panel).z_index = Some(9_999_999_999);
        let button = self.dom.descendants(panel).into_iter().find(|n| crysirror_html::style::tag_of(self.dom.node(*n)) == "button");
        if let Some(bt) = button {
            self.dom.node_mut(bt).action = Some(Action::System("three:close".into()));
        }
        let mut field = None;
        if menu {
            let extra = if orbit_menu {
                "<span>｜</span><input type='button' value='位置' /><input type='button' value='回転' /><input type='button' value='スケール' /><input type='button' value='ズームリセット' />"
            } else {
                "<span style='font-size:10px'>｜</span><input type='button' value='コピー' /><input type='button' value='リセット' /><div style='padding:5px'><input type='text' style='width:320px' /></div>"
            };
            self.append_html(panel, extra);
            for n in self.dom.descendants(panel) {
                let node = self.dom.node(n);
                if crysirror_html::style::tag_of(node) != "input" {
                    continue;
                }
                let what = match node.attrs.get("value").map(String::as_str) {
                    Some("コピー") => "three:copy",
                    Some("リセット") => "three:reset",
                    Some("ズームリセット") => "three:orbit_reset",
                    Some("位置") => "three:gizmo_translate",
                    Some("回転") => "three:gizmo_rotate",
                    Some("スケール") => "three:gizmo_scale",
                    _ => {
                        if node.attrs.get("type").is_some_and(|t| t == "text") {
                            field = Some(n);
                        }
                        continue;
                    }
                };
                self.dom.node_mut(n).action = Some(Action::System(what.into()));
            }
        }
        (panel, field)
    }

    /// Panel buttons (`three:*`).
    pub fn three_click(&mut self, what: &str) -> Result<()> {
        match what {
            "three:close" => {
                if let Some(d) = self.three.debug_camera.as_mut().filter(|d| d.panel.is_some_and(|p| self.dom.alive(p))) {
                    let (panel, layer, waiting, reset, name, original) = (d.panel.take(), d.layer.take(), d.waiting, d.reset_on_close, d.name.clone(), d.original);
                    d.waiting = false;
                    if let Some(p) = panel {
                        self.dom.remove(p);
                    }
                    if let Some(l) = layer.filter(|l| self.dom.alive(*l)) {
                        self.dom.remove(l);
                        // The `[3d_debug_bk]` handlers go with its layer.
                        self.three.debug_camera = None;
                    }
                    if reset {
                        self.reset_model(&name, original);
                    }
                    if waiting {
                        self.next();
                    }
                } else if let Some(gz) = self.three.gizmo.take().filter(|g| g.panel.is_some_and(|p| self.dom.alive(p))) {
                    // `control.detach(); control.dispose()`; the orbit stays.
                    if let Some(p) = gz.panel {
                        self.dom.remove(p);
                    }
                    if gz.reset_on_close {
                        self.reset_model(&gz.model, gz.original);
                    }
                    self.next();
                }
            }
            "three:reset" => {
                if let Some(d) = self.three.debug_camera.clone() {
                    self.reset_model(&d.name, d.original);
                }
            }
            "three:copy" => {
                self.debug_field_update();
                self.note("3D inspector: copy (the field holds pos/rot/scale; there is no clipboard)");
            }
            "three:gizmo_translate" | "three:gizmo_rotate" | "three:gizmo_scale" => {
                if let Some(gz) = self.three.gizmo.as_mut() {
                    gz.mode = match what {
                        "three:gizmo_translate" => 0,
                        "three:gizmo_rotate" => 1,
                        _ => 2,
                    };
                }
            }
            "three:orbit_reset" => {
                if let Some(o) = self.three.orbit.clone() {
                    let cam = self.three.objs.get_mut("camera").unwrap();
                    cam.pos = [o.saved.0.x as f64, o.saved.0.y as f64, o.saved.0.z as f64];
                    cam.rot = o.saved.1;
                    self.three.orbit.as_mut().unwrap().target = Vec3::ZERO;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn reset_model(&mut self, name: &str, v: [V3; 3]) {
        if let Some(o) = self.three.objs.get_mut(name) {
            o.pos = v[0];
            o.rot = v[1];
            o.scale = v[2];
        }
    }

    /// The inspector's text: `pos="…" rot="…" scale="…"` (`$.orgFloor`).
    fn debug_field_update(&mut self) {
        let Some(d) = self.three.debug_camera.clone() else { return };
        let Some(o) = self.three.objs.get(&d.name) else { return };
        let fl = |v: f64| (v * 100.).floor() / 100.;
        let pos = if d.layer.is_some() { format!("{},{},{}", fl(o.pos[0]), fl(o.pos[1]), fl(o.pos[2])) } else { format!("{},{},{}", o.pos[0], o.pos[1], o.pos[2]) };
        let msg = format!("pos=\"{pos}\" rot=\"{},{},{}\" scale=\"{},{},{}\" ", fl(o.rot[0]), fl(o.rot[1]), fl(o.rot[2]), fl(o.scale[0]), fl(o.scale[1]), fl(o.scale[2]));
        if let Some(f) = d.field.filter(|f| self.dom.alive(*f)) {
            self.dom.set_value(f, &msg);
        }
    }

    /// `new Stats(); showPanel(0); document.body.appendChild(stats.dom)`.
    pub(crate) fn stats_panel(&mut self) {
        let mut html = String::from("<div style='position:fixed;top:0px;left:0px;cursor:pointer;opacity:0.9;width:80px;height:48px;background-color:#000022'><div style='position:absolute;left:3px;top:2px;font:bold 9px Helvetica,Arial,sans-serif;color:#00ffff;white-space:nowrap'>0 FPS (0-0)</div><div style='position:absolute;left:3px;top:15px;width:74px;height:30px;background-color:#00ffff;opacity:0.9'>");
        for i in 0..74 {
            html.push_str(&format!("<div style='position:absolute;left:{i}px;top:0px;width:1px;height:30px;background-color:#000022'></div>"));
        }
        html.push_str("</div></div>");
        let root = self.dom.root;
        let before = self.dom.node(root).children.len();
        self.append_html(root, &html);
        let Some(&panel) = self.dom.node(root).children.get(before) else { return };
        self.dom.style(panel).z_index = Some(10000);
        let kids = self.dom.node(panel).children.clone();
        let (Some(&text), Some(&graph)) = (kids.first(), kids.get(1)) else { return };
        let bars = self.dom.node(graph).children.clone();
        self.three.stats = Some(Stats { panel, text, bars, values: std::collections::VecDeque::new(), frames: 0, prev: self.now, min: f64::INFINITY, max: 0. });
    }

    /// One rendered 3D frame (`stats.begin/end` around `renderer.render`).
    pub fn stats_frame(&mut self) {
        let now = self.now;
        let Some(st) = self.three.stats.as_mut() else { return };
        st.frames += 1;
        if now < st.prev + 1000 {
            return;
        }
        let fps = st.frames as f64 * 1000. / (now - st.prev) as f64;
        st.prev = now;
        st.frames = 0;
        st.min = st.min.min(fps);
        st.max = st.max.max(fps);
        st.values.push_back(fps);
        while st.values.len() > 74 {
            st.values.pop_front();
        }
        let st = st.clone();
        if !self.dom.alive(st.panel) {
            return;
        }
        self.set_ptext(st.text, &format!("{} FPS ({}-{})", fps.round(), st.min.round(), st.max.round()));
        // The empty (background) part of each column above its value, of 100.
        let n = st.values.len();
        for (i, b) in st.bars.iter().enumerate() {
            let v = if i + n >= 74 { st.values[i + n - 74] } else { 0. };
            let empty = ((1. - (v / 100.).min(1.)) * 30.).round() as f32;
            self.dom.style(*b).height = Some(empty);
        }
    }

    // -----------------------------------------------------------------
    // Mouse and keys.

    /// Host pointer and buttons for the 3D scene, before the page's own
    /// handling: canvas events, inspectors, orbit, gyro.
    pub fn three_pointer(&mut self, x: f32, y: f32, down: u64, prev: u64, moved: bool) -> Result<()> {
        if !self.three.stat.is_load {
            return Ok(());
        }
        let pressed = down & !prev;
        let released = prev & !down;
        let buttons = [(b::MOUSE_LEFT, 0u8), (b::MOUSE_MIDDLE, 1), (b::MOUSE_RIGHT, 2)];
        let on_canvas = self.three.canvas.is_some_and(|c| {
            let hits = self.hits.borrow();
            crysirror_html::layout::hit(&hits, x, y) == Some(c)
        });
        // Gyro: mouse moves over the game (PC).
        if moved && self.three.gyro_listening {
            self.gyro_move(x, y);
        }
        // Debug inspectors (window handlers; `[3d_debug_bk]` on its layer).
        if self.three.debug_camera.is_some() {
            let on_layer = self.three.debug_camera.as_ref().and_then(|d| d.layer).is_none_or(|l| {
                let hits = self.hits.borrow();
                let top = crysirror_html::layout::hit(&hits, x, y);
                top == Some(l)
            });
            if on_layer {
                for (bit, button) in buttons {
                    if pressed & bit != 0 {
                        self.debug_down(x, y, button);
                    }
                }
                if moved {
                    self.debug_move(x, y);
                }
                for (bit, _) in buttons {
                    if released & bit != 0 {
                        self.debug_up(x, y)?;
                    }
                }
            }
        }
        // The gizmo takes the press first and holds the orbit while dragging.
        let gizmo_drag = self.three.gizmo.is_some() && self.gizmo_input(x, y, down, pressed, released, moved, on_canvas);
        if self.three.orbit.is_some() && !gizmo_drag {
            self.orbit_input(x, y, down, pressed, released, on_canvas);
        }
        if !on_canvas && pressed == 0 && released == 0 {
            return Ok(());
        }
        let v6 = self.profile.at_least(6, 0);
        let v520 = self.profile.at_least(5, 20);
        if v6 {
            for (bit, button) in buttons {
                if pressed & bit != 0 && on_canvas {
                    self.canvas_down(x, y, button);
                }
            }
            if released & (b::MOUSE_LEFT | b::MOUSE_RIGHT | b::MOUSE_MIDDLE) != 0 && on_canvas {
                self.canvas_up(x, y)?;
            }
        } else if v520 {
            if (released & b::MOUSE_LEFT != 0 || pressed & b::MOUSE_RIGHT != 0) && on_canvas {
                self.canvas_click_520(x, y, pressed & b::MOUSE_RIGHT != 0)?;
            }
        } else if released & b::MOUSE_LEFT != 0 && on_canvas {
            self.canvas_click_515(x, y)?;
        }
        Ok(())
    }

    /// `clientX / innerWidth · 2 − 1`: the game frame is fitted and centred
    /// in the window, and upstream divides window coordinates by the
    /// window's size.
    fn ndc(&self, x: f32, y: f32) -> [f32; 2] {
        let [w, h] = self.size;
        let [ww, wh] = self.three.window.unwrap_or([w, h]);
        let s = (ww / w).min(wh / h);
        let (cx, cy) = ((ww - w * s) / 2. + x * s, (wh - h * s) / 2. + y * s);
        [cx / ww * 2. - 1., -(cy / wh) * 2. + 1.]
    }

    /// The `userData.name` a hit reports (`event_name` first when asked).
    fn hit_name(&self, key: &str) -> String {
        self.three.objs.get(key).map_or_else(String::new, |o: &Obj| o.user_name.clone())
    }

    /// 6.00 `mousedown`: the hold for the `mouseup` that fires.
    fn canvas_down(&mut self, x: f32, y: f32, button: u8) {
        let Some((o, d)) = self.camera_ray(self.ndc(x, y)) else { return };
        let hits = self.three_intersect(o, d, f32::INFINITY, None);
        let mut name = String::new();
        let mut distance = -1f32;
        for (dist, key, node) in &hits {
            name = self.hit_name(key);
            // The object's parent hidden: no event at all.
            let parent_hidden = if node.parent_visible {
                match &self.three.objs[key].parent {
                    Parent::Obj(p) => self.three.objs.get(p).is_some_and(|p| !p.object_visible),
                    _ => false,
                }
            } else {
                true
            };
            if parent_hidden {
                return;
            }
            distance = *dist;
            if button == 2 {
                if self.three.evt.contains_key(&format!("{name}contextmenu")) {
                    name.push_str("contextmenu");
                    break;
                }
            } else {
                if let Some(e) = &node.event_name {
                    name = e.clone();
                }
                if self.three.evt.contains_key(&name) {
                    break;
                }
            }
            name = format!("evt_{}", node.uuid);
            if self.three.evt.contains_key(&name) {
                break;
            }
        }
        if self.stat.is_strong_stop
            && let Some(ev) = self.three.evt.get(&name).cloned()
        {
            if !self.three.stat.start_event {
                return;
            }
            if !g(&ev, "ground").is_empty() && g(&ev, "ground") != self.three.stat.fps.ground {
                return;
            }
            if !matches!(g(&ev, "mode"), "click" | "contextmenu") {
                return;
            }
            if !g(&ev, "distance").is_empty() && crate::dom::parse_float(g(&ev, "distance")).is_some_and(|m| (m as f32) < distance) {
                return;
            }
            self.three.hold = Some((g(&ev, "type").to_string(), name, [x, y], self.now));
        }
    }

    /// 6.00 `mouseup`: fire a hold within 10 px and 500 ms.
    fn canvas_up(&mut self, x: f32, y: f32) -> Result<()> {
        let Some((ty, name, at, time)) = self.three.hold.take() else { return Ok(()) };
        if (at[0] - x).abs() > 10. || (at[1] - y).abs() > 10. || self.now.saturating_sub(time) > 500 {
            return Ok(());
        }
        self.fire_event(&ty, &name, true)
    }

    /// Run an event (`jump` or `eval`) with `f.eventUserData`.
    fn fire_event(&mut self, ty: &str, name: &str, show_event_layer: bool) -> Result<()> {
        let Some(ev) = self.three.evt.get(name).cloned() else { return Ok(()) };
        let data = serde_json::to_string(&ev)?;
        match ty {
            "jump" => {
                if show_event_layer {
                    self.stage_show_event_layer();
                }
                self.eval_script(&format!("TYRANO.kag.stat.f[\"eventUserData\"] = {data};"));
                self.start_tag("jump", ev)?;
            }
            "eval" => {
                self.eval_script(&format!("TYRANO.kag.stat.f[\"eventUserData\"] = {data};"));
                self.eval_script(g(&ev, "exp"));
            }
            _ => {}
        }
        self.run()
    }

    /// 5.20 `click`/`contextmenu`.
    fn canvas_click_520(&mut self, x: f32, y: f32, context: bool) -> Result<()> {
        let Some((o, d)) = self.camera_ray(self.ndc(x, y)) else { return Ok(()) };
        let hits = self.three_intersect(o, d, f32::INFINITY, None);
        let mut name = String::new();
        let mut distance = -1f32;
        for (dist, key, node) in &hits {
            name = self.hit_name(key);
            distance = *dist;
            if context {
                if self.three.evt.contains_key(&format!("{name}contextmenu")) {
                    name.push_str("contextmenu");
                    break;
                }
            } else if self.three.evt.contains_key(&name) {
                break;
            }
            name = format!("evt_{}", node.uuid);
            if self.three.evt.contains_key(&name) {
                break;
            }
        }
        if !self.stat.is_strong_stop {
            return Ok(());
        }
        let Some(ev) = self.three.evt.get(&name).cloned() else { return Ok(()) };
        if !self.three.stat.start_event
            || (!g(&ev, "ground").is_empty() && g(&ev, "ground") != self.three.stat.fps.ground)
            || !matches!(g(&ev, "mode"), "click" | "contextmenu")
            || (!g(&ev, "distance").is_empty() && crate::dom::parse_float(g(&ev, "distance")).is_some_and(|m| (m as f32) < distance))
        {
            return Ok(());
        }
        let ty = g(&ev, "type").to_string();
        self.fire_event(&ty, &name, true)
    }

    /// 5.00–5.15 `click`: the nearest object's name.
    fn canvas_click_515(&mut self, x: f32, y: f32) -> Result<()> {
        let Some((o, d)) = self.camera_ray(self.ndc(x, y)) else { return Ok(()) };
        let hits = self.three_intersect(o, d, f32::INFINITY, None);
        let Some((_, key, _)) = hits.first() else { return Ok(()) };
        let name = self.hit_name(key);
        if self.stat.is_strong_stop
            && let Some(ev) = self.three.evt.get(&name).cloned()
        {
            // `cancelWeakStop`, then `[jump]` with the event's parameters.
            self.stat.is_stop = false;
            self.start_tag("jump", ev)?;
            self.run()?;
        }
        Ok(())
    }

    fn debug_down(&mut self, x: f32, y: f32, button: u8) {
        let stop = self.three.stat.fps.stop_eye_move;
        let Some(d) = self.three.debug_camera.as_mut() else { return };
        let Some(o) = self.three.objs.get(&d.name) else { return };
        let bk = d.layer.is_some();
        if !bk && stop {
            return;
        }
        let dr = &mut d.drag;
        match button {
            0 if bk || d.rotate => {
                dr.first = [x, y];
                dr.first_model = o.rot;
            }
            1 if bk || d.moving => {
                dr.first = [dr.first[0], y];
                dr.first_model = o.pos;
            }
            2 if bk || d.moving => {
                dr.first = [x, y];
                dr.first_model = o.pos;
            }
            _ => {
                dr.down = false;
                return;
            }
        }
        dr.button = button;
        dr.down = true;
        dr.prev = [x, y];
    }

    fn debug_move(&mut self, x: f32, y: f32) {
        if self.three.stat.fps.move_trans_control {
            return;
        }
        let Some(d) = self.three.debug_camera.as_mut() else { return };
        if !d.drag.down {
            return;
        }
        let bk = d.layer.is_some();
        let name = d.name.clone();
        let mut dr = d.drag.clone();
        if !bk {
            self.three.stat.start_event = false;
        }
        let Some(o) = self.three.objs.get_mut(&name) else { return };
        let translate = |o: &mut Obj, axis: Vec3, dist: f64| {
            let v = o.quat() * axis * dist as f32;
            o.pos = [o.pos[0] + v.x as f64, o.pos[1] + v.y as f64, o.pos[2] + v.z as f64];
        };
        let rotate = |o: &mut Obj, axis: Vec3, angle: f64| {
            let q = o.quat() * Quat::from_axis_angle(axis, angle as f32);
            o.rot = crate::three::euler_of(q, o.yxz);
        };
        match dr.button {
            0 if !bk => {
                o.rot[1] = dr.first_model[1] + (dr.first[0] - x) as f64 * 0.005;
                o.rot[0] = dr.first_model[0] + (dr.first[1] - y) as f64 * 0.005;
            }
            0 => {
                let md = [dr.prev[0] - x, dr.prev[1] - y];
                if dr.direction == 0 {
                    if (dr.first[0] - x).abs() > 5. {
                        dr.direction = 2;
                    } else if (dr.first[1] - y).abs() > 5. {
                        dr.direction = 1;
                    }
                } else {
                    if dr.direction == 1 {
                        rotate(o, Vec3::X, md[1] as f64 * 0.01 * -1.);
                        if md[0].abs() > md[1].abs() {
                            dr.direction = 0;
                            dr.first = [x, y];
                        }
                    } else {
                        rotate(o, Vec3::Y, md[0] as f64 * 0.01 * -1.);
                        if md[1].abs() > md[0].abs() {
                            dr.direction = 0;
                            dr.first = [x, y];
                        }
                    }
                    dr.prev = [x, y];
                }
            }
            1 => {
                if dr.spot[1] != 0. {
                    translate(o, Vec3::Z, ((dr.spot[1] - y) * -1.) as f64);
                }
                dr.spot[1] = y;
            }
            _ => {
                if dr.spot[0] != 0. {
                    translate(o, Vec3::X, if bk { ((dr.spot[0] - x) * -1.) as f64 } else { (dr.spot[0] - x) as f64 });
                }
                dr.spot[0] = x;
                if dr.spot[1] != 0. {
                    translate(o, Vec3::Y, if bk { (dr.spot[1] - y) as f64 } else { ((dr.spot[1] - y) * -1.) as f64 });
                }
                dr.spot[1] = y;
            }
        }
        if let Some(d) = self.three.debug_camera.as_mut() {
            d.drag = dr;
        }
    }

    fn debug_up(&mut self, x: f32, y: f32) -> Result<()> {
        let Some(d) = self.three.debug_camera.as_mut() else { return Ok(()) };
        let bk = d.layer.is_some();
        let first = d.drag.first;
        d.drag.first = [0.; 2];
        d.drag.spot = [0.; 2];
        d.drag.direction = 0;
        d.drag.down = false;
        if bk {
            if (first[0] - x).abs() < 10. && (first[1] - y).abs() < 10. {
                // A click goes to the canvas (5.20 `click`).
                return self.canvas_click_520(x, y, false);
            }
            // `TYRANO.kag.studio.changeObject` exists only in the studio.
            self.three_report("[3d_debug_bk] mouseup: TypeError (TYRANO.kag.studio is undefined outside TyranoStudio)".into());
            return Ok(());
        }
        self.debug_field_update();
        if self.three.stat.fps.is_fps_studio {
            self.three.stat.start_event = true;
        }
        // `setTimeout(start_event = true, 500)`.
        self.three.start_event_at = Some(self.now + 500);
        Ok(())
    }

    /// `OrbitControls` on the canvas (left rotate, middle dolly, right pan,
    /// wheel zoom).
    fn orbit_input(&mut self, x: f32, y: f32, down: u64, pressed: u64, released: u64, on_canvas: bool) {
        let h = self.size[1];
        let Some(orb) = self.three.orbit.as_mut() else { return };
        if orb.state == 0 && on_canvas {
            for (bit, st) in [(b::MOUSE_LEFT, 1u8), (b::MOUSE_MIDDLE, 2), (b::MOUSE_RIGHT, 3)] {
                if pressed & bit != 0 {
                    orb.state = st;
                    orb.last = [x, y];
                }
            }
        }
        let mut theta = 0f32;
        let mut phi = 0f32;
        let mut scale = 1f32;
        let mut pan = [0f32; 2];
        let delta = [x - orb.last[0], y - orb.last[1]];
        match orb.state {
            1 => {
                theta -= 2. * std::f32::consts::PI * delta[0] / h * 0.7;
                phi -= 2. * std::f32::consts::PI * delta[1] / h * 0.7;
            }
            2 => {
                if delta[1] > 0. {
                    scale /= 0.95;
                } else if delta[1] < 0. {
                    scale *= 0.95;
                }
            }
            3 => pan = [delta[0] * 2., delta[1] * 2.],
            _ => {}
        }
        if on_canvas {
            if pressed & b::WHEEL_UP != 0 {
                scale *= 0.95;
            }
            if pressed & b::WHEEL_DOWN != 0 {
                scale /= 0.95;
            }
        }
        orb.last = [x, y];
        let stop = released != 0 && down & (b::MOUSE_LEFT | b::MOUSE_MIDDLE | b::MOUSE_RIGHT) == 0;
        if stop && orb.state != 0 {
            orb.state = 0;
            self.three.start_event_at = Some(self.now + 100);
        }
        if theta == 0. && phi == 0. && scale == 1. && pan == [0.; 2] {
            return;
        }
        self.three.stat.start_event = false;
        let target = self.three.orbit.as_ref().unwrap().target;
        let Some(cam) = self.three.objs.get_mut("camera") else { return };
        let pos = Vec3::new(cam.pos[0] as f32, cam.pos[1] as f32, cam.pos[2] as f32);
        let q = cam.quat();
        let mut target = target;
        let mut offset = pos - target;
        if pan != [0.; 2] {
            let dist = offset.length() * (45f32.to_radians() / 2.).tan();
            let left = q * Vec3::X * (-2. * pan[0] * dist / h);
            // `screenSpacePanning`: along the camera's up; off, along the
            // ground (up × right).
            let up_axis = if self.three.orbit.as_ref().is_some_and(|o| o.world_pan || o.hold_world_pan) { Vec3::Y.cross(q * Vec3::X).normalize_or_zero() * -1. } else { q * Vec3::Y };
            let up = up_axis * (2. * pan[1] * dist / h);
            target += left + up;
        }
        let r = offset.length() * scale;
        let mut th = offset.x.atan2(offset.z) + theta;
        let mut ph = (offset.y / offset.length().max(1e-6)).clamp(-1., 1.).acos() + phi;
        ph = ph.clamp(1e-6, std::f32::consts::PI - 1e-6);
        if !th.is_finite() {
            th = 0.;
        }
        offset = Vec3::new(r * ph.sin() * th.sin(), r * ph.cos(), r * ph.sin() * th.cos());
        let new_pos = target + offset;
        cam.pos = [new_pos.x as f64, new_pos.y as f64, new_pos.z as f64];
        cam.rot = crate::three::euler_of(crate::three::look_rotation(new_pos, target, Vec3::Y), true);
        self.three.orbit.as_mut().unwrap().target = target;
    }

    /// `3d_gyro` mouse mode.
    fn gyro_move(&mut self, x: f32, y: f32) {
        // `e.clientX/Y`: window coordinates of the fitted, centred frame.
        let [w, h] = self.size;
        let [ww, wh] = self.three.window.unwrap_or([w, h]);
        let k = (ww / w).min(wh / h);
        let (x, y) = ((ww - w * k) / 2. + x * k, (wh - h * k) / 2. + y * k);
        let gy = &mut self.three.stat.gyro;
        let (w, h) = (self.size[0] as f64, self.size[1] as f64);
        let (sx, sy) = (w / 2., h / 2.);
        let px = (x as f64 - sx) / sx;
        let py = ((y as f64 - sy) * -1.) / sy;
        let max_x = crate::dom::parse_float(g(&gy.pm, "max_x")).unwrap_or(f64::NAN);
        let max_y = crate::dom::parse_float(g(&gy.pm, "max_y")).unwrap_or(f64::NAN);
        if gy.mode == 0 {
            gy.mode = if g(&gy.pm, "mode") == "rotation" { 1 } else { 2 };
        }
        let rad = PI / 180.;
        let [rx, ry, px0, py0] = gy.base;
        let (gx, gyv) = if gy.mode == 1 { (rx + max_x * px * rad, ry - max_y * py * rad) } else { (py0 + max_y * py, px0 + max_x * px) };
        // Upstream stores them crossed.
        gy.x = gyv;
        gy.y = gx;
    }

    /// Keys of `[3d_fps_control]`.
    pub fn three_keys(&mut self, down: u64, prev: u64) {
        let f = &mut self.three.stat.fps;
        if !f.keys {
            return;
        }
        let pressed = down & !prev;
        let released = prev & !down;
        let k = |m: u64, a: u64, c: u64| m & (a | c) != 0;
        if !f.stop_eye_move {
            if k(pressed, b::UP, b::KEY_W) {
                f.move_forward = true;
            }
            if k(pressed, b::DOWN, b::KEY_S) {
                f.move_backward = true;
            }
            if k(pressed, b::LEFT, b::KEY_A) {
                f.rotate_left = true;
            }
            if k(pressed, b::RIGHT, b::KEY_D) {
                f.rotate_right = true;
            }
            if f.enable_move_updown {
                if pressed & b::KEY_E != 0 {
                    f.move_up = true;
                }
                if pressed & b::KEY_Q != 0 {
                    f.move_down = true;
                }
            }
        }
        if k(released, b::UP, b::KEY_W) {
            f.move_forward = false;
        }
        if k(released, b::DOWN, b::KEY_S) {
            f.move_backward = false;
        }
        if k(released, b::LEFT, b::KEY_A) {
            f.rotate_left = false;
        }
        if k(released, b::RIGHT, b::KEY_D) {
            f.rotate_right = false;
        }
        if released & b::KEY_E != 0 {
            f.move_up = false;
        }
        if released & b::KEY_Q != 0 {
            f.move_down = false;
        }
    }

    // -----------------------------------------------------------------
    // TransformControls.

    /// The gizmo's origin, axes (world) and handle length.
    fn gizmo_frame(&self) -> Option<(Vec3, [Vec3; 3], f32)> {
        let gz = self.three.gizmo.as_ref()?;
        let o = self.three.objs.get(&gz.model)?;
        let (_, rot, pos) = self.three.world_matrix(&gz.model).to_scale_rotation_translation();
        let _ = o;
        let (eye, _) = self.camera_pose()?;
        // `distance · min(1.9·tan(fov/2), 7) · size / 4`.
        let factor = pos.distance(eye) * (1.9 * (45f32.to_radians() / 2.).tan()).min(7.);
        let len = factor * gz.size / 4.;
        let axes = if gz.local { [rot * Vec3::X, rot * Vec3::Y, rot * Vec3::Z] } else { [Vec3::X, Vec3::Y, Vec3::Z] };
        Some((pos, axes, len))
    }

    /// Canvas position of a world point.
    fn to_screen(&self, p: Vec3) -> Option<[f32; 2]> {
        let (eye, rot) = self.camera_pose()?;
        let v = rot.inverse() * (p - eye);
        let [w, h] = self.size;
        let (nx, ny) = if let Some([l, r, t, b]) = self.three.ortho {
            ((2. * v.x - (r + l) as f32) / (r - l) as f32, (2. * v.y - (t + b) as f32) / (t - b) as f32)
        } else {
            if v.z >= -1e-4 {
                return None;
            }
            let tan = (45f32.to_radians() / 2.).tan();
            (v.x / (-v.z * tan * w / h), v.y / (-v.z * tan))
        };
        Some([(nx + 1.) / 2. * w, (1. - ny) / 2. * h])
    }

    /// The handle under the pointer (within 10 px of its drawn lines).
    fn gizmo_pick(&self, x: f32, y: f32) -> Option<usize> {
        let gz = self.three.gizmo.as_ref()?;
        let (pos, axes, len) = self.gizmo_frame()?;
        let seg = |a: [f32; 2], b: [f32; 2]| {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let t = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
            ((a[0] + t * dx - x).powi(2) + (a[1] + t * dy - y).powi(2)).sqrt()
        };
        let mut best = None;
        for (i, axis) in axes.iter().enumerate() {
            if !gz.show[i] {
                continue;
            }
            let d = if gz.mode == 1 {
                let pts = circle(pos, axes, i, len);
                pts.windows(2).filter_map(|w| Some(seg(self.to_screen(w[0])?, self.to_screen(w[1])?))).fold(f32::MAX, f32::min)
            } else {
                match (self.to_screen(pos), self.to_screen(pos + *axis * len)) {
                    (Some(a), Some(b)) => seg(a, b),
                    _ => f32::MAX,
                }
            };
            if d < 10. && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((i, d));
            }
        }
        best.map(|b| b.0)
    }

    /// Pointer events of the gizmo; true while it drags.
    fn gizmo_input(&mut self, x: f32, y: f32, down: u64, pressed: u64, released: u64, moved: bool, on_canvas: bool) -> bool {
        if !self.three.gizmo.as_ref().is_some_and(|g| g.enabled) {
            return false;
        }
        let shift = down & b::SHIFT != 0;
        if self.three.gizmo.as_ref().is_some_and(|g| g.drag.is_none()) {
            let hover = if on_canvas { self.gizmo_pick(x, y) } else { None };
            let gz = self.three.gizmo.as_mut().unwrap();
            gz.hover = hover;
            if pressed & b::MOUSE_LEFT != 0
                && let Some(axis) = hover
            {
                let o = &self.three.objs[&gz.model];
                let start = [o.pos, o.rot, o.scale][gz.mode as usize];
                gz.drag = Some((axis, [x, y], start));
                // `mouseDown`: events pause; `dragging-changed`: no orbit.
                self.three.stat.start_event = false;
                self.three.stat.fps.move_trans_control = true;
            }
        }
        let Some((axis, from, start)) = self.three.gizmo.as_ref().and_then(|g| g.drag) else { return false };
        if moved {
            let (mode, snap) = { let g = self.three.gizmo.as_ref().unwrap(); (g.mode, g.snap && !shift) };
            if let Some((pos, axes, len)) = self.gizmo_frame()
                && let (Some(a), Some(bp)) = (self.to_screen(pos), self.to_screen(pos + axes[axis] * len))
            {
                let dir = [bp[0] - a[0], bp[1] - a[1]];
                let dl = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt().max(1e-3);
                let along = ((x - from[0]) * dir[0] + (y - from[1]) * dir[1]) / dl;
                let name = self.three.gizmo.as_ref().unwrap().model.clone();
                let o = self.three.objs.get_mut(&name).unwrap();
                match mode {
                    0 => {
                        let mut d = along / dl * len;
                        if snap {
                            d = (d / 20.).round() * 20.;
                        }
                        let v = axes[axis] * d;
                        o.pos = [start[0] + v.x as f64, start[1] + v.y as f64, start[2] + v.z as f64];
                    }
                    1 => {
                        // Motion across the axis' screen direction turns it.
                        let across = ((x - from[0]) * -dir[1] + (y - from[1]) * dir[0]) / dl;
                        let mut angle = across * 0.01;
                        if snap {
                            let s = 15f32.to_radians();
                            angle = (angle / s).round() * s;
                        }
                        let base = { let mut t = o.clone(); t.rot = start; t.quat() };
                        let q = Quat::from_axis_angle(axes[axis].normalize(), angle) * base;
                        o.rot = crate::three::euler_of(q, o.yxz);
                    }
                    _ => {
                        let mut f = 1. + along / dl;
                        if snap {
                            f = (f / 0.1).round() * 0.1;
                        }
                        let mut s = start;
                        s[axis] = start[axis] * f as f64;
                        o.scale = s;
                    }
                }
            }
        }
        if released & b::MOUSE_LEFT != 0 {
            let gz = self.three.gizmo.as_mut().unwrap();
            gz.drag = None;
            let name = gz.model.clone();
            self.three.stat.fps.move_trans_control = false;
            // `mouseUp`: the model's pm takes the new transform.
            if let Some(o) = self.three.objs.get_mut(&name) {
                let fl = |v: f64| (v * 100.).floor() / 100.;
                let f3 = |v: V3| format!("{},{},{}", fl(v[0]), fl(v[1]), fl(v[2]));
                let (p, r, s) = (f3(o.pos), f3(o.rot), f3(o.scale));
                o.pm.insert("pos".into(), p);
                o.pm.insert("rot".into(), r);
                o.pm.insert("scale".into(), s);
            }
            self.three.start_event_at = Some(self.now + 100);
        }
        true
    }

    /// Keys of `TransformControls` (window handlers, kept after closing).
    pub fn gizmo_keys(&mut self, down: u64, prev: u64, extended: u64, prev_extended: u64) {
        use crysirror_core::service::extended_keys as k;
        if !self.three.gizmo_keys {
            return;
        }
        let pressed = down & !prev;
        let ext = extended & !prev_extended;
        // `F` (held) turns screen-space panning off; `G` toggles it.
        if let Some(o) = self.three.orbit.as_mut() {
            if ext & k::KEY_G != 0 {
                o.world_pan = !o.world_pan;
            }
            o.hold_world_pan = down & b::KEY_F != 0;
        }
        let Some(gz) = self.three.gizmo.as_mut() else { return };
        gz.snap = down & b::SHIFT == 0;
        if pressed & b::KEY_W != 0 {
            gz.mode = 0;
        }
        if pressed & b::KEY_E != 0 {
            gz.mode = 1;
        }
        if pressed & b::KEY_R != 0 {
            gz.mode = 2;
        }
        if pressed & b::KEY_Q != 0 {
            gz.local = !gz.local;
        }
        if pressed & b::SPACE != 0 {
            gz.enabled = !gz.enabled;
        }
        if ext & k::KEY_X != 0 {
            gz.show[0] = !gz.show[0];
        }
        if ext & k::KEY_Y != 0 {
            gz.show[1] = !gz.show[1];
        }
        if pressed & b::KEY_Z != 0 {
            gz.show[2] = !gz.show[2];
        }
        if ext & k::PLUS != 0 {
            gz.size += 0.1;
        }
        if ext & k::MINUS != 0 {
            gz.size = (gz.size - 0.1).max(0.1);
        }
    }

    /// Overlay lines of the gizmo (world space).
    pub fn gizmo_lines(&self) -> Option<(Vec<[f32; 3]>, Vec<[f32; 4]>)> {
        let gz = self.three.gizmo.as_ref().filter(|g| g.enabled)?;
        let (pos, axes, len) = self.gizmo_frame()?;
        let mut p = Vec::new();
        let mut c = Vec::new();
        for (i, axis) in axes.iter().enumerate() {
            if !gz.show[i] {
                continue;
            }
            let active = gz.drag.map(|d| d.0) == Some(i) || gz.hover == Some(i);
            let mut col = [0.; 4];
            col[i] = 1.;
            col[3] = 1.;
            if active {
                col = [1., 1., 0., 1.];
            }
            let other = axes[(i + 1) % 3];
            let third = axes[(i + 2) % 3];
            let mut seg = |a: Vec3, b: Vec3| {
                p.push(a.to_array());
                p.push(b.to_array());
                c.push(col);
                c.push(col);
            };
            match gz.mode {
                1 => {
                    for w in circle(pos, axes, i, len).windows(2) {
                        seg(w[0], w[1]);
                    }
                }
                m => {
                    let end = pos + *axis * len;
                    seg(pos, end);
                    let k = len * 0.08;
                    if m == 0 {
                        // Arrow head.
                        for d in [other, -other, third, -third] {
                            seg(end, end - *axis * (k * 2.) + d * k);
                        }
                    } else {
                        // Box end.
                        let corners: Vec<Vec3> = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].iter().map(|(u, v)| end + other * (k * u) + third * (k * v)).collect();
                        for j in 0..4 {
                            seg(corners[j], corners[(j + 1) % 4]);
                        }
                    }
                }
            }
        }
        Some((p, c))
    }

    // -----------------------------------------------------------------
    // Per frame.

    pub fn three_input_step(&mut self, dt: u64) -> Result<()> {
        if let Some(at) = self.three.start_event_at
            && self.now >= at
        {
            self.three.start_event_at = None;
            self.three.stat.start_event = true;
        }
        if let Some(at) = self.three.fps_resume_at
            && self.now >= at
        {
            self.three.fps_resume_at = None;
            self.three.stat.fps.active = true;
        }
        // Text canvases.
        if let Some((mut job, pm, canvas)) = self.three.text_job.take() {
            match job.poll() {
                Ok(crysirror_core::image_processing::ImageProcessState::Pending) => self.three.text_job = Some((job, pm, canvas)),
                Ok(crysirror_core::image_processing::ImageProcessState::Ready(img)) => {
                    let [w, h] = img.size();
                    let rgba = img.rgba().to_vec();
                    let _ = (w, h);
                    self.finish_text(rgba, pm, canvas)?;
                }
                Ok(crysirror_core::image_processing::ImageProcessState::Failed(e)) | Err(crysirror_core::Error::Io(e)) => {
                    self.wait = crate::vm::Wait::None;
                    self.error(format!("3D text: {e}"));
                    self.next();
                }
                Err(e) => {
                    self.wait = crate::vm::Wait::None;
                    self.error(format!("3D text: {e}"));
                    self.next();
                }
            }
        }
        // Gyro onto the camera.
        let gy = self.three.stat.gyro.clone();
        if let Some(cam) = self.three.objs.get_mut("camera") {
            match gy.mode {
                1 => {
                    cam.rot[0] = gy.x;
                    cam.rot[1] = gy.y;
                }
                2 => {
                    cam.pos[0] = gy.x;
                    cam.pos[1] = gy.y;
                }
                _ => {}
            }
        }
        self.fps_step(dt as f64 / 1000.)?;
        self.sounds_step();
        Ok(())
    }

    /// The first-person movement of `updateFrame`.
    fn fps_step(&mut self, delta: f64) -> Result<()> {
        let f = self.three.stat.fps.clone();
        if !f.active || f.stop_eye_move {
            return Ok(());
        }
        let Some(cam) = self.three.objs.get("camera").cloned() else { return Ok(()) };
        let speed = delta * f.movement_speed;
        let moving = f.move_forward || f.move_backward || f.rotate_left || f.rotate_right;
        let group = self.three.groups.get("default").cloned().unwrap_or_default();
        let mut stop = false;
        let mut collision = String::new();
        let mut cam_pos = cam.pos;
        let q = cam.quat();
        let eye = Vec3::new(cam.pos[0] as f32, cam.pos[1] as f32, cam.pos[2] as f32);
        if moving {
            let near = (10. + speed * 3.) as f32;
            let probe = |vm: &Vm, origin: Vec3, dir: Vec3| vm.three_intersect(origin, dir, 100., Some(&group)).into_iter().next();
            let forward = self.camera_ray([0., 0.]).map(|r| r.1);
            let left = self.camera_ray([-1., 0.]).map(|r| r.1);
            let right = self.camera_ray([1., 0.]).map(|r| r.1);
            let back = q * Vec3::Z;
            let hitter = Vec3::new(eye.x, eye.y + 10., eye.z);
            let checks: [(Option<Vec3>, Vec3, usize, f64); 4] = [(forward, eye, 2, 1.), (Some(back), hitter, 2, -1.), (left, eye, 0, 1.), (right, eye, 0, -1.)];
            for (dir, origin, axis, push) in checks {
                let Some(dir) = dir else { continue };
                if let Some((dist, key, node)) = probe(self, origin, dir)
                    && dist < near
                {
                    let hidden = match &self.three.objs[&key].parent {
                        Parent::Obj(p) => self.three.objs.get(p).is_some_and(|p| !p.object_visible),
                        _ => false,
                    } || !node.parent_visible;
                    if !hidden {
                        stop = true;
                    }
                    cam_pos[axis] += push;
                    collision = if node.mode.as_deref() == Some("collision") { format!("evt_{}", node.uuid) } else { node.event_name.clone().unwrap_or_else(|| self.hit_name(&key)) };
                }
            }
        }
        if let Some(c) = self.three.objs.get_mut("camera") {
            c.pos = cam_pos;
        }
        if !collision.is_empty()
            && let Some(ev) = self.three.evt.get(&collision).cloned()
            && g(&ev, "mode") == "collision"
            && f.move_forward
        {
            if let Some(c) = self.three.objs.get_mut("camera") {
                c.pos[2] += 10.;
            }
            self.three.stat.fps.active = false;
            self.three.fps_resume_at = Some(self.now + 1000);
            match g(&ev, "type") {
                "jump" => {
                    self.three.stat.start_event = false;
                    self.stage_show_event_layer();
                    self.start_tag("jump", ev)?;
                    return Ok(());
                }
                "eval" => {
                    self.eval_script(g(&ev, "exp"));
                    return Ok(());
                }
                _ => {}
            }
        }
        if stop {
            if let Some(c) = self.three.objs.get_mut("camera") {
                c.pos = f.memory_pos;
            }
            return Ok(());
        }
        let cam = self.three.objs.get_mut("camera").unwrap();
        self.three.stat.fps.memory_pos = cam.pos;
        let q = cam.quat();
        let mut translate = |axis: Vec3, d: f64| {
            let v = q * axis * d as f32;
            cam.pos = [cam.pos[0] + v.x as f64, cam.pos[1] + v.y as f64, cam.pos[2] + v.z as f64];
        };
        if f.rotate_left {
            translate(Vec3::X, -speed);
        }
        if f.rotate_right {
            translate(Vec3::X, speed);
        }
        if f.move_forward {
            translate(Vec3::Z, -speed);
        }
        if f.move_backward {
            translate(Vec3::Z, speed);
        }
        let fps = &mut self.three.stat.fps;
        if fps.move_up {
            fps.camera_pos_y += speed;
        }
        if fps.move_down {
            fps.camera_pos_y -= speed;
        }
        cam.pos[1] = fps.camera_pos_y;
        Ok(())
    }

    // -----------------------------------------------------------------
    // Sounds and video textures.

    pub fn exec_three_media(&mut self, name: &str, pm: Pm) -> Result<()> {
        let v6 = self.profile.at_least(6, 0);
        match name {
            "3d_sound" => {
                let folder = if g(&pm, "folder").is_empty() { "others/3d/audio".to_string() } else { g(&pm, "folder").to_string() };
                let file = crate::files::Files::data_path(&folder, g(&pm, "storage"));
                let target = (!g(&pm, "target_name").is_empty()).then(|| g(&pm, "target_name").to_string());
                if let Some(t) = &target
                    && !self.three.is_model(t)
                {
                    self.error(format!("[3d_sound] model {t} is not defined"));
                    return Ok(());
                }
                let pos = match (&target, v6) {
                    // 5.20 copies the model's position once.
                    (Some(t), false) => self.three.objs[t].pos,
                    _ => three_pos(g(&pm, "pos")),
                };
                let volume = if g(&pm, "volume").is_empty() { 1. } else { crate::dom::parse_int(g(&pm, "volume")).unwrap_or(0) as f64 / 100. };
                let looping = if v6 { g(&pm, "loop") != "false" } else { g(&pm, "loop") == "true" };
                let channel = SOUND_CHANNEL + self.three.sounds.len() as u32;
                let key = if g(&pm, "name").is_empty() { format!("\u{1}sound{channel}") } else { g(&pm, "name").to_string() };
                let s = Sound3 { channel, file: file.clone(), target: if v6 { target } else { None }, pos, volume, looping, ref_distance: if v6 { 200. } else { 20. }, playing: false };
                self.three.sounds.insert(key.clone(), s);
                if !self.files.exists(&file) {
                    // `AudioLoader` fails: the sound never plays.
                    self.error(format!("[3d_sound] {file} does not exist"));
                } else if !v6 || g(&pm, "play") == "true" {
                    self.play_sound3(&key);
                }
                if next_of(&pm) {
                    self.next();
                }
            }
            "3d_sound_play" | "3d_sound_stop" => {
                let n = g(&pm, "name").to_string();
                if !self.three.sounds.contains_key(&n) {
                    // `getObjectByName` returns undefined.
                    self.error(format!("[{name}] no sound named {n}"));
                    return Ok(());
                }
                if name == "3d_sound_play" {
                    if g(&pm, "loop") == "true" {
                        self.three.sounds.get_mut(&n).unwrap().looping = true;
                    }
                    if !self.three.sounds[&n].playing {
                        self.play_sound3(&n);
                    }
                } else {
                    let s = self.three.sounds.get_mut(&n).unwrap();
                    s.playing = false;
                    let ch = s.channel;
                    self.audio.out.push(crate::audio::Command::Stop { channel: ch, fade_ms: 0. });
                }
                if next_of(&pm) {
                    self.next();
                }
            }
            "3d_video_play" => {
                let n = g(&pm, "name").to_string();
                if !self.check_model(&n) {
                    return Ok(());
                }
                if let Some(id) = self.three.objs.get_mut(&n).and_then(|o| o.video.take()) {
                    // Playing: stop and restore the material; the tag
                    // does not continue (`return false`).
                    self.movies.out.push(crate::movie::Command::Stop { id });
                    self.three.videos.remove(&id);
                    return Ok(());
                }
                let url = Self::texture_url("texture", g(&pm, "texture"));
                let file = url.trim_start_matches("./").to_string();
                let id = self.media_id();
                let muted = g(&pm, "auto") == "true";
                let looping = g(&pm, "loop") != "false";
                match self.decodable(file.clone()) {
                    Some(asset) => self.movies.out.push(crate::movie::Command::Play { id, asset, looping, gain: if muted { 0. } else { 1. } }),
                    None => {
                        self.error(format!("[3d_video_play] {file} cannot be played"));
                        return Ok(());
                    }
                }
                self.three.objs.get_mut(&n).unwrap().video = Some(id);
                self.three.videos.insert(id, (n, None, looping));
                if next_of(&pm) {
                    self.next();
                }
            }
            "3d_bg360_video" => {
                // `three` is read before its `let`: a ReferenceError.
                self.error("[3d_bg360_video]: ReferenceError (three is read before initialization)");
            }
            _ => self.unimplemented(name),
        }
        Ok(())
    }

    fn play_sound3(&mut self, key: &str) {
        let position = self.sound_position(key);
        let Some(s) = self.three.sounds.get_mut(key) else { return };
        s.playing = true;
        let (channel, file, looping, gain, r) = (s.channel, s.file.clone(), s.looping, s.volume as f32, s.ref_distance as f32);
        self.three.sound_mix.insert(channel, position);
        // PannerNode defaults: maxDistance 10000, rolloffFactor 1.
        self.audio.out.push(crate::audio::Command::PlaySpatial { channel, file, looping, gain, position, distance: [r, 10000f32.max(r + 1.), 1.] });
    }

    /// A sound's position in the listener (camera) frame.
    fn sound_position(&self, key: &str) -> [f32; 3] {
        let Some(s) = self.three.sounds.get(key) else { return [0.; 3] };
        let Some((eye, rot)) = self.camera_pose() else { return [0.; 3] };
        let pos = match &s.target {
            Some(t) if self.three.objs.contains_key(t) => self.three.world_matrix(t).w_axis.truncate(),
            _ => Vec3::new(s.pos[0] as f32, s.pos[1] as f32, s.pos[2] as f32),
        };
        let rel = rot.inverse() * (pos - eye);
        if rel.is_finite() { rel.to_array() } else { [0.; 3] }
    }

    /// The listener follows the camera: playing sounds move in its frame.
    fn sounds_step(&mut self) {
        let keys: Vec<String> = self.three.sounds.iter().filter(|(_, s)| s.playing).map(|(k, _)| k.clone()).collect();
        for k in keys {
            let p = self.sound_position(&k);
            let ch = self.three.sounds[&k].channel;
            if self.three.sound_mix.get(&ch) != Some(&p) {
                self.three.sound_mix.insert(ch, p);
                self.audio.out.push(crate::audio::Command::Spatial { channel: ch, position: p });
            }
        }
    }

    /// A video texture's surface: the model's material shows it.
    pub fn three_video_surface(&mut self, id: u32, path: &str) {
        if let Some(v) = self.three.videos.get_mut(&id) {
            v.1 = Some(path.to_string());
        }
    }

    /// A video ended: without `loop` the old material comes back.
    pub fn three_video_ended(&mut self, id: u32) {
        if let Some((n, _, looping)) = self.three.videos.get(&id).cloned()
            && !looping
        {
            self.three.videos.remove(&id);
            if let Some(o) = self.three.objs.get_mut(&n) {
                o.video = None;
            }
        }
    }
}

use std::f64::consts::PI;

/// The rotate handle of an axis: a 64-segment circle in the plane of the
/// other two.
fn circle(pos: Vec3, axes: [Vec3; 3], axis: usize, r: f32) -> Vec<Vec3> {
    let (u, v) = (axes[(axis + 1) % 3], axes[(axis + 2) % 3]);
    (0..=64).map(|k| {
        let a = k as f32 / 64. * std::f32::consts::TAU;
        pos + (u * a.cos() + v * a.sin()) * r
    }).collect()
}

/// `geometry.scale(-1, 1, 1)`: mirror positions and normals in x; the
/// unchanged indices now wind the other way, so faces point inward.
fn mirror_x(s: &mut shapes::Shape) {
    for p in &mut s.positions {
        p[0] = -p[0];
    }
    for n in &mut s.normals {
        n[0] = -n[0];
    }
}
