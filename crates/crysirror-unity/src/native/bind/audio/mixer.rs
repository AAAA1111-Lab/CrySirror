// SPDX-License-Identifier: MPL-2.0
//! Unity release mixer constants. Snapshot and group PPtrs identify the
//! objects, GUIDs identify rows in the separately packed constant tables.
use super::*;
use managed::{Fields, Value as Field};

const MIX: &str = "UnityEngine.Audio.AudioMixer";
const GROUP: &str = "UnityEngine.Audio.AudioMixerGroup";
const SNAP: &str = "UnityEngine.Audio.AudioMixerSnapshot";

fn fields(v: &Field) -> R<&Fields> {
    if let Field::Struct(f) = v {
        Ok(f)
    } else {
        Err(host("invalid mixer row"))
    }
}
fn guid(f: &Fields) -> R<[u32; 4]> {
    let mut v = [0; 4];
    for (i, word) in v.iter_mut().enumerate() {
        *word = f
            .int(&format!("data[{i}]"))
            .ok_or_else(|| host("invalid mixer GUID"))? as u32;
    }
    Ok(v)
}
fn guids(f: &Fields, key: &str) -> R<Vec<[u32; 4]>> {
    f.array(key)
        .unwrap_or_default()
        .iter()
        .map(|v| guid(fields(v)?))
        .collect()
}
fn words(f: &Fields, key: &str) -> R<Vec<u32>> {
    f.array(key)
        .unwrap_or_default()
        .iter()
        .map(|v| match v {
            Field::Int(n) => Ok(*n as u32),
            _ => Err(host("invalid mixer integer array")),
        })
        .collect()
}
fn list(e: &Engine, vm: &mut Runtime, id: i32, key: &str) -> R<Vec<i32>> {
    let (data, file) = props::component_fields(e, id)?;
    let mut out = Vec::new();
    for v in data.array(key).unwrap_or_default() {
        let Field::PPtr(p) = v else {
            return Err(host("expected mixer pointer"));
        };
        let obj = props::resolve_pointer(e, vm, file, Some(*p))?;
        if let Some(id) = e.world()?.try_id(&obj) {
            out.push(id);
        }
    }
    Ok(out)
}
fn lookup_groups(e: &Engine, vm: &mut Runtime, a: &[Value]) -> R<Option<Value>> {
    let id = e.world()?.id(&a[0])?;
    let query = if a[1].is_null() {
        String::new()
    } else {
        text(vm, &a[1])?.to_lowercase()
    };
    let mut stack = Vec::new();
    if let Some(master) = props::object_id(e, vm, id, "m_MasterGroup")? {
        stack.push((master, String::new()));
    }
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    while let Some((group, mut path)) = stack.pop() {
        if !seen.insert(group) || path.len() > 16384 {
            return Err(host("invalid mixer group tree"));
        }
        if !path.is_empty() {
            path.push('/');
        }
        path.push_str(&e.world()?.obj(group)?.name);
        if path.to_lowercase().contains(&query) {
            result.push(e.world()?.wrapper(group)?);
        }
        for child in list(e, vm, group, "m_Children")?.into_iter().rev() {
            stack.push((child, path.clone()));
        }
    }
    let ty = e.managed_type(vm, GROUP)?;
    Ok(Some(Value::Object(vm.new_array(ty, result)?)))
}

