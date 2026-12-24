// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! LivLiv JSON layers and parameter-driven mesh frames. Rust adaptation of
//! wamsoft/krkrlivliv 167b98e4e495274f8a39b3aad992563d3035758b, core/Model.cpp,
//! Params.cpp and PuppetDraw.cpp. Copyright 2026 LivLiv. Notices and terms in
//! docs/third-party/livliv-{notice,license}.txt. Uses a reduced pose model
//! (rigid head and body placement, no keyform files or full-body
//! dynamics). Hair springs, the hair field and `rig.chains` bones run on
//! `crysirror_puppet_physics::chain` with the original's per-vertex hair
//! weights (`Puppet::buildLayer`) and chain skinning (`skinOf`) over a
//! lattice mesh per moving layer.
use crate::{FramePart, PartBlend, PuppetFrame, cpu_snapshot::SnapshotTexture};
use anyhow::{Context, Result, bail, ensure};
use crysirror_puppet_physics::{
    chain::{Chain, ChainDef, ChainRoot, Drive, HairField, HairFieldInput, HairRig, Skin, SpringPair, CHAIN_THROW, step_spring2},
    step::equal_steps,
    track::SmoothTracker,
};
use crysirror_image::vector_geometry::{Affine2, IDENTITY, invert_affine, transform_point};
use serde_json::Value as J;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
pub const ACTIONS: [&str; 6] = ["nod", "shake", "tilt", "hop", "shy", "away"];
pub const PARAMS: [&str; 15] = [
    "angleX",
    "angleY",
    "angleZ",
    "eyeLOpen",
    "eyeROpen",
    "eyeBallX",
    "eyeBallY",
    "browLY",
    "browRY",
    "mouthOpen",
    "smile",
    "vowel",
    "bodyX",
    "bodyZ",
    "breath",
];
/// The layer groups of `model.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Head,
    Body,
    HairBack,
    HairSide,
    HairFront,
    HairInner,
}
/// The tuning names (camel case, snake case) and defaults (`Tuning`); a
/// negative value means "not set".
pub const TUNING: [(&str, &str, f64); 26] = [
    ("turn", "turn", 1.),
    ("nod", "nod", 1.),
    ("hair", "hair", 1.),
    ("hairFront", "hair_front", -1.),
    ("hairBack", "hair_back", -1.),
    ("hairSway", "hair_sway", -1.),
    ("hairRest", "hair_rest", -1.),
    ("blink", "blink", 1.),
    ("expr", "expr", 1.),
    ("mouth", "mouth", 1.),
    ("breath", "breath", 1.),
    ("gaze", "gaze", 1.),
    ("fringe", "fringe", -1.),
    ("parts", "parts", -1.),
    ("partsEar", "parts_ear", -1.),
    ("partsCheek", "parts_cheek", -1.),
    ("partsMass", "parts_mass", -1.),
    ("lashBounce", "lash_bounce", -1.),
    ("shading", "shading", -1.),
    ("bangsShadow", "bangs_shadow", -1.),
    ("relief", "relief", -1.),
    ("fullBodyWave", "full_body_wave", -1.),
    ("hairWave", "hair_wave", -1.),
    ("talkCoupling", "talk_coupling", -1.),
    ("eyeJelly", "eye_jelly", -1.),
    ("eyeShine", "eye_shine", -1.),
];
fn tuning_index(name: &str) -> Option<usize> {
    TUNING.iter().position(|(a, b, _)| *a == name || *b == name)
}
/// The head anchors hair weights need (`anchors.head`, `neck_y`, ...).
#[derive(Clone, Copy, Debug)]
struct HairAnchors {
    rx: f64,
    ry: f64,
    neck_y: f64,
    hair_root_y: f64,
    bottom_y: f64,
}
/// `rig`: hair springs and chains.
#[derive(Clone, Debug)]
pub struct Rig {
    pub hair: HairRig,
    pub hair_limit: f64,
    pub wind: f64,
    pub roll: f64,
    pub lattice: Option<f64>,
    pub chains: Vec<ChainDef>,
}
impl Default for Rig {
    fn default() -> Self {
        Self { hair: HairRig::default(), hair_limit: 0.25, wind: 1., roll: 0.5, lattice: None, chains: vec![] }
    }
}
pub struct Layer {
    pub id: String,
    pub name: String,
    pub group: Group,
    pub bones: Vec<String>,
    rigid: bool,
    rect: [f32; 4],
    texture: u32,
    frames: Vec<u32>,
    talk: Option<u32>,
    role: String,
    body: bool,
    clip: String,
    toggle: String,
    expression: String,
}
pub struct Model {
    pub name: String,
    pub author: String,
    pub license: String,
    pub terms: String,
    pub size: [f32; 2],
    pub frame: [f32; 4],
    pub layers: Vec<Layer>,
    pub textures: Vec<SnapshotTexture>,
    names: Vec<String>,
    pub expressions: Vec<(String, String)>,
    pub toggles: Vec<(String, String, String, bool)>,
    head: [f32; 2],
    hair_anchors: Option<HairAnchors>,
    pub rig: Rig,
    /// The file's tuning, in [`TUNING`] order.
    pub tuning: Vec<f64>,
}
fn string(v: &J) -> String {
    v.as_str().unwrap_or_default().to_owned()
}
fn real(v: &J, what: &str) -> Result<f64> {
    let n = v.as_f64().with_context(|| format!("LivLiv {what} is not a number"))?;
    ensure!(n.is_finite(), "LivLiv {what} is not finite");
    Ok(n)
}
fn reals<const N: usize>(v: &J, what: &str) -> Result<[f64; N]> {
    let a = v.as_array().filter(|a| a.len() == N).with_context(|| format!("LivLiv {what} needs {N} numbers"))?;
    let mut out = [0.; N];
    for (o, x) in out.iter_mut().zip(a) {
        *o = real(x, what)?;
    }
    Ok(out)
}
fn opt_real(o: &J, key: &str, what: &str) -> Result<Option<f64>> {
    o.get(key).map(|v| real(v, &format!("{what}.{key}"))).transpose()
}
fn read_rig(r: &J) -> Result<Rig> {
    let mut rig = Rig::default();
    if r.is_null() {
        return Ok(rig);
    }
    ensure!(r.is_object(), "LivLiv rig is not an object");
    if let Some(v) = opt_real(r, "hair_limit", "rig")? {
        rig.hair_limit = v;
    }
    if let Some(v) = opt_real(r, "wind", "rig")? {
        rig.wind = v;
    }
    if let Some(v) = opt_real(r, "roll", "rig")? {
        rig.roll = v;
    }
    if let Some(v) = opt_real(r, "lattice", "rig")? {
        ensure!(v == v.floor() && (6. ..=256.).contains(&v), "rig.lattice is not a whole number from 6 to 256");
        rig.lattice = Some(v);
    }
    if let Some(v) = r.get("hair_drive") {
        rig.hair.drive = Some(reals::<3>(v, "rig.hair_drive")?);
    }
    if let Some(h) = r.get("hair") {
        if let Some(v) = h.get("front") {
            rig.hair.front = reals::<5>(v, "rig.hair.front")?;
        }
        if let Some(v) = h.get("back") {
            rig.hair.back = reals::<5>(v, "rig.hair.back")?;
        }
        if let Some(v) = h.get("side") {
            rig.hair.side = Some(reals::<5>(v, "rig.hair.side")?);
        }
    }
    let chains = r.get("chains").map(|c| c.as_array().context("rig.chains is not a list")).transpose()?;
    for c in chains.into_iter().flatten() {
        ensure!(rig.chains.len() < 64, "LivLiv rig has too many chains");
        let id = string(&c["id"]);
        ensure!(!id.is_empty(), "a LivLiv chain has no id");
        let what = format!("chain {id}");
        let points = c["points"].as_array().with_context(|| format!("{what} has no points"))?;
        ensure!((2..=256).contains(&points.len()), "{what} needs 2 to 256 points");
        let need = |k: &str| c.get(k).with_context(|| format!("{what} has no {k}")).and_then(|v| real(v, &format!("{what}.{k}")));
        let attach = string(&c["attach"]);
        let bias = match c.get("bias") {
            None => vec![],
            Some(b) => b
                .as_object()
                .with_context(|| format!("{what}'s bias is not an object"))?
                .iter()
                .map(|(k, v)| Ok((k.clone(), real(v, &format!("{what}.bias"))?)))
                .collect::<Result<_>>()?,
        };
        rig.chains.push(ChainDef {
            points: points.iter().map(|p| reals::<2>(p, &format!("{what}'s points"))).collect::<Result<_>>()?,
            k: reals::<2>(c.get("k").with_context(|| format!("{what} has no k"))?, &format!("{what}'s k"))?,
            damp: need("damp")?,
            drive: need("drive")?,
            hang: need("hang")?,
            wind: need("wind")?,
            depth: opt_real(c, "depth", &what)?.unwrap_or(0.),
            freq: opt_real(c, "freq", &what)?,
            limit: opt_real(c, "limit", &what)?,
            sigma: opt_real(c, "sigma", &what)?,
            reach: opt_real(c, "reach", &what)?,
            to_body: attach == "body",
            bias,
            id,
        });
    }
    Ok(rig)
}
fn number(v: &J) -> Result<f32> {
    let n = v.as_f64().context("LivLiv number")? as f32;
    ensure!(
        n.is_finite() && n.abs() <= 65536.,
        "invalid LivLiv coordinate"
    );
    Ok(n)
}
impl Model {
    pub fn load(
        bytes: &[u8],
        lang: &str,
        mut texture: impl FnMut(&str) -> Result<SnapshotTexture>,
    ) -> Result<Self> {
        ensure!(bytes.len() <= 8 << 20, "LivLiv description limit");
        let doc: J = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))?;
        let modern = match doc.get("format") {
            None => false,
            Some(v) if v == "livemaker-puppet" => false,
            Some(v) if v == "livliv-model" => true,
            _ => anyhow::bail!("unsupported LivLiv format"),
        };
        let version = match doc.get("version") {
            None if !modern => 3,
            Some(v) => v.as_u64().context("invalid LivLiv version")?,
            _ => anyhow::bail!("missing LivLiv version"),
        };
        ensure!(
            if modern {
                (1..=4).contains(&version)
            } else {
                version <= 3
            },
            "unsupported LivLiv version"
        );
        if modern && let Some(required) = doc.get("requires") {
            for feature in required.as_array().context("LivLiv requirements")? {
                ensure!(
                    feature == "toggles",
                    "unsupported LivLiv requirement {feature}"
                );
            }
        }
        let (w, h) = (number(&doc["canvas"][0])?, number(&doc["canvas"][1])?);
        ensure!(
            w > 0. && h > 0. && w <= 16384. && h <= 16384.,
            "LivLiv canvas size"
        );
        let anchors = &doc["anchors"];
        let f = &anchors["frame"];
        let frame = if f.is_array() {
            [
                number(&f[0])?,
                number(&f[1])?,
                number(&f[2])?,
                number(&f[3])?,
            ]
        } else {
            [0., 0., w, h]
        };
        ensure!(
            frame[2] > frame[0] && frame[3] > frame[1],
            "invalid LivLiv frame"
        );
        let head = [
            number(&anchors["head"]["cx"])?,
            number(&anchors["head"]["cy"])?,
        ];
        let mut layers = vec![];
        let mut names = Vec::<String>::new();
        let mut textures = vec![];
        let mut add = |s: &str| -> Result<u32> {
            ensure!(!s.is_empty() && s.len() <= 1024, "invalid LivLiv texture");
            if let Some(i) = names.iter().position(|n| n == s) {
                return Ok(i as u32);
            }
            ensure!(names.len() < 256, "LivLiv texture count");
            let t = texture(s)?;
            t.validate()?;
            textures.push(t);
            names.push(s.to_owned());
            Ok(names.len() as u32 - 1)
        };
        let label = |v: &J| {
            let l = &v["label"];
            l[lang]
                .as_str()
                .or(l["en"].as_str())
                .or(l.as_str())
                .or(v["name"].as_str())
                .or(v["id"].as_str())
                .unwrap_or_default()
                .to_owned()
        };
        let mut ids = BTreeSet::new();
        for layer in doc["layers"].as_array().context("LivLiv layers")? {
            let id = string(&layer["id"]);
            ensure!(
                !id.is_empty() && id.len() <= 256 && ids.insert(id.clone()) && ids.len() <= 256,
                "invalid LivLiv layer id"
            );
            let rect = [
                number(&layer["x"])?,
                number(&layer["y"])?,
                number(&layer["w"])?,
                number(&layer["h"])?,
            ];
            ensure!(rect[2] > 0. && rect[3] > 0., "invalid LivLiv layer size");
            let texture = add(&string(&layer["texture"]))?;
            let talk = layer["talk"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(&mut add)
                .transpose()?;
            let frames = layer["frames"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|v| add(&string(v)))
                .collect::<Result<Vec<_>>>()?;
            let group = match layer["group"].as_str() {
                None | Some("head") => Group::Head,
                Some("body") => Group::Body,
                Some("hair_back") => Group::HairBack,
                Some("hair_side") => Group::HairSide,
                Some("hair_front") => Group::HairFront,
                Some("hair_inner") => Group::HairInner,
                Some(g) => bail!("LivLiv layer {id}'s group {g:?} is not one a player knows"),
            };
            let bones: Vec<String> = layer["bones"].as_array().into_iter().flatten().map(string).collect();
            ensure!(bones.iter().collect::<BTreeSet<_>>().len() == bones.len(), "LivLiv layer {id} names a chain twice");
            layers.push(Layer {
                group,
                bones,
                rigid: layer.get("rigid").is_some(),
                id,
                name: label(layer),
                rect,
                texture,
                talk,
                frames,
                role: string(&layer["role"]),
                body: group == Group::Body,
                clip: string(&layer["clip"]),
                toggle: string(&layer["toggle"]),
                expression: string(&layer[if modern { "expression" } else { "param" }]),
            });
        }
        ensure!(!layers.is_empty(), "empty LivLiv model");
        let expressions = doc["expressions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| (string(&v["id"]), label(v)))
            .collect();
        let toggles = doc["toggles"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| {
                (
                    string(&v["id"]),
                    string(&v["group"]),
                    label(v),
                    v["default"].as_bool().unwrap_or(true),
                )
            })
            .collect();
        let head_o = &anchors["head"];
        let hair_anchors = (|| -> Option<HairAnchors> {
            let g = |v: &J| v.as_f64().filter(|n| n.is_finite());
            Some(HairAnchors {
                rx: g(&head_o["rx"]).filter(|v| *v > 1e-3)?,
                ry: g(&head_o["ry"]).filter(|v| *v > 1e-3)?,
                neck_y: g(&anchors["neck_y"])?,
                hair_root_y: g(&anchors["hair_root_y"])?,
                bottom_y: g(&anchors["bottom_y"])?,
            })
        })();
        let rig = read_rig(&doc["rig"])?;
        let mut tuning: Vec<f64> = TUNING.iter().map(|t| t.2).collect();
        if let Some(t) = doc.get("tuning") {
            let snake = modern && version >= 4;
            for (i, (camel, sn, _)) in TUNING.iter().enumerate() {
                if let Some(v) = t.get(if snake { *sn } else { *camel }) {
                    let q = real(v, &format!("tuning.{camel}"))?;
                    if q >= 0. {
                        tuning[i] = q;
                    }
                }
            }
        }
        Ok(Self {
            hair_anchors,
            rig,
            tuning,
            name: string(&doc["name"]),
            author: string(&doc["meta"]["author"]["name"]),
            license: string(&doc["meta"]["license"]["id"]),
            terms: string(&doc["meta"]["license"]["text"]),
            size: [w, h],
            frame,
            head,
            layers,
            textures,
            names,
            expressions,
            toggles,
        })
    }
}
pub struct Player {
    pub model: Arc<Model>,
    pub matrix: Affine2,
    pub movement: [f32; 3],
    pub params: BTreeMap<String, f32>,
    pub hidden: BTreeSet<String>,
    pub toggles: BTreeMap<String, bool>,
    pub expression: String,
    pub weight: f32,
    pub idle: bool,
    pub away: bool,
    /// `physicsScale`: the gain of every spring.
    pub physics_scale: f64,
    /// Current tuning in [`TUNING`] order.
    pub tuning: Vec<f64>,
    time: f32,
    blink: f32,
    action: Option<(String, f32, f32)>,
    dynamics: Dynamics,
}

