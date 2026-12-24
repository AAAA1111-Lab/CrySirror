// SPDX-License-Identifier: MPL-2.0
//! wamsoft/krkrlive2d 4cd50a5fa45eb08b77094428c271a54eb90e19e3.
//! Motion groups follow wtnbgo/live2d 195392657cef7c8a89c42cfc2c0bae2eb976697e
//! src/LAppModel.cpp. Only motions in the loaded model settings are available.
use super::*;
use crysirror_puppet_live2d::{
    effects::EyeBlink,
    frame,
    motion::{Kind, MotionManager},
    user_model::UserModel,
};

struct Data {
    settings: Vec<u8>,
    deps: BTreeMap<String, Vec<u8>>,
    textures: Vec<SnapshotTexture>,
    groups: Vec<String>,
    names: BTreeMap<String, String>,
    expressions: Vec<String>,
}
#[derive(Clone, Default)]
struct Track {
    manager: MotionManager,
    name: String,
    loop_flag: i64,
}
fn motion_basename(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .split('.')
        .next()
        .unwrap_or_default()
}
pub(super) struct Player {
    data: Arc<Data>,
    user: UserModel,
    matrix: [f32; 6],
    scale: f32,
    voice: f64,
    weight: f64,
    expression: String,
    tracks: BTreeMap<String, Track>,
    events: Vec<String>,
    params: BTreeMap<usize, f64>,
    parts: BTreeMap<usize, f64>,
}
impl Player {
    fn new(data: Arc<Data>, mut user: UserModel) -> Self {
        user.model.update();
        Self {
            data,
            user,
            matrix: [1., 0., 0., 1., 0., 0.],
            scale: 1.,
            voice: 0.,
            weight: 1.,
            expression: String::new(),
            tracks: BTreeMap::new(),
            events: vec![],
            params: BTreeMap::new(),
            parts: BTreeMap::new(),
        }
    }
    fn load(mut files: Files, settings: Vec<u8>) -> anyhow::Result<Self> {
        let mut deps = BTreeMap::new();
        let user = UserModel::load(&settings, &mut |name| {
            let bytes = files.read(name)?;
            deps.insert(name.to_string(), bytes.clone());
            Ok(bytes)
        })?;
        let textures = user
            .textures
            .iter()
            .map(|n| files.texture(n))
            .collect::<anyhow::Result<Vec<_>>>()?;
        let mut groups = vec!["main".to_owned(), "diff".to_owned(), "Idle".to_owned()];
        let mut names = BTreeMap::new();
        let root: serde_json::Value =
            serde_json::from_slice(settings.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&settings))?;
        if let Some(defs) = root["FileReferences"]["Motions"].as_object() {
            for (group, items) in defs {
                for (i, m) in items.as_array().into_iter().flatten().enumerate() {
                    if let Some(path) = m["File"].as_str() {
                        names.insert(format!("{group}_{i}"), motion_basename(path).to_owned());
                    }
                }
            }
        }
        for name in &user.motion_order {
            if let Some((g, _)) = name.rsplit_once('_')
                && !groups.iter().any(|s| s == g)
            {
                groups.push(g.to_string());
            }
        }
        let expressions = user.expressions.keys().cloned().collect();
        Ok(Self::new(
            Arc::new(Data {
                settings,
                deps,
                textures,
                groups,
                names,
                expressions,
            }),
            user,
        ))
    }
    fn step(&mut self, dt: f64) {
        let ids = self.user.lip_sync_ids.clone();
        let (main, diff): (Vec<_>, Vec<_>) = self
            .tracks
            .iter_mut()
            .partition(|(g, _)| !matches!(g.as_str(), "diff" | "Idle"));
        self.user.update_tracks(
            dt,
            main.into_iter().map(|(_, t)| &mut t.manager),
            diff.into_iter().map(|(_, t)| &mut t.manager),
            |m| {
                for (&i, &n) in &self.params {
                    m.set(i, n, 1.);
                }
                for (&i, &n) in &self.parts {
                    m.set_part_opacity(i, n);
                }
                if self.voice != 0. {
                    for id in &ids {
                        m.add_id(id, self.voice, self.weight);
                    }
                }
            },
        );
        self.events.clear();
        for (group, t) in &mut self.tracks {
            if matches!(group.as_str(), "diff" | "Idle") {
                t.manager.events.clear()
            } else {
                self.events.append(&mut t.manager.events)
            }
        }
        self.tracks.retain(|_, t| !t.manager.finished());
    }
    fn index(&self, v: &V, part: bool) -> Result<usize> {
        let moc = self.user.model.core.moc();
        let ids = if part {
            &moc.parts.ids
        } else {
            &moc.parameters.ids
        };
        match v {
            V::String(s) => ids.iter().position(|id| id == s),
            _ => usize::try_from(v.to_integer()?)
                .ok()
                .filter(|&n| n < ids.len()),
        }
        .ok_or_else(|| err("Live2D parameter or part not found"))
    }
    fn draw(&self, [w, h]: [u32; 2]) -> anyhow::Result<PuppetFrame> {
        let frame = frame::frame(&self.user.model.core, &self.user.textures);
        let [a, b, c, d, x, y] = self.matrix;
        let [cx, cy] = self.user.model.core.moc().canvas.origin;
        let s = self.scale;
        frame.into_canvas(
            [w as f32, h as f32],
            [
                a * s,
                b * s,
                c * s,
                d * s,
                x + w as f32 * 0.5 - (a * cx + c * cy) * s,
                y + h as f32 * 0.5 - (b * cx + d * cy) * s,
            ],
        )
    }
}
fn install_model(p: Player) -> Publish {
    Box::new(move |rt, h| {
        let models = &mut rt.host_mut().visuals.live;
        if !models.contains_key(&h.0) && models.len() >= 16 {
            return Err(err("Live2D model limit"));
        }
        models.insert(h.0, p);
        Ok(())
    })
}
fn duplicate(rt: &mut Rt, h: H, source: H, return_clone: bool) -> Result<V> {
    let p = rt
        .host()
        .visuals
        .live
        .get(&source.0)
        .ok_or_else(|| err("Live2D source missing"))?;
    let data = p.data.clone();
    let tracks = p.tracks.clone();
    let params = p.user.model.core.parameters.clone();
    let parts = p.user.model.core.part_opacities.clone();
    let (matrix, scale, expression, overrides, part_overrides) = (
        p.matrix,
        p.scale,
        p.expression.clone(),
        p.params.clone(),
        p.parts.clone(),
    );
    submit(rt, h, move |cancel| {
        let user = UserModel::load(&data.settings, &mut |name| {
            cancel.check()?;
            data.deps
                .get(name)
                .cloned()
                .context("missing model dependency")
        })?;
        let mut p = Player::new(data, user);
        p.user.model.core.parameters = params;
        p.user.model.core.part_opacities = parts;
        p.user.model.save_parameters();
        p.user.model.update();
        p.tracks = tracks;
        p.matrix = matrix;
        p.scale = scale;
        p.params = overrides;
        p.parts = part_overrides;
        if let Some(m) = p.user.expressions.get(&expression) {
            p.user.expression_manager.start(m.clone());
            p.expression = expression;
        }
        let install = install_model(p);
        Ok(Box::new(move |rt: &mut Rt, h: H| {
            install(rt, h)?;
            if return_clone {
                rt.set_resume_value(V::Object(h));
            }
            Ok(())
        }))
    })
}
fn call(rt: &mut Rt, h: H, a: &[V], name: &str) -> Result<V> {
    match name {
        "clear" => {
            rt.host_mut().visuals.live.remove(&h.0);
            return Ok(V::Void);
        }
        "load" => {
            let source = rt
                .host()
                .storage()?
                .model_source(&text(a, 0)?)
                .map_err(err)?;
            return submit(rt, h, move |cancel| {
                let (files, settings) = Files::open(source, ".model3.json", cancel)?;
                Ok(install_model(Player::load(files, settings)?))
            });
        }
        "loadModel" => return duplicate(rt, h, obj(a, 0)?, false),
        "clone" => {
            let device = rt.object_member(h, "__device");
            let (class, args) = if device.object_handle().is_some() {
                ("Live2DPlayer", vec![device])
            } else {
                ("Live2DModel", vec![])
            };
            let result = rt.construct(rt.global_member(class), args)?;
            duplicate(
                rt,
                result.object_handle().ok_or_else(|| err("clone failed"))?,
                h,
                true,
            )?;
            return Ok(V::Void);
        }
        "render" => {
            let size = scene_size(rt, h)?;
            let p = rt
                .host()
                .visuals
                .live
                .get(&h.0)
                .ok_or_else(|| err("no Live2D model"))?;
            let (frame, textures) = (p.draw(size).map_err(err)?, p.data.textures.clone());
            return publish(rt, frame, textures);
        }
        _ => (),
    }
    let Some(p) = rt.host_mut().visuals.live.get_mut(&h.0) else {
        return match name {
            "canSync" | "isPlaying" | "isMosaicModel" => Ok(V::Integer(0)),
            n if n.ends_with("Count") => Ok(V::Integer(0)),
            _ => Err(err("no Live2D model")),
        };
    };
    let idx = |i| -> Result<usize> { usize::try_from(arg(a, i)?.to_integer()?).map_err(err) };
    Ok(match name {
        "setScale" => {
            p.scale = num(a, 0)? as f32;
            V::Void
        }
        "getScale" => V::Real(p.scale.into()),
        "setMatrix" => {
            for (v, i) in p.matrix.iter_mut().zip([0, 3, 1, 4, 2, 5]) {
                *v = num(a, i)? as f32;
            }
            V::Void
        }
        "getExpressionCount" => V::Integer(p.data.expressions.len() as i64),
        "getExpressionName" => {
            V::String(p.data.expressions.get(idx(0)?).cloned().unwrap_or_default())
        }
        "setExpression" | "fixExpression" => {
            let key = text(a, 0)?;
            if key.is_empty() {
                p.user.expression_manager.stop_all();
            } else {
                let mut m = p
                    .user
                    .expressions
                    .get(&key)
                    .ok_or_else(|| err("missing expression"))?
                    .clone();
                if name == "fixExpression" {
                    Arc::make_mut(&mut m).fade_in = 0.;
                    p.user.expression_manager.stop_all();
                }
                p.user.expression_manager.start(m);
            }
            p.expression = key;
            V::Void
        }
        "getExpression" => V::String(p.expression.clone()),
        "getMotionGroupCount" => V::Integer(p.data.groups.len() as i64),
        "getMotionGroupName" => V::String(p.data.groups.get(idx(0)?).cloned().unwrap_or_default()),
        "getMotionCount" => {
            let g = text(a, 0)?;
            V::Integer(
                p.user
                    .motion_order
                    .iter()
                    .filter(|s| s.rsplit_once('_').is_some_and(|x| x.0 == g))
                    .count() as i64,
            )
        }
        "getMotionName" => {
            let key = format!("{}_{}", text(a, 0)?, idx(1)?);
            V::String(p.data.names.get(&key).cloned().unwrap_or_default())
        }
        "startMotion" => {
            let group = text(a, 0)?;
            let key = match arg(a, 1)? {
                V::String(name) => p
                    .user
                    .motion_order
                    .iter()
                    .find(|key| {
                        key.rsplit_once('_').is_some_and(|(g, _)| g == group)
                            && (*key == name || p.data.names.get(*key) == Some(name))
                    })
                    .cloned()
                    .ok_or_else(|| err("missing motion in group"))?,
                _ => format!("{group}_{}", idx(1)?),
            };
            let mut m = p
                .user
                .motions
                .get(&key)
                .ok_or_else(|| err("missing motion"))?
                .clone();
            let loop_flag = a.get(2).map(V::to_integer).transpose()?.unwrap_or(-1);
            let motion = Arc::make_mut(&mut m);
            if loop_flag >= 0
                && let Kind::Curves(c) = &mut motion.kind
            {
                c.is_loop = loop_flag != 0;
                c.is_loop_fade_in = false;
            }
            // Driver overrides are seconds, and fade-out defaults to fade-in.
            if a.len() > 3 {
                let fade = num(a, 3)?;
                if fade > 0. {
                    motion.fade_in = fade;
                    motion.fade_out = fade;
                }
            }
            if a.len() > 4 {
                let fade = num(a, 4)?;
                if fade >= 0. {
                    motion.fade_out = fade;
                }
            }
            let name = p
                .data
                .names
                .get(&key)
                .ok_or_else(|| err("missing motion file name"))?;
            let track = p.tracks.entry(group.clone()).or_default();
            if track.manager.entries.len() >= 256 {
                return Err(err("motion crossfade limit"));
            }
            track.name = format!(
                "{}.{name}",
                if group.is_empty() {
                    "main"
                } else {
                    group.as_str()
                }
            );
            track.loop_flag = loop_flag;
            track.manager.start(m);
            V::Void
        }
        "stopMotion" => {
            let group = if a.is_empty() {
                String::new()
            } else {
                text(a, 0)?
            };
            if group.is_empty() {
                p.tracks.clear()
            } else {
                p.tracks.remove(&group);
            }
            V::Void
        }
        "getCurrentMotions" => {
            let fields: Vec<_> = p
                .tracks
                .values()
                .map(|t| {
                    [
                        ("name", V::String(t.name.clone())),
                        ("loop", V::Integer(t.loop_flag)),
                    ]
                })
                .collect();
            let items: Vec<_> = fields.iter().map(|x| dict(rt, x)).collect();
            return Ok(array(rt, items));
        }
        "isPlaying" => V::Integer(
            if a.is_empty() {
                !p.tracks.is_empty()
            } else {
                p.tracks.contains_key(&text(a, 0)?)
            }
            .into(),
        ),
        "getParameterCount" => V::Integer(p.user.model.parameter_count() as i64),
        "getPartCount" => V::Integer(p.user.model.core.part_opacities.len() as i64),
        "getParameterInfo" | "getPartInfo" => {
            let part = name == "getPartInfo";
            let i = p.index(arg(a, 0)?, part)?;
            let m = p.user.model.core.moc();
            let id = if part {
                &m.parts.ids[i]
            } else {
                &m.parameters.ids[i]
            };
            let mut fields = vec![
                ("id", V::String(id.clone())),
                ("name", V::String(id.clone())),
            ];
            if part {
                fields.push(("value", V::Real(p.user.model.part_opacity(i))))
            } else {
                for (k, n) in [
                    ("min", m.parameters.min[i]),
                    ("max", m.parameters.max[i]),
                    ("default", m.parameters.default[i]),
                ] {
                    fields.push((k, V::Real(n.into())));
                }
            }
            return Ok(dict(rt, &fields));
        }
        "getParameterValue" => V::Real(p.user.model.get(p.index(arg(a, 0)?, false)?)),
        "getPartValue" => V::Real(p.user.model.part_opacity(p.index(arg(a, 0)?, true)?)),
        "setParameterValue" | "setDiffParameterValue" => {
            let i = p.index(arg(a, 0)?, false)?;
            let v = num(a, 1)?
                + if name == "setDiffParameterValue" {
                    p.user.model.get(i)
                } else {
                    0.
                };
            p.params.insert(i, v);
            p.user.model.set(i, v, 1.);
            p.user.model.update();
            V::Void
        }
        "setPartValue" => {
            let i = p.index(arg(a, 0)?, true)?;
            let v = num(a, 1)?.clamp(0., 1.);
            p.parts.insert(i, v);
            p.user.model.set_part_opacity(i, v);
            p.user.model.update();
            V::Void
        }
        "progress" => {
            p.step((num(a, 0)? / 1000.).clamp(0., 5.));
            V::Void
        }
        "canSync" => V::Integer(1),
        "sync" => {
            p.user.model.update();
            V::Void
        }
        "setVoiceValue" => {
            p.voice = num(a, 0)?;
            V::Void
        }
        "setVoiceWeight" => {
            p.weight = num(a, 0)?.clamp(0., 1.);
            V::Void
        }
        "addLipSyncId" | "addEyeBlinkId" => {
            let id = p.user.model.core.moc().parameters.ids[p.index(arg(a, 0)?, false)?].clone();
            if name == "addLipSyncId" {
                if !p.user.lip_sync_ids.contains(&id) {
                    p.user.lip_sync_ids.push(id);
                }
            } else {
                let blink = p
                    .user
                    .eye_blink
                    .get_or_insert_with(|| EyeBlink::new(vec![], 1));
                if !blink.ids.contains(&id) {
                    blink.ids.push(id);
                }
            }
            V::Void
        }
        "setBlinkingMode" | "setBlinkingSettings" | "setBlinkingInterval" => {
            let eye = p
                .user
                .eye_blink
                .get_or_insert_with(|| EyeBlink::new(vec![], 1));
            match name {
                "setBlinkingMode" => eye.enabled = arg(a, 0)?.is_truthy(),
                "setBlinkingInterval" => eye.interval = num(a, 0)? / 1000.,
                _ => {
                    eye.closing = num(a, 0)? / 1000.;
                    eye.closed = num(a, 1)? / 1000.;
                    eye.opening = num(a, 2)? / 1000.;
                }
            }
            V::Void
        }
        "getEventCount" => V::Integer(p.events.len() as i64),
        "getEventName" => V::String(p.events.get(idx(0)?).cloned().unwrap_or_default()),
        _ => return Err(err("unsupported Live2D operation")),
    })
}
pub(crate) fn install(rt: &mut Rt) {
    for class in ["Live2DDevice", "Live2DModel", "Live2DPlayer"] {
        let ctor = rt.alloc_native_constructor(move |rt: &mut Rt, t: Option<H>, a: Vec<V>| {
            let h = instance(rt, t, class);
            if class == "Live2DDevice" {
                device(rt, h, &a)?;
            } else {
                if class == "Live2DPlayer" {
                    rt.set_object_member(h, "__device", V::Object(obj(&a, 0)?));
                }
                for name in [
                    "load",
                    "clear",
                    "clone",
                    "getExpressionCount",
                    "getExpressionName",
                    "setExpression",
                    "getExpression",
                    "fixExpression",
                    "getMotionGroupCount",
                    "getMotionGroupName",
                    "getMotionCount",
                    "getMotionName",
                    "startMotion",
                    "stopMotion",
                    "getCurrentMotions",
                    "getParameterCount",
                    "getParameterInfo",
                    "getParameterValue",
                    "setParameterValue",
                    "setDiffParameterValue",
                    "progress",
                    "canSync",
                    "sync",
                    "addLipSyncId",
                    "addEyeBlinkId",
                    "isPlaying",
                    "getPartCount",
                    "getPartInfo",
                    "getPartValue",
                    "setPartValue",
                    "getEventCount",
                    "getEventName",
                ]
                .into_iter()
                .chain(
                    [
                        "render",
                        "loadModel",
                        "setScale",
                        "getScale",
                        "setMatrix",
                        "setVoiceValue",
                        "setVoiceWeight",
                        "setBlinkingInterval",
                        "setBlinkingSettings",
                        "setBlinkingMode",
                    ]
                    .into_iter()
                    .filter(move |_| class == "Live2DPlayer"),
                ) {
                    rt.register_object_native(h, name, move |rt: &mut Rt, t, a: Vec<V>| {
                        let h = this_of(rt, t, name)?;
                        call(rt, h, &a, name)
                    });
                }
            }
            Ok(V::Object(h))
        });
        rt.add_object_class_info(ctor, class);
        rt.set_global_member(class, V::Object(ctor));
    }
}