struct Group {
    parent: Option<usize>,
    volume: usize,
    pitch: usize,
    mute: bool,
    solo: bool,
}
struct Snapshot {
    values: Vec<f32>,
    custom: bool,
}
#[derive(Default)]
pub(super) struct State {
    exposed: HashMap<u32, usize>,
    overrides: HashMap<usize, f32>,
    snapshots: HashMap<[u32; 4], Snapshot>,
    groups: Vec<Group>,
    ids: Vec<[u32; 4]>,
    from: Vec<f32>,
    to: Vec<f32>,
    started: f64,
    duration: f64,
    unscaled: bool,
}
impl State {
    fn load(e: &Engine, vm: &mut Runtime, id: i32) -> R<Self> {
        let (data, _) = props::component_fields(e, id)?;
        let mut s = Self {
            unscaled: data.int("m_UpdateMode") == Some(1),
            ..Self::default()
        };
        let Some(c) = data.fields("m_MixerConstant") else {
            return Ok(s);
        };
        s.ids = guids(c, "groupGUIDs")?;
        for g in c.array("groups").unwrap_or_default() {
            let g = fields(g)?;
            s.groups.push(Group {
                parent: g
                    .int("parentConstantIndex")
                    .and_then(|n| usize::try_from(n).ok()),
                volume: g.int("volumeIndex").unwrap_or(-1) as usize,
                pitch: g.int("pitchIndex").unwrap_or(-1) as usize,
                mute: g.bool("mute").unwrap_or(false),
                solo: g.bool("solo").unwrap_or(false),
            });
        }
        let ids = guids(c, "snapshotGUIDs")?;
        let rows = c.array("snapshots").unwrap_or_default();
        if ids.len() != rows.len() || s.ids.len() != s.groups.len() {
            return Err(host("mixer constant table size mismatch"));
        }
        for (key, row) in ids.iter().zip(rows) {
            let row = fields(row)?;
            let values = match row.get("values") {
                Some(Field::Floats(v)) => v.clone(),
                Some(Field::Array(v)) => v
                    .iter()
                    .map(|x| match x {
                        Field::Float(n) => Ok(*n as f32),
                        _ => Err(host("invalid snapshot value")),
                    })
                    .collect::<R<Vec<_>>>()?,
                _ => return Err(host("missing mixer snapshot values")),
            };
            if values.iter().any(|v| !v.is_finite()) {
                return Err(host("nonfinite snapshot"));
            }
            let custom = words(row, "transitionTypes")?.iter().any(|v| *v != 0);
            s.snapshots.insert(*key, Snapshot { values, custom });
        }
        let initial = match props::object_id(e, vm, id, "m_StartSnapshot")? {
            Some(snap) => Some(object_guid(e, snap, "m_SnapshotID")?),
            None => ids.first().copied(),
        };
        if let Some(key) = initial {
            s.to = s
                .snapshots
                .get(&key)
                .ok_or_else(|| host("missing mixer start snapshot"))?
                .values
                .clone();
        }
        let names = words(c, "exposedParameterNames")?;
        let indices = words(c, "exposedParameterIndices")?;
        if names.len() != indices.len() {
            return Err(host("mixer parameter count mismatch"));
        }
        for (name, idx) in names.into_iter().zip(indices) {
            if idx as usize >= s.to.len() {
                return Err(host("invalid mixer parameter index"));
            }
            s.exposed.insert(name, idx as usize);
        }
        Ok(s)
    }
    fn time(&self, e: &Engine) -> R<f64> {
        let clock = e.clock()?;
        Ok(if self.unscaled {
            clock.unscaled_time
        } else {
            clock.time
        })
    }
    fn value(&self, index: usize, time: f64) -> Option<f32> {
        let target = *self.to.get(index)?;
        if self.duration <= 0. {
            return Some(target);
        }
        let t = ((time - self.started) / self.duration).clamp(0., 1.) as f32;
        let old = *self.from.get(index)?;
        Some(old + (target - old) * t)
    }
    fn parameter(&self, index: usize, time: f64) -> Option<f32> {
        self.overrides
            .get(&index)
            .copied()
            .or_else(|| self.value(index, time))
    }
    fn transition(&mut self, e: &Engine, weights: &[([u32; 4], f32)], seconds: f32) -> R<()> {
        if weights.is_empty() || !seconds.is_finite() || seconds < 0. {
            return Err(host("invalid mixer transition"));
        }
        let mut target = vec![0f32; self.to.len()];
        let mut total = 0.;
        for (key, w) in weights {
            let snap = self
                .snapshots
                .get(key)
                .ok_or_else(|| host("unknown snapshot GUID"))?;
            if snap.custom && seconds > 0. {
                return Err(host("unsupported custom mixer transition curve"));
            }
            if !w.is_finite() || *w < 0. || snap.values.len() != target.len() {
                return Err(host("invalid snapshot blend"));
            }
            for (dst, v) in target.iter_mut().zip(&snap.values) {
                *dst += *w * v;
            }
            total += *w;
        }
        if total <= 0. || !total.is_finite() || target.iter().any(|v| !v.is_finite()) {
            return Err(host("invalid mixer weights"));
        }
        for value in &mut target {
            *value /= total;
        }
        let now = self.time(e)?;
        self.from = (0..self.to.len())
            .map(|i| self.value(i, now).unwrap())
            .collect();
        self.started = now;
        self.duration = f64::from(seconds);
        self.to = target;
        Ok(())
    }
}
fn object_guid(e: &Engine, id: i32, key: &str) -> R<[u32; 4]> {
    let (f, _) = props::component_fields(e, id)?;
    guid(
        f.fields(key)
            .ok_or_else(|| host(format!("missing {key}")))?,
    )
}
fn ensure(e: &Engine, vm: &mut Runtime, id: i32) -> R<()> {
    if !e.audio()?.mixers.contains_key(&id) {
        let state = State::load(e, vm, id)?;
        e.audio()?.mixers.insert(id, state);
    }
    Ok(())
}
fn switch(e: &Engine, vm: &mut Runtime, id: i32, entries: &[(Value, f32)], seconds: f32) -> R<()> {
    ensure(e, vm, id)?;
    let mut keys = Vec::new();
    for (snapshot, w) in entries {
        let snap = e.world()?.id(snapshot)?;
        if props::object_id(e, vm, snap, "m_AudioMixer")? != Some(id) {
            return Err(host("snapshot belongs to another mixer"));
        }
        keys.push((object_guid(e, snap, "m_SnapshotID")?, *w));
    }
    e.audio()?
        .mixers
        .get_mut(&id)
        .unwrap()
        .transition(e, &keys, seconds)
}