/// The running secondary motion of a player; cloneable and serialisable
/// for saves.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Dynamics {
    pub time: f64,
    pub front: SpringPair,
    pub back: SpringPair,
    pub side: SpringPair,
    pub field: HairField,
    pub drive: SmoothTracker,
    pub last_head: [f64; 2],
    pub chains: Vec<Chain>,
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
const SIDE_AT0: f64 = 0.5;
const SIDE_AT1: f64 = 0.85;
impl Player {
    pub fn new(model: Arc<Model>) -> Self {
        let tuning = model.tuning.clone();
        let dynamics = Dynamics { chains: model.rig.chains.iter().map(Chain::new).collect(), ..Dynamics::default() };
        let toggles = model
            .toggles
            .iter()
            .map(|(id, _, _, on)| (id.clone(), *on))
            .collect();
        Self {
            model,
            toggles,
            matrix: IDENTITY,
            movement: [0., 0., 1.],
            params: PARAMS
                .iter()
                .map(|&k| {
                    (
                        k.to_string(),
                        if k.ends_with("Open") && k.starts_with("eye") {
                            1.
                        } else {
                            0.
                        },
                    )
                })
                .collect(),
            hidden: BTreeSet::new(),
            expression: String::new(),
            weight: 1.,
            time: 0.,
            blink: 1.,
            action: None,
            idle: true,
            away: false,
            physics_scale: 1.,
            tuning,
            dynamics,
        }
    }
    /// `setTuning`: a non-finite value restores the file's; unknown names
    /// return false.
    pub fn set_tuning(&mut self, name: &str, value: f64) -> bool {
        let Some(i) = tuning_index(name) else { return false };
        self.tuning[i] = if value.is_finite() { value } else { self.model.tuning[i] };
        true
    }
    /// `getTuning`: `None` for unknown names; negative values are "not set".
    pub fn tuning(&self, name: &str) -> Option<f64> {
        tuning_index(name).map(|i| self.tuning[i])
    }
    fn tune(&self, name: &str) -> f64 {
        self.tuning(name).unwrap_or(1.)
    }
    fn tune_front(&self) -> f64 {
        let v = self.tune("hairFront");
        if v >= 0. { v } else { self.tune("hair") }
    }
    fn tune_back(&self) -> f64 {
        let v = self.tune("hairBack");
        if v >= 0. { v } else { self.tune("hair") }
    }
    /// `effectsOf(...).hairWave`.
    fn hair_wave(&self) -> f64 {
        let v = self.tune("hairWave");
        if self.physics_scale > 0. && v > 0. { v.min(1.5) } else { 0. }
    }
    /// The running springs and chains.
    pub fn dynamics(&self) -> &Dynamics {
        &self.dynamics
    }
    /// Restores saved springs; they must belong to this model's chains.
    pub fn restore_dynamics(&mut self, d: Dynamics) -> Result<()> {
        ensure!(
            d.chains.len() == self.dynamics.chains.len() && d.chains.iter().zip(&self.dynamics.chains).all(|(a, b)| a.rest == b.rest),
            "LivLiv dynamics do not match the model's chains"
        );
        self.dynamics = d;
        Ok(())
    }
    /// `resetPhysics`.
    pub fn reset_physics(&mut self) {
        let d = &mut self.dynamics;
        for c in &mut d.chains {
            c.reset();
        }
        (d.front, d.back, d.side, d.field) = Default::default();
        d.last_head = [0., 0.];
        d.drive.started = false;
    }
    /// A point that moves with the head (`rigid head`), in model space.
    fn head_point(&self, x: f64, y: f64, body: bool) -> [f64; 2] {
        let [cx, cy] = self.model.head.map(f64::from);
        let [fw, fh] = self.model.size.map(f64::from);
        let [mx, my, s] = self.movement.map(f64::from);
        let (sin, cos) = f64::from(self.shown(if body { "bodyZ" } else { "angleZ" })).to_radians().sin_cos();
        let dx = f64::from(self.shown(if body { "bodyX" } else { "angleX" })) * fw * 0.001;
        let dy = if body { 0. } else { -f64::from(self.shown("angleY")) * fh * 0.001 };
        [
            cx + mx * fw + s * (cos * (x - cx) - sin * (y - cy) + dx),
            cy - my * fh + s * (sin * (x - cx) + cos * (y - cy) + dy) - fh * (f64::from(self.shown("breath")) * 0.005 + f64::from(self.pulse("hop")) * 0.04),
        ]
    }
    /// `Puppet::stepPhysics` (hair springs and field) and `stepChains`.
    fn step_dynamics(&mut self, dt: f64) {
        let rig = &self.model.rig;
        let angle_x = f64::from(self.shown("angleX")).clamp(-30., 30.);
        let angle_z = f64::from(self.shown("angleZ")).clamp(-30., 30.);
        let (front_gain, back_gain, wave) = (self.tune_front(), self.tune_back(), self.hair_wave());
        let ps = self.physics_scale;
        let [cx, cy] = self.model.head.map(f64::from);
        if let Some(a) = self.model.hair_anchors {
            let ht = self.head_point(cx, a.hair_root_y, false);
            let fp = self.head_point(cx, cy, false);
            let d = &mut self.dynamics;
            let inv = 1. / dt.max(1e-4);
            let (vx, vy) = ((ht[0] - d.last_head[0]) * inv, (ht[1] - d.last_head[1]) * inv);
            d.last_head = ht;
            if rig.hair.drive.is_some() {
                d.drive.update(fp, dt);
            }
            let lim = a.ry * rig.hair_limit;
            let time = d.time;
            let run = |c: &mut SpringPair, k, kind: usize| {
                let s = ps * if kind == 1 { back_gain } else { front_gain };
                let wind = match kind {
                    2 => (time * 1.5 + 0.7).sin() * 1.2,
                    0 => (time * 1.9).sin() * 0.6,
                    _ => (time * 1.15).sin() * 1.8,
                } * s
                    * rig.wind;
                let drive = rig.hair.drive.map_or(0., |v| v[kind]);
                step_spring2(c, dt, k, &CHAIN_THROW, &Drive { vx, vy, ax: d.drive.ax, ay: d.drive.ay, drive, wind, grav: -angle_z * 0.2 * s, scale: s, limit: lim });
            };
            let (mut f, mut b, mut sd) = (d.front, d.back, d.side);
            run(&mut f, rig.hair.front, 0);
            run(&mut b, rig.hair.back, 1);
            if let Some(k) = rig.hair.side {
                run(&mut sd, k, 2);
            }
            (d.front, d.back, d.side) = (f, b, sd);
            let input = HairFieldInput {
                dt,
                time,
                angle_x,
                angle_z,
                front_gain,
                back_gain,
                wind_scale: rig.wind,
                limit: lim,
                physics_scale: ps,
                hair_wave: wave,
                vx,
                vy,
                ax: d.drive.ax,
                ay: d.drive.ay,
                full_body: false,
            };
            d.field.step(&rig.hair, &input);
        }
        if self.dynamics.chains.is_empty() || !(dt > 0.) {
            return;
        }
        let g = ps * back_gain;
        let roll = angle_z.to_radians() * rig.roll * self.tune("turn");
        let body_roll = f64::from(self.shown("bodyZ")).to_radians();
        let roots: Vec<ChainRoot> = rig
            .chains
            .iter()
            .map(|def| {
                let [rx, ry] = def.points[0];
                let p = self.head_point(rx, ry, def.to_body);
                let bias = def.bias.iter().map(|(e, w)| w * if *e == self.expression { f64::from(self.weight) } else { 0. }).sum::<f64>();
                ChainRoot { x: p[0], y: p[1], rho: if def.to_body { body_roll } else { roll }, bias, gain: g, wind: rig.wind, time: self.dynamics.time }
            })
            .collect();
        for ((c, def), root) in self.dynamics.chains.iter_mut().zip(&rig.chains).zip(&roots) {
            c.step(def, root, dt);
        }
    }
    /// The physics offsets of a layer's rest points, or `None` when the
    /// layer does not move with springs or chains.
    fn layer_offsets(&self, l: &Layer, rest: &[[f64; 2]]) -> Option<Vec<[f64; 2]>> {
        let rig = &self.model.rig;
        let indices: Vec<usize> = l.bones.iter().filter_map(|id| rig.chains.iter().position(|c| &c.id == id)).collect();
        let skin = Skin::bind(&self.dynamics.chains, &rig.chains, &indices, rest);
        let reaching = l.bones.iter().all(|id| rig.chains.iter().find(|c| &c.id == id).is_some_and(|c| c.reach.is_some()));
        let hair = matches!(l.group, Group::HairBack | Group::HairSide | Group::HairFront | Group::HairInner) && !l.rigid && (skin.is_none() || reaching);
        let anchors = self.model.hair_anchors.filter(|_| hair);
        if anchors.is_none() && skin.is_none() {
            return None;
        }
        let d = &self.dynamics;
        let [cx, cy] = self.model.head.map(f64::from);
        let (ps, wave) = (self.physics_scale, self.hair_wave());
        let (s_f, s_b) = (ps * self.tune_front(), ps * self.tune_back());
        let side_on = rig.hair.side.is_some();
        Some(
            rest.iter()
                .enumerate()
                .map(|(i, &[x, y])| {
                    let mut o = skin.as_ref().map_or([0., 0.], |s| s.offset(&d.chains, i));
                    if let Some(a) = anchors {
                        let rr = ((x - cx) / a.rx).hypot((y - cy) / a.ry);
                        let hair_top = a.neck_y - 0.1 * a.ry;
                        let hair_len = (a.bottom_y - hair_top).max(1.);
                        let tl = ((y - hair_top) / hair_len).clamp(0., 1.);
                        let (lp1, lp2) = (smooth(0., 0.55, tl), smooth(0.25, 1., tl).powf(1.3));
                        let f = smooth(0.95, 0.7, rr) * (1. - smooth(a.neck_y - 0.2 * a.ry, a.neck_y + 0.3 * a.ry, y));
                        let tb = smooth(a.hair_root_y + 0.25 * a.ry, cy + 0.7 * a.ry, y);
                        let inner = if l.group == Group::HairInner { 0.35 } else { 1. };
                        let (w1, w2) = ((f * tb + (1. - f) * lp1) * inner, (f * tb * tb + (1. - f) * lp2) * inner);
                        if w1 > 0. || w2 > 0. {
                            let (h, sd) = if wave > 0. {
                                let u = (x - cx) / a.rx.max(1.);
                                (d.field.sample(u, d.time, wave, s_f, s_b, &d.front, side_on.then_some(&d.side), &d.back), smooth(SIDE_AT0, SIDE_AT1, u.abs()))
                            } else {
                                let mut h = [0.; 12];
                                for (n, c) in [&d.front, &d.side, &d.back].into_iter().enumerate() {
                                    for k in 0..2 {
                                        h[4 * n + 2 * k] = c[k].x;
                                        h[4 * n + 2 * k + 1] = c[k].y;
                                    }
                                }
                                (h, if side_on { smooth(SIDE_AT0, SIDE_AT1, (x - cx).abs() / a.rx) } else { 0. })
                            };
                            let (ff, fs, fb) = (f * (1. - sd), f * sd, 1. - f);
                            o[0] += (h[0] * ff + h[4] * fs + h[8] * fb) * w1 + (h[2] * ff + h[6] * fs + h[10] * fb) * w2;
                            o[1] += (h[1] * ff + h[5] * fs + h[9] * fb) * w1 + (h[3] * ff + h[7] * fs + h[11] * fb) * w2;
                        }
                    }
                    o
                })
                .collect(),
        )
    }
    pub fn fit(&mut self, rect: [f32; 4], whole: bool) -> Result<()> {
        let [x, y, w, h] = rect;
        let [l, t, r, b] = self.bounds(whole);
        ensure!(w > 0. && h > 0., "invalid fit rectangle");
        let s = (w / (r - l)).min(h / (b - t));
        self.matrix = [s, 0., 0., s, x + w / 2. - s * (l + r) / 2., y + h - s * b];
        Ok(())
    }
    pub fn bounds(&self, whole: bool) -> [f32; 4] {
        if whole {
            [0., 0., self.model.size[0], self.model.size[1]]
        } else {
            self.model.frame
        }
    }
    pub fn advance(&mut self, ms: f32) {
        let dt = (ms / 1000.).clamp(0., 1.);
        self.time += dt;
        self.dynamics.time += f64::from(dt);
        for (_, sub) in equal_steps(f64::from(dt), 1. / 120.) {
            self.step_dynamics(sub);
        }
        self.blink += dt;
        if self.idle && self.time % 4. < dt {
            self.blink = self.time % 4.;
        }
        if let Some((_, _, t)) = &mut self.action {
            *t += dt;
            if *t >= 1. {
                self.action = None;
            }
        }
    }
    pub fn blink(&mut self) {
        self.blink = 0.;
    }
    pub fn acting(&self) -> bool {
        self.action.is_some()
    }
    pub fn act(&mut self, name: &str, strength: f32) -> bool {
        if !ACTIONS.contains(&name) {
            return false;
        }
        if name == "away" {
            self.away = !self.away;
        } else {
            self.action = Some((name.into(), strength.clamp(0., 2.), 0.));
        }
        true
    }
    fn pulse(&self, name: &str) -> f32 {
        self.action
            .as_ref()
            .filter(|a| a.0 == name)
            .map_or(0., |(_, v, t)| v * (t * std::f32::consts::PI).sin())
    }
    pub fn shown(&self, k: &str) -> f32 {
        let n = self.params.get(k).copied().unwrap_or(0.);
        match k {
            "eyeLOpen" | "eyeROpen" => {
                n * if self.blink < 0.075 {
                    1. - self.blink / 0.075
                } else {
                    ((self.blink - 0.075) / 0.12).min(1.)
                }
            }
            "angleX" => {
                n + 15. * self.pulse("shake") * (self.time * 15.).sin()
                    + if self.away { 20. } else { 0. }
            }
            "angleZ" => n + 12. * self.pulse("tilt"),
            "angleY" => n - 10. * (self.pulse("nod") + self.pulse("shy")),
            "breath" if self.idle => n + (1. + (self.time * 1.94).sin()) * 0.25,
            _ => n,
        }
    }
    pub fn set_toggle(&mut self, id: &str, on: bool) -> bool {
        let Some((_, group, _, _)) = self.model.toggles.iter().find(|t| t.0 == id) else {
            return false;
        };
        if on && !group.is_empty() {
            for (k, g, _, _) in &self.model.toggles {
                if group == g {
                    self.toggles.insert(k.clone(), false);
                }
            }
        }
        self.toggles.insert(id.into(), on);
        true
    }
    fn placement(&self, l: &Layer) -> (Affine2, f32, u32) {
        let [x, y, w, h] = l.rect;
        let [cx, cy] = self.model.head;
        let [fw, fh] = self.model.size;
        let [mx, my, s] = self.movement;
        let role = l.role.as_str();
        let eye =
            role.starts_with("eye_") || role.starts_with("iris_") || role.starts_with("shine_");
        let open = self
            .shown(if role.ends_with("_L") {
                "eyeLOpen"
            } else {
                "eyeROpen"
            })
            .clamp(0., 1.);
        let mut alpha =
            if self.hidden.contains(&l.id) || self.toggles.get(&l.toggle) == Some(&false) {
                0.
            } else {
                1.
            };
        let mut tex = l.texture;
        if role.starts_with("expr") {
            alpha *= if self.expression == l.expression {
                self.weight
            } else {
                0.
            };
        }
        if role.starts_with("lid_") {
            alpha *= 1. - open;
        }
        if eye {
            alpha *= open;
        }
        if role == "mouth" {
            let a = self.shown("mouthOpen").clamp(0., 1.);
            if a > 0.05 {
                tex = if l.frames.is_empty() {
                    l.talk.unwrap_or(tex)
                } else {
                    l.frames[((l.frames.len() - 1) as f32 * a).round() as usize]
                };
            }
        }
        let mut left = x;
        let mut top = y;
        if role.starts_with("iris_") || role.starts_with("shine_") {
            left += self.shown("eyeBallX") * w * 0.18;
            top += self.shown("eyeBallY") * h * 0.18;
        }
        let sy = if eye { open.max(0.001) } else { 1. };
        top += h * (1. - sy) * 0.5;
        let (sin, cos) = self
            .shown(if l.body { "bodyZ" } else { "angleZ" })
            .to_radians()
            .sin_cos();
        let dx = self.shown(if l.body { "bodyX" } else { "angleX" }) * fw * 0.001;
        let dy = if l.body {
            0.
        } else {
            -self.shown("angleY") * fh * 0.001
        };
        let x0 = cx + mx * fw + s * (cos * (left - cx) - sin * (top - cy) + dx);
        let y0 = cy - my * fh + s * (sin * (left - cx) + cos * (top - cy) + dy)
            - fh * (self.shown("breath") * 0.005 + self.pulse("hop") * 0.04);
        (
            [
                s * cos * w,
                s * sin * w,
                -s * sin * h * sy,
                s * cos * h * sy,
                x0,
                y0,
            ],
            alpha,
            tex,
        )
    }
    pub fn frame(&self, size: [u32; 2]) -> Result<PuppetFrame> {
        let mut f = PuppetFrame {
            size: self.model.size,
            stored_rgb: true,
            coverage_masks: true,
            textures: self.model.names.clone(),
            ..Default::default()
        };
        for l in &self.model.layers {
            let (m, alpha, texture) = self.placement(l);
            let masks = if l.clip.is_empty() {
                vec![]
            } else {
                vec![
                    self.model
                        .layers
                        .iter()
                        .position(|v| v.id == l.clip)
                        .context("unknown LivLiv clip layer")?,
                ]
            };
            let (uvs, positions, indices) = self.mesh(l, m);
            f.parts.push(FramePart {
                id: l.id.clone(),
                texture,
                colors: vec![[1., 1., 1., alpha]; positions.len()],
                positions,
                uvs,
                indices,
                screen: vec![],
                blend: PartBlend::Normal,
                masks,
                alpha_transfer: None,
                invert_mask: false,
                visible: alpha > 0.,
            });
        }
        f.into_canvas(size.map(|n| n as f32), self.matrix)
    }
    /// The quad of a layer, or a lattice mesh carrying its spring and
    /// chain offsets (cells of `rig.lattice`, default
    /// `max(6, round(max(canvas) / 128))`).
    fn mesh(&self, l: &Layer, m: Affine2) -> (Vec<[f32; 2]>, Vec<[f32; 2]>, Vec<u32>) {
        let quad = || {
            let uvs = vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
            let positions = uvs.iter().map(|v| transform_point(m, *v)).collect();
            (uvs, positions, vec![0, 1, 2, 0, 2, 3])
        };
        let [x, y, w, h] = l.rect.map(f64::from);
        let cell = self.model.rig.lattice.unwrap_or_else(|| (f64::from(self.model.size[0].max(self.model.size[1])) / 128.).round().max(6.));
        let (cols, rows) = (((w / cell).ceil() as usize).clamp(1, 256), ((h / cell).ceil() as usize).clamp(1, 256));
        let uvs: Vec<[f32; 2]> = (0..=rows).flat_map(|r| (0..=cols).map(move |c| [c as f32 / cols as f32, r as f32 / rows as f32])).collect();
        let rest: Vec<[f64; 2]> = uvs.iter().map(|u| [x + f64::from(u[0]) * w, y + f64::from(u[1]) * h]).collect();
        let Some(offsets) = self.layer_offsets(l, &rest) else { return quad() };
        let s = self.movement[2];
        let positions = uvs
            .iter()
            .zip(&offsets)
            .map(|(u, o)| {
                let p = transform_point(m, *u);
                [p[0] + s * o[0] as f32, p[1] + s * o[1] as f32]
            })
            .collect();
        let mut indices = Vec::with_capacity(cols * rows * 6);
        let at = |c: usize, r: usize| (r * (cols + 1) + c) as u32;
        for r in 0..rows {
            for c in 0..cols {
                let (a, b, d, e) = (at(c, r), at(c + 1, r), at(c, r + 1), at(c + 1, r + 1));
                indices.extend([a, b, d, b, e, d]);
            }
        }
        (uvs, positions, indices)
    }
    fn alpha(&self, l: &Layer, point: [f32; 2]) -> u8 {
        let (m, a, t) = self.placement(l);
        let Some(inv) = invert_affine(m) else {
            return 0;
        };
        let [x, y] = transform_point(inv, point);
        if !(0.0..1.).contains(&x) || !(0.0..1.).contains(&y) {
            return 0;
        }
        let image = &self.model.textures[t as usize];
        let [w, h] = image.size;
        let at = (((y * h as f32) as u32).min(h - 1) * w + ((x * w as f32) as u32).min(w - 1)) * 4;
        (image.rgba[at as usize + 3] as f32 * a) as u8
    }
    pub fn hits(&self, pos: [f32; 2]) -> Vec<String> {
        let Some(inv) = invert_affine(self.matrix) else {
            return vec![];
        };
        let p = transform_point(inv, pos);
        let mut hits = vec![];
        let mut solid = 0;
        for l in self.model.layers.iter().rev() {
            let a = self.alpha(l, p);
            if a < 8
                || self
                    .model
                    .layers
                    .iter()
                    .find(|v| v.id == l.clip)
                    .is_some_and(|m| self.alpha(m, p) < 128)
            {
                continue;
            }
            hits.push(l.id.clone());
            if a >= 128 {
                solid += 1;
                if solid == 2 {
                    break;
                }
            }
        }
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &[u8] = br#"{
        "format":"livliv-model","version":4,"name":"t","canvas":[256,256],
        "anchors":{"head":{"cx":128,"cy":80,"rx":40,"ry":48},"face":[88,40,168,130],
            "neck_y":130,"top_y":20,"bottom_y":250,"hair_root_y":40},
        "rig":{"chains":[{"id":"tail","points":[[128,140],[128,180],[128,220]],"k":[60,30],
            "damp":3,"drive":0.02,"hang":0.5,"wind":0,"attach":"body"}]},
        "tuning":{"hair_back":1.5},
        "layers":[
            {"id":"back","texture":"t.png","group":"hair_back","x":64,"y":30,"w":128,"h":200},
            {"id":"tail","texture":"t.png","group":"body","bones":["tail"],"x":108,"y":140,"w":40,"h":90},
            {"id":"face","texture":"t.png","x":88,"y":40,"w":80,"h":90}]
    }"#;

