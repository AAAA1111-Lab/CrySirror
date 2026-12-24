// SPDX-License-Identifier: MPL-2.0 AND Apache-2.0
//! LivLiv JSON layers and parameter-driven mesh frames. Rust adaptation of
//! wamsoft/krkrlivliv 167b98e4e495274f8a39b3aad992563d3035758b, core/Model.cpp,
//! Params.cpp and PuppetDraw.cpp. Copyright 2026 LivLiv. Notices and terms in
//! docs/third-party/livliv-{notice,license}.txt. Uses a reduced pose model,
//! without keyform files, chain simulation or full-body dynamics.
use crate::{FramePart, PartBlend, PuppetFrame, cpu_snapshot::SnapshotTexture};
use anyhow::{Context, Result, ensure};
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
pub struct Layer {
    pub id: String,
    pub name: String,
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
}
fn string(v: &J) -> String {
    v.as_str().unwrap_or_default().to_owned()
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
            layers.push(Layer {
                id,
                name: label(layer),
                rect,
                texture,
                talk,
                frames,
                role: string(&layer["role"]),
                body: layer["group"] == "body",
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
        Ok(Self {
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
    time: f32,
    blink: f32,
    action: Option<(String, f32, f32)>,
}
impl Player {
    pub fn new(model: Arc<Model>) -> Self {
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
        }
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
            let uvs = vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
            f.parts.push(FramePart {
                id: l.id.clone(),
                texture,
                positions: uvs.iter().map(|v| transform_point(m, *v)).collect(),
                uvs,
                indices: vec![0, 1, 2, 0, 2, 3],
                colors: vec![[1., 1., 1., alpha]; 4],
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