// Resolve lazy PPtrs once on the script thread. The audio service can then
// evaluate the current faders without entering the managed runtime.
pub(super) fn route(e: &Engine, vm: &mut Runtime, id: i32) -> R<Option<(i32, usize)>> {
    let Some(group) = props::object_id(e, vm, id, "OutputAudioMixerGroup")? else {
        return Ok(None);
    };
    group_route(e, vm, group).map(Some)
}
pub(super) fn group_route(e: &Engine, vm: &mut Runtime, group: i32) -> R<(i32, usize)> {
    let Some(mix) = props::object_id(e, vm, group, "m_AudioMixer")? else {
        return Err(host("unowned audio group"));
    };
    ensure(e, vm, mix)?;
    let key = object_guid(e, group, "m_GroupID")?;
    let audio = e.audio()?;
    let row = audio.mixers[&mix]
        .ids
        .iter()
        .position(|v| *v == key)
        .ok_or_else(|| host("missing mixer group row"))?;
    Ok((mix, row))
}
pub(super) fn contains(
    e: &Engine,
    (owner, row): (i32, usize),
    route: Option<(i32, usize)>,
) -> R<bool> {
    let Some((mix, mut index)) = route else {
        return Ok(false);
    };
    if owner != mix {
        return Ok(false);
    }
    let audio = e.audio()?;
    let Some(s) = audio.mixers.get(&mix) else {
        return Ok(false);
    };
    for _ in 0..s.groups.len() {
        if index == row {
            return Ok(true);
        }
        let Some(parent) = s.groups.get(index).and_then(|g| g.parent) else {
            return Ok(false);
        };
        index = parent;
    }
    Err(host("cyclic mixer group hierarchy"))
}
pub(super) fn levels(e: &Engine, voice: &Voice) -> R<(f32, f32)> {
    let Some((owner, mut index)) = voice.route else {
        return Ok((1., 1.));
    };
    let audio = e.audio()?;
    let Some(s) = audio.mixers.get(&owner) else {
        return Ok((1., 1.));
    };
    let now = s.time(e)?;
    let mut db = 0.;
    let mut pitch = 1.;
    let mut audible = !s.groups.iter().any(|g| g.solo);
    for _ in 0..s.groups.len() {
        let g = s
            .groups
            .get(index)
            .ok_or_else(|| host("invalid mixer parent"))?;
        if g.mute {
            return Ok((0., 1.));
        }
        audible |= g.solo;
        db += s.parameter(g.volume, now).unwrap_or(0.);
        pitch *= s.parameter(g.pitch, now).unwrap_or(1.);
        let Some(parent) = g.parent else {
            let gain = if !audible || db <= -80. {
                0.
            } else {
                10f32.powf(db.min(80.) / 20.)
            };
            return Ok((gain, pitch));
        };
        index = parent;
    }
    Err(host("cyclic mixer group hierarchy"))
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    table(
        vm,
        e,
        MIX,
        &[("outputAudioMixerGroup", "m_OutputGroup", P::Object)],
    );
    for ty in [GROUP, SNAP] {
        on(vm, e, ty, &["get_audioMixer"], 0, false, |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            Ok(Some(props::get_object(e, vm, id, "m_AudioMixer")?))
        });
    }
    on(
        vm,
        e,
        "UnityEngine.AudioSource",
        &["get_outputAudioMixerGroup"],
        0,
        false,
        |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            Ok(Some(props::get_object(e, vm, id, "OutputAudioMixerGroup")?))
        },
    );
    on(
        vm,
        e,
        "UnityEngine.AudioSource",
        &["set_outputAudioMixerGroup"],
        1,
        false,
        |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let previous = props::get_object(e, vm, id, "OutputAudioMixerGroup")?;
            props::set_object(e, id, "OutputAudioMixerGroup", &a[1])?;
            if e.audio()?.voices.contains_key(&id) {
                let next = match route(e, vm, id) {
                    Ok(next) => next,
                    Err(err) => {
                        props::set_object(e, id, "OutputAudioMixerGroup", &previous)?;
                        return Err(err);
                    }
                };
                if let Some(v) = e.audio()?.voices.get_mut(&id) {
                    v.route = next;
                }
            }
            Ok(None)
        },
    );
    on(vm, e, MIX, &["get_updateMode"], 0, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        Ok(Some(Value::I32(
            props::get_num(e, id, "m_UpdateMode", 0.)? as i32
        )))
    });
    on(vm, e, MIX, &["set_updateMode"], 1, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        let mode = a[1].as_i32()?;
        if !matches!(mode, 0 | 1) {
            return Err(host("invalid mixer update mode"));
        }
        if let Some(s) = e.audio()?.mixers.get_mut(&id) {
            let elapsed = s.time(e)? - s.started;
            s.unscaled = mode == 1;
            s.started = s.time(e)? - elapsed;
        }
        props::update_fields(e, id, |f| {
            props::set_field(f, "m_UpdateMode", Field::Int(mode.into()))
        })?;
        Ok(None)
    });
    on(vm, e, MIX, &["FindMatchingGroups"], 1, false, lookup_groups);
    on(vm, e, MIX, &["FindSnapshot"], 1, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let name = text(vm, &a[1])?;
        for snap in list(e, vm, id, "m_Snapshots")? {
            if e.world()?.obj(snap)?.name == name {
                return Ok(Some(e.world()?.wrapper(snap)?));
            }
        }
        Ok(Some(Value::Null))
    });
    if e.unity_version.starts_with("2019.4.") {
        on(
            vm,
            e,
            MIX,
            &["TransitionToSnapshotInternal"],
            2,
            false,
            |e, vm, a| {
                let id = e.world()?.id(&a[0])?;
                switch(e, vm, id, &[(a[1].clone(), 1.)], f32_arg(&a[2])?)?;
                Ok(None)
            },
        );
    } else {
        on(vm, e, SNAP, &["TransitionTo"], 1, false, |e, vm, a| {
            let snap = e.world()?.id(&a[0])?;
            let id = props::object_id(e, vm, snap, "m_AudioMixer")?
                .ok_or_else(|| host("unowned mixer snapshot"))?;
            switch(e, vm, id, &[(a[0].clone(), 1.)], f32_arg(&a[1])?)?;
            Ok(None)
        });
    }
    on(
        vm,
        e,
        MIX,
        &["TransitionToSnapshots"],
        3,
        false,
        |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let snapshots = vm.array_values(&a[1])?;
            let weights = vm.array_values(&a[2])?;
            if snapshots.len() != weights.len() {
                return Err(host("mixer weights and snapshot count differ"));
            }
            let entries = snapshots
                .into_iter()
                .zip(weights)
                .map(|(obj, w)| Ok((obj, f32_arg(&w)?)))
                .collect::<R<Vec<_>>>()?;
            switch(e, vm, id, &entries, f32_arg(&a[3])?)?;
            Ok(None)
        },
    );
    for (op, arity) in [("SetFloat", 2), ("GetFloat", 2), ("ClearFloat", 1)] {
        on(vm, e, MIX, &[op], arity, false, move |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let hash = crc32fast::hash(text(vm, &a[1])?.as_bytes());
            ensure(e, vm, id)?;
            let mut audio = e.audio()?;
            let state = audio.mixers.get_mut(&id).unwrap();
            let Some(&idx) = state.exposed.get(&hash) else {
                if op == "GetFloat" {
                    put(vm, &a[2], Value::F32(0.))?;
                }
                return Ok(boolean(false));
            };
            match op {
                "SetFloat" => {
                    let v = f32_arg(&a[2])?;
                    if !v.is_finite() {
                        return Ok(boolean(false));
                    }
                    state.overrides.insert(idx, v);
                }
                "ClearFloat" => {
                    state.overrides.remove(&idx);
                }
                _ => {
                    let value = state
                        .parameter(idx, state.time(e)?)
                        .ok_or_else(|| host("missing mixer parameter"))?;
                    put(vm, &a[2], Value::F32(value))?;
                }
            }
            Ok(boolean(true))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::{bind, session};
    use std::{fs, path::PathBuf};

    fn record<const N: usize>(pairs: [(&str, Field); N]) -> Fields {
        Fields(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }
    fn ptr(id: i32) -> Field {
        Field::PPtr(crate::PPtr {
            file_id: props::INSTANCE_FILE,
            path_id: id.into(),
        })
    }
    fn key(n: i64) -> Field {
        Field::Struct(record([
            ("data[0]", Field::Int(n)),
            ("data[1]", Field::Int(0)),
            ("data[2]", Field::Int(0)),
            ("data[3]", Field::Int(0)),
        ]))
    }
    fn row(db: f64) -> Field {
        Field::Struct(record([(
            "values",
            Field::Array(vec![Field::Float(db), Field::Float(1.)]),
        )]))
    }
    #[test]
    #[ignore = "requires the framework modules and MixerStates harnesses"]
    fn mixer_states() -> anyhow::Result<()> {
        let root = PathBuf::from(std::env::var_os("LEGACY_GUI_PROBES").unwrap());
        for version in ["2017.4.24f1", "2018.2.21f1", "2019.4.9f1"] {
            let year = &version[..4];
            let dir = PathBuf::from(std::env::var_os(format!("UNITY_MODULES_{year}")).unwrap());
            let mut vm = Runtime::with_game_config(Default::default());
            for module in ["CoreModule", "AudioModule"] {
                vm.load_assembly(&fs::read(dir.join(format!("UnityEngine.{module}.dll")))?)?;
            }
            let probe =
                vm.load_assembly(&fs::read(root.join(format!("MixerStates{year}.dll")))?)?;
            let e = session::empty_engine(version, [640, 480]);
            bind::install(&mut vm, &e);
            let scene = e.world()?.new_scene("Mixer", "Mixer.unity", 0);
            e.world()?.active_scene = scene;
            let go = bind::core::create_game_object(&e, &mut vm, None, "Source", false)?;
            let ty = e.managed_type(&vm, "UnityEngine.AudioSource")?;
            let source = bind::core::add_component(&e, &mut vm, go, &ty)?;
            let mut asset = |class, name, fields| -> R<i32> {
                let ty = crate::native::classes::managed(class).unwrap();
                let obj = vm.new_object(&e.managed_type(&vm, &ty)?)?;
                bind::material::new_asset(&e, &mut vm, obj, class, name, fields)
            };
            let mix = asset(240, "Mixer", Fields::default())?;
            let music = asset(
                273,
                "Music",
                record([("m_AudioMixer", ptr(mix)), ("m_GroupID", key(2))]),
            )?;
            let master = asset(
                273,
                "Master",
                record([
                    ("m_AudioMixer", ptr(mix)),
                    ("m_GroupID", key(1)),
                    ("m_Children", Field::Array(vec![ptr(music)])),
                ]),
            )?;
            let normal = asset(
                272,
                "Normal",
                record([("m_AudioMixer", ptr(mix)), ("m_SnapshotID", key(3))]),
            )?;
            let quiet = asset(
                272,
                "Quiet",
                record([("m_AudioMixer", ptr(mix)), ("m_SnapshotID", key(4))]),
            )?;
            let constants = record([
                ("groupGUIDs", Field::Array(vec![key(1), key(2)])),
                (
                    "groups",
                    Field::Array(vec![
                        Field::Struct(record([("parentConstantIndex", Field::Int(-1))])),
                        Field::Struct(record([
                            ("parentConstantIndex", Field::Int(0)),
                            ("volumeIndex", Field::Int(0)),
                            ("pitchIndex", Field::Int(1)),
                        ])),
                    ]),
                ),
                ("snapshotGUIDs", Field::Array(vec![key(4), key(3)])),
                ("snapshots", Field::Array(vec![row(-20.), row(0.)])),
                (
                    "exposedParameterNames",
                    Field::Array(vec![Field::Int(crc32fast::hash(b"Volume").into())]),
                ),
                ("exposedParameterIndices", Field::Array(vec![Field::Int(0)])),
            ]);
            props::update_fields(&e, mix, |f| {
                *f = record([
                    ("m_MasterGroup", ptr(master)),
                    ("m_StartSnapshot", ptr(normal)),
                    ("m_Snapshots", Field::Array(vec![ptr(normal), ptr(quiet)])),
                    ("m_MixerConstant", Field::Struct(constants)),
                ])
            })?;
            let args = {
                let w = e.world()?;
                [w.wrapper(mix)?, w.wrapper(source)?]
            };
            let check = |vm: &mut Runtime, name: &str, args: &[Value]| -> anyhow::Result<()> {
                eprintln!("{version} MixerStates.{name}");
                assert_eq!(
                    vm.invoke_static(probe, "MixerStates", name, args)?,
                    Some(Value::I32(0)),
                    "{version} {name}"
                );
                Ok(())
            };
            check(&mut vm, "Begin", &args)?;
            let voice = e.audio()?.voices[&source].clone();
            let gain = |db: f32| -> R<()> {
                let (level, pitch) = levels(&e, &voice)?;
                assert!(
                    (level - 10f32.powf(db / 20.)).abs() < 1e-6,
                    "{version} expected {db} dB, actual {level}, voice {voice:?}"
                );
                assert_eq!(pitch, 1.);
                Ok(())
            };
            gain(0.)?;
            e.clock.lock().unwrap().time += 1.;
            {
                let a = e.audio()?;
                let s = &a.mixers[&mix];
                assert_eq!(
                    s.parameter(0, s.time(&e)?),
                    Some(-10.),
                    "snapshot step {version}, start {} duration {} from {:?} to {:?}",
                    s.started,
                    s.duration,
                    s.from,
                    s.to
                );
            }
            gain(-10.)?;
            check(&mut vm, "Half", &[])?;
            gain(-3.)?;
            e.clock.lock().unwrap().unscaled_time += 1.;
            check(&mut vm, "End", &[])?;
            gain(-5.)?;
            check(&mut vm, "StartRecording", &args[1..])?;
            let tick = || -> R<()> {
                let mut c = e.clock.lock().unwrap();
                c.realtime += 16. / 48000.;
                c.unscaled_time += 16. / 48000.;
                Ok(())
            };
            tick()?;
            let buffer = vm
                .invoke_static(probe, "MixerStates", "Buffer", &[])?
                .unwrap();
            let group = e.world()?.wrapper(master)?;
            let renderer = "UnityEngine.AudioRenderer";
            let ty = e.managed_type(&vm, renderer)?;
            assert_eq!(
                vm.invoke_static(
                    ty.assembly,
                    renderer,
                    "AddMixerGroupSink",
                    &[group, buffer.clone(), Value::I32(1)]
                )?,
                Some(Value::I32(1))
            );
            check(&mut vm, "Record", &[buffer])?;
            tick()?;
            check(&mut vm, "SecondFrame", &[])?;
        }
        Ok(())
    }
}