    fn player() -> Player {
        let model = Model::load(MODEL, "en", |_| Ok(SnapshotTexture { size: [1, 1], rgba: Arc::from(&[255u8; 4][..]) })).unwrap();
        Player::new(Arc::new(model))
    }
    fn part<'a>(f: &'a PuppetFrame, id: &str) -> &'a FramePart {
        f.parts.iter().find(|p| p.id == id).unwrap()
    }

    fn swing(p: &mut Player) -> PuppetFrame {
        p.advance(16.);
        p.reset_physics();
        for i in 0..30 {
            p.params.insert("angleX".into(), if i < 10 { 3. * i as f32 } else { 30. });
            p.params.insert("bodyX".into(), if i < 10 { i as f32 } else { 10. });
            p.params.insert("bodyZ".into(), if i < 10 { i as f32 } else { 10. });
            p.advance(16.);
        }
        p.frame([256, 256]).unwrap()
    }

    #[test]
    fn hair_springs_and_chains_move_their_layers() {
        let mut p = player();
        assert_eq!(p.tuning("hair_back"), Some(1.5));
        let mut still = player();
        still.physics_scale = 0.;
        let (moved, rigid) = (swing(&mut p), swing(&mut still));
        assert_eq!(part(&moved, "face").positions.len(), 4);
        assert!(part(&moved, "back").positions.len() > 4);
        let shift = |id: &str| {
            let (a, b) = (part(&rigid, id), part(&moved, id));
            a.positions.iter().zip(&b.positions).map(|(x, y)| (x[0] - y[0]).abs().max((x[1] - y[1]).abs())).fold(0f32, f32::max)
        };
        assert!(shift("back") > 0.5, "{}", shift("back"));
        assert!(shift("tail") > 0.1, "{}", shift("tail"));
        assert_eq!(shift("face"), 0.);
        assert!(p.dynamics().chains[0].moving);
        let saved = p.dynamics().clone();
        let mut q = player();
        q.restore_dynamics(saved).unwrap();
        assert_eq!(q.dynamics(), p.dynamics());
        assert!(p.set_tuning("hairBack", f64::NAN) && p.tuning("hairBack") == Some(1.5));
        assert!(!p.set_tuning("nope", 1.));
    }

    #[test]
    fn an_unknown_group_fails_the_model() {
        let bad = String::from_utf8_lossy(MODEL).replace("\"group\":\"body\"", "\"group\":\"tailbone\"");
        assert!(Model::load(bad.as_bytes(), "en", |_| Ok(SnapshotTexture { size: [1, 1], rgba: Arc::from(&[255u8; 4][..]) })).is_err());
    }
}
